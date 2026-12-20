//! Opening a WebSocket to a server: the handshake over a connection of
//! this client, then a `ws::blocking::Socket` for the messages.
//!
//! Owns: `connect`, the `ws://` form of a URL, and the randomness the
//! protocol asks of a client (the key of the handshake and a mask for each
//! frame).
//! Never absorbs: the protocol itself (the `ws` crate: the handshake
//! request and the check of its answer, frames, the closing handshake), or
//! what a message means.
//! The properties it keeps, tested in `tests.rs`: `ws://` and `http://`
//! URLs are read and `wss://` is refused like `https://`; connecting,
//! writing the handshake and reading its answer share one deadline; an
//! answer that is not the server's `101` for our own key is refused and no
//! socket is given; bytes the server sent right after its `101` are the
//! first frames, not lost; each connection draws a new key.
//!
//! The randomness: each `RandomState` is keyed from the system's random
//! source, and SipHash under a secret key gives values that cannot be told
//! from random by anyone who does not know it, which is what a mask key
//! needs (RFC 6455 section 10.3: a peer must not predict the next one).

use crate::response::{parse_head, Parsed};
use crate::url::Url;
use crate::{connect as dial, failure, read_more, Error, Options, Within};
use std::collections::hash_map::RandomState;
use std::hash::BuildHasher;
use std::io::Write;
use std::net::TcpStream;
use std::time::Instant;
use ws::blocking::Socket;
use ws::connection::Connection;
use ws::decode::Limits;
use ws::handshake::Opening;

/// An open WebSocket and the subprotocol the server chose, if any.
pub struct Connected {
    pub socket: Socket<TcpStream>,
    pub protocol: Option<String>,
}

/// Reads a `ws://` URL (or an `http://` one, which names the same place).
pub fn parse(url: &str) -> Result<Url, Error> {
    let scheme = |s: &str| url.get(..s.len()).is_some_and(|head| head.eq_ignore_ascii_case(s));
    if scheme("wss://") {
        return Err(Error::BadUrl("wss needs TLS, which this client does not have yet"));
    }
    if scheme("ws://") {
        return Url::parse(&format!("http://{}", &url[5..]));
    }
    Url::parse(url)
}

/// Opens a WebSocket to `url`, offering `protocols`. Connecting, the
/// handshake and its answer are given `options.timeout`; after that a read
/// waits for as long as the next message takes and a write for at most the
/// timeout. Set a read timeout on `socket.get_ref()` to wait less. Messages
/// are limited to `options.max_body` bytes.
pub fn connect(url: &str, protocols: &[&str], options: &Options) -> Result<Connected, Error> {
    connect_with(url, protocols, &[], options)
}

/// `connect` with `headers` added to the handshake request, a `Cookie` say.
/// A field the handshake writes itself, or one that could split the
/// request, is a `BadRequest`.
pub fn connect_with(url: &str, protocols: &[&str], headers: &[(&str, &str)], options: &Options) -> Result<Connected, Error> {
    let url = parse(url)?;
    let deadline = Instant::now().checked_add(options.timeout).ok_or(Error::BadRequest("the timeout is too long"))?;
    let mut next = random();
    let mut nonce = [0u8; 16];
    nonce[..8].copy_from_slice(&next().to_le_bytes());
    nonce[8..].copy_from_slice(&next().to_le_bytes());
    let opening = Opening::new(nonce, protocols).map_err(Error::BadRequest)?;
    let request = opening.request(&url.authority(), &url.target, headers).map_err(Error::BadRequest)?;
    let stream = dial(&url, deadline)?;
    let mut within = Within { stream, deadline };
    within.write_all(&request).map_err(failure)?;
    let mut buf = Vec::new();
    let (head, used) = loop {
        match parse_head(&buf, options)? {
            Parsed::Done(head, used) => break (head, used),
            Parsed::Incomplete => {
                if read_more(&mut within, &mut buf)? == 0 {
                    return Err(Error::Malformed("the answer ended inside its head"));
                }
            }
        }
    };
    let protocol = opening.check(head.status, &head.headers).map_err(Error::Malformed)?;
    let stream = within.stream;
    stream.set_read_timeout(None).map_err(failure)?;
    stream.set_write_timeout(Some(options.timeout)).map_err(failure)?;
    let keys = Box::new(move || {
        let [a, b, c, d, ..] = next().to_le_bytes();
        [a, b, c, d]
    });
    let connection = Connection::client(Limits::new(options.max_body), keys);
    Ok(Connected { socket: Socket::new(stream, connection, buf.split_off(used)), protocol })
}

/// A source of random numbers for one connection.
fn random() -> impl FnMut() -> u64 + Send + 'static {
    let state = RandomState::new();
    let mut count = 0u64;
    move || {
        count += 1;
        state.hash_one(count)
    }
}
