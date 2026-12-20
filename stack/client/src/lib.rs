//! `client`: an HTTP/1.1 client for the Rattle back end. See issue #280.
//!
//! Owns: `send`, which connects, writes one request and reads the answer,
//! and `open`, which gives the head and leaves the body to be read as it
//! arrives (a stream of events).
//! `websocket::connect` opens a WebSocket over the same connecting code.
//! Plain `http://` only: there is no TLS yet (#271), so use it for services
//! on a private network, never across the internet. One request for each
//! connection, always with `Connection: close`. Redirects are not followed:
//! where a 3xx answer leads is for the caller to judge, and a client that
//! follows blindly can be sent to a place the caller never named.
//!
//! Everything it decides is in the pure modules: `url` reads a URL,
//! `request` writes the request bytes, `response` reads the head and finds the
//! end of the body; chunks are decoded by `http::chunked`. What stays here is trusted I/O.
//!
//! The properties it keeps, tested in `tests.rs`: the answer is the same
//! whether bytes arrive all at once or one at a time; a body that ends early
//! is an error, never a short answer; head, fields and body each have a
//! limit; one deadline covers the whole exchange, so a server that sends a
//! byte now and then cannot hold the caller; the error tells a bad URL, a
//! bad request, no connection, a timeout, a malformed answer and an answer
//! that is too large apart. The deadline holds in each part of the exchange:
//! looking up the host, connecting, and a write of any size to a peer that
//! reads slowly (the timeout of a socket counts each wait, not the whole
//! call, so each write is given at most `WRITE_SLICE` bytes).
//!
//! Like `ui`, these files are Rattle's Rust dialect (`.rs`), so rustc builds
//! them today; contracts come when a file is renamed to `.rt`.

pub mod request;
pub mod response;
pub mod url;
pub mod websocket;

use request::Request;
use url::Url;
use http::chunked::Decoder;
use response::{chunk_error, chunk_limits, framing, parse_head, Framing, Head, Parsed};
use std::io::{self, Read, Write};
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::sync::mpsc::{channel, RecvTimeoutError};
use std::time::{Duration, Instant};

/// How many 1xx answers are skipped before the final one.
pub const MAX_INTERIM: usize = 8;

/// The limits of one exchange.
#[derive(Clone, Copy, Debug)]
pub struct Options {
    /// For the whole exchange: connecting, writing and reading.
    pub timeout: Duration,
    /// The longest head, blank line included; also the limit of the size
    /// line of a chunk, and of the trailer section.
    pub max_head: usize,
    /// The most fields in a head, and in the trailers.
    pub max_headers: usize,
    /// The largest body, after any chunked coding is removed.
    pub max_body: usize,
}

impl Default for Options {
    fn default() -> Options {
        Options { timeout: Duration::from_secs(30), max_head: 16 * 1024, max_headers: 100, max_body: 10 * 1024 * 1024 }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Response {
    pub status: u16,
    /// Names as sent; look them up with `header`, which ignores case.
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Response {
    /// The first field named `name`, ignoring case.
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(n, _)| n.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// Not a URL this client reads.
    BadUrl(&'static str),
    /// A method or a field the caller gave, which would break the request.
    BadRequest(&'static str),
    /// The host did not resolve or nothing accepted the connection.
    Connect(io::ErrorKind),
    /// The deadline passed.
    Timeout,
    /// The connection failed after it was made.
    Io(io::ErrorKind),
    /// Not an answer this client can read, or one cut short.
    Malformed(&'static str),
    /// The head, the fields or the body is over its limit.
    TooLarge(&'static str),
}

/// Sends `request` and reads the final answer.
pub fn send(request: &Request, options: &Options) -> Result<Response, Error> {
    let deadline = Instant::now().checked_add(options.timeout).ok_or(Error::BadRequest("the timeout is too long"))?;
    let stream = connect(request.url(), deadline)?;
    let mut within = Within { stream, deadline };
    // A server may answer, with 413 say, and close before it has read the
    // whole body. The writing fails then, but the answer is there to read.
    let written = within.write_all(&request.to_bytes()).map_err(failure);
    let answer = receive(&mut within, request.method(), options);
    if answer.is_err() { written.and(answer) } else { answer }
}

/// Connects to the host of `url` by `deadline`, trying each address.
fn connect(url: &Url, deadline: Instant) -> Result<TcpStream, Error> {
    let (host, port) = (url.host.clone(), url.port);
    let mut addresses = resolve(deadline, move || (host.as_str(), port).to_socket_addrs().map(Iterator::collect))?.into_iter();
    let mut failed = io::ErrorKind::NotFound;
    loop {
        let Some(address) = addresses.next() else { return Err(Error::Connect(failed)) };
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(Error::Timeout);
        }
        match TcpStream::connect_timeout(&address, left) {
            Ok(stream) => return Ok(stream),
            Err(e) if e.kind() == io::ErrorKind::TimedOut => return Err(Error::Timeout),
            Err(e) => failed = e.kind(),
        }
    }
}

/// An answer whose body is read as it arrives, not held whole: from `open`.
pub struct Opened {
    pub head: Head,
    pub body: Body,
}

/// The body of an `Opened` answer. Each read waits at most the timeout of
/// its options, so a stream may last as long as data keeps coming. It ends
/// where the framing says: after `Content-Length` bytes (a close before
/// that is an `UnexpectedEof` error), or when the server closes.
pub struct Body {
    stream: Option<TcpStream>,
    /// Bytes read with the head that belong to the body.
    early: Vec<u8>,
    /// Bytes still to come, when the length is known.
    left: Option<usize>,
    idle: Duration,
}

impl Read for Body {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let room = self.left.map_or(buf.len(), |left| left.min(buf.len()));
        if room == 0 {
            return Ok(0);
        }
        let n = if !self.early.is_empty() {
            let n = room.min(self.early.len());
            buf[..n].copy_from_slice(&self.early[..n]);
            self.early.drain(..n);
            n
        } else {
            let Some(stream) = self.stream.as_mut() else { return Ok(0) };
            stream.set_read_timeout(Some(self.idle))?;
            let n = stream.read(&mut buf[..room])?;
            if n == 0 && self.left.is_some() {
                return Err(io::ErrorKind::UnexpectedEof.into());
            }
            n
        };
        if let Some(left) = self.left.as_mut() {
            *left -= n;
        }
        Ok(n)
    }
}

/// Sends `request` and gives the head of the answer once it is read, with
/// a body to read as it arrives: for a stream of events, say. Connecting,
/// writing and the head share one deadline, `options.timeout`; then each
/// read of the body waits at most that long. A chunked answer is refused:
/// ask for a stream that is written until the connection closes.
pub fn open(request: &Request, options: &Options) -> Result<Opened, Error> {
    let deadline = Instant::now().checked_add(options.timeout).ok_or(Error::BadRequest("the timeout is too long"))?;
    let stream = connect(request.url(), deadline)?;
    let mut within = Within { stream, deadline };
    within.write_all(&request.to_bytes()).map_err(failure)?;
    let (head, early) = read_head(&mut within, options)?;
    let (stream, left) = match framing(request.method(), &head, options)? {
        Framing::None => (None, Some(0)),
        Framing::Length(n) => (Some(within.stream), Some(n)),
        Framing::UntilClose => (Some(within.stream), None),
        Framing::Chunked => return Err(Error::Malformed("a chunked stream, which `open` does not read")),
    };
    let early = match left {
        Some(n) => early.into_iter().take(n).collect(),
        None => early,
    };
    Ok(Opened { head, body: Body { stream, early, left, idle: options.timeout } })
}

/// Runs `look`, a lookup of a host's addresses, and waits for it only until
/// `deadline`. The system's lookup cannot be given a time limit, so it runs
/// in a thread of its own; one that is too slow is left to finish alone.
fn resolve(deadline: Instant, look: impl FnOnce() -> io::Result<Vec<SocketAddr>> + Send + 'static) -> Result<Vec<SocketAddr>, Error> {
    let (done, answer) = channel();
    std::thread::Builder::new().spawn(move || drop(done.send(look()))).map_err(|e| Error::Connect(e.kind()))?;
    match answer.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
        Ok(found) => found.map_err(|e| Error::Connect(e.kind())),
        Err(RecvTimeoutError::Timeout) => Err(Error::Timeout),
        Err(RecvTimeoutError::Disconnected) => Err(Error::Connect(io::ErrorKind::Other)),
    }
}

/// The most that one `write` is given. The timeout of a socket is meant for
/// one wait, and on macOS it counts each wait for room in the buffer, not
/// the whole call: one large `write` to a slow reader would never time out.
const WRITE_SLICE: usize = 64 * 1024;

/// A connection whose every read and write waits only until the deadline.
struct Within {
    stream: TcpStream,
    deadline: Instant,
}

impl Within {
    fn left(&self) -> io::Result<Duration> {
        let left = self.deadline.saturating_duration_since(Instant::now());
        if left.is_zero() { Err(io::ErrorKind::TimedOut.into()) } else { Ok(left) }
    }
}

impl Read for Within {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.stream.set_read_timeout(Some(self.left()?))?;
        self.stream.read(buf)
    }
}

impl Write for Within {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.stream.set_write_timeout(Some(self.left()?))?;
        self.stream.write(&buf[..buf.len().min(WRITE_SLICE)])
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn failure(e: io::Error) -> Error {
    match e.kind() {
        io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock => Error::Timeout,
        kind => Error::Io(kind),
    }
}

/// Reads more from `stream` onto `buf`; 0 means the other side closed.
fn read_more(stream: &mut impl Read, buf: &mut Vec<u8>) -> Result<usize, Error> {
    let mut chunk = [0u8; 8192];
    let n = loop {
        match stream.read(&mut chunk) {
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {} // by a signal: try again
            result => break result.map_err(failure)?,
        }
    };
    buf.extend_from_slice(&chunk[..n]);
    Ok(n)
}

/// Reads the head of the final answer, skipping 1xx ones, and gives the
/// bytes read after it.
fn read_head(stream: &mut impl Read, options: &Options) -> Result<(Head, Vec<u8>), Error> {
    let mut buf = Vec::new();
    let mut interim = 0;
    let (head, used) = loop {
        match parse_head(&buf, options)? {
            Parsed::Done(head, used) if head.status < 200 => {
                interim += 1;
                if interim > MAX_INTERIM {
                    return Err(Error::TooLarge("interim answers"));
                }
                buf.drain(..used);
            }
            Parsed::Done(head, used) => break (head, used),
            Parsed::Incomplete => {
                if read_more(stream, &mut buf)? == 0 {
                    return Err(Error::Malformed("the answer ended inside its head"));
                }
            }
        }
    };
    Ok((head, buf.split_off(used)))
}

/// Reads the final answer to a `method` request from `stream`.
pub fn receive(stream: &mut impl Read, method: &str, options: &Options) -> Result<Response, Error> {
    let (head, mut body) = read_head(stream, options)?;
    match framing(method, &head, options)? {
        Framing::None => body.clear(),
        Framing::Length(n) => {
            while body.len() < n {
                if read_more(stream, &mut body)? == 0 {
                    return Err(Error::Malformed("the body ended early"));
                }
            }
            body.truncate(n);
        }
        Framing::Chunked => {
            let mut decoder = Decoder::new(chunk_limits(options));
            let mut raw = body;
            loop {
                decoder.feed(&raw).map_err(chunk_error)?;
                if decoder.is_done() {
                    break;
                }
                raw.clear();
                // A chunk that would pass `max_body` is refused at its size line, so the
                // data kept never passes it. But we refuse only after the read that held
                // that line, so up to one buffer (8 KiB) more than `max_body` can have been
                // read from the socket. That is bounded, and fine: nothing keeps it.
                if read_more(stream, &mut raw)? == 0 {
                    return Err(Error::Malformed("the chunked body ended early"));
                }
            }
            body = decoder.into_body();
        }
        Framing::UntilClose => loop {
            // Checked before each read, so up to one buffer (8 KiB) more than `max_body` can
            // be read before we refuse. That is bounded, and fine: the answer is an error.
            if body.len() > options.max_body {
                return Err(Error::TooLarge("the body"));
            }
            if read_more(stream, &mut body)? == 0 {
                break;
            }
        },
    }
    Ok(Response { status: head.status, headers: head.headers, body })
}

#[cfg(test)]
mod tests;
