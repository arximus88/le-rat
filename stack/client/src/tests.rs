//! The properties the module docs claim: the pure parts on bytes, the
//! whole exchange on an in-memory stream, and the client over real
//! loopback sockets, against `server` and against a hand-written peer.

use crate::request::Request;
use crate::response::{chunk_error, chunk_limits, framing, parse_head, Framing, Head, Parsed};
use http::chunked::Decoder;
use crate::url::Url;
use crate::{open, receive, resolve, send, Error, Options, Response, Within, MAX_INTERIM, WRITE_SLICE};
use http::response::Response as Served;
use http::router::Router;
use server::{serve, Call, Handler};
use std::io::{Cursor, Read, Write};
use std::net::{SocketAddr, TcpListener};
use std::time::{Duration, Instant};

fn url(text: &str) -> Url {
    Url::parse(text).unwrap_or_else(|e| panic!("{text:?} gave {e:?}"))
}

fn refused(text: &str) -> bool {
    matches!(Url::parse(text), Err(Error::BadUrl(_)))
}

#[test]
fn urls_split_into_host_port_and_target() {
    let cases = [
        ("http://example.com", "example.com", 80, "/", "example.com"),
        ("HTTP://Example.com:8080/a/b?x=1#frag", "Example.com", 8080, "/a/b?x=1", "Example.com:8080"),
        ("http://127.0.0.1?q=1", "127.0.0.1", 80, "/?q=1", "127.0.0.1"),
        ("http://h:/", "h", 80, "/", "h"),
        ("http://h:0081/x", "h", 81, "/x", "h:81"),
        ("http://h#only-a-fragment", "h", 80, "/", "h"),
        ("http://[::1]:9/p", "::1", 9, "/p", "[::1]:9"),
        ("http://[2001:db8::1]", "2001:db8::1", 80, "/", "[2001:db8::1]"),
    ];
    for (text, host, port, target, authority) in cases {
        let parsed = url(text);
        assert_eq!((parsed.host.as_str(), parsed.port, parsed.target.as_str()), (host, port, target), "{text}");
        assert_eq!(parsed.authority(), authority, "{text}");
    }
}

#[test]
fn urls_that_are_not_plain_http_are_refused() {
    let bad = [
        "https://example.com/",
        "ftp://example.com/",
        "example.com/",
        "http:/example.com",
        "http://",
        "http:///x",
        "http://user@example.com/",
        "http://user:pass@example.com/",
        "http://@example.com/",
        "http://example.com@evil.test/",
        "http://h:0/",
        "http://h:65536/",
        "http://h:+80/",
        "http://h:8a/",
        "http://h:80:80/",
        "http://1.2.3/",
        "http://999.1.1.1/",
        "http://::1/",
        "http://[::1/",
        "http://[::1]x/",
        "http://[::g]/",
        "http://[::1%25eth0]/",
        "http://[]/",
        "http://ho st/",
        "http://h%41/",
        "http://h/a b",
        "http://h/a\r\nHost: evil",
        "http://h/a\0b",
        "http://h/\u{e9}",
        "http://h?q=a\nb",
        "http://h\r\n/",
        " http://h/",
        "http://h/ ",
    ];
    for text in ["http://user@example.com/", "http://user:pass@example.com/", "http://example.com@evil.test/"] {
        assert_eq!(Url::parse(text), Err(Error::BadUrl("user info (user@host) is refused")), "{text}");
    }
    for text in bad {
        assert!(refused(text), "{text:?} gave {:?}", Url::parse(text));
    }
}

fn get(text: &str) -> Request {
    Request::new("GET", text).unwrap()
}

#[test]
fn requests_are_written_with_the_real_length_and_close() {
    let post = Request::new("POST", "http://example.com:8080/a/b?x=1").unwrap();
    let post = post.header("X-Id", "7").unwrap().header("Accept", "a\tb").unwrap().body(b"hello");
    assert_eq!(
        String::from_utf8(post.to_bytes()).unwrap(),
        "POST /a/b?x=1 HTTP/1.1\r\nHost: example.com:8080\r\nX-Id: 7\r\nAccept: a\tb\r\n\
         Content-Length: 5\r\nConnection: close\r\n\r\nhello"
    );
    assert_eq!(
        get("http://[::1]/").to_bytes(),
        b"GET / HTTP/1.1\r\nHost: [::1]\r\nConnection: close\r\n\r\n"
    );
    let empty = Request::new("PUT", "http://h/").unwrap();
    assert!(String::from_utf8(empty.to_bytes()).unwrap().contains("Content-Length: 0\r\n"));
    let with_body = Request::new("DELETE", "http://h/").unwrap().body(b"x");
    assert!(String::from_utf8(with_body.to_bytes()).unwrap().contains("Content-Length: 1\r\n"));
    assert_eq!(Request::new("PURGE", "http://h/").unwrap().method(), "PURGE");
}

#[test]
fn nothing_the_caller_gives_can_split_or_add_a_request() {
    let bad_request = |r: Result<Request, Error>| matches!(r, Err(Error::BadRequest(_)));
    for method in ["", "GE T", "GET\r\nHost: x", "GET\n", "GET\0", "G\tT", "CONNECT", "GET /", "a:b", "é"] {
        assert!(bad_request(Request::new(method, "http://h/")), "{method:?}");
    }
    for name in ["", "X Y", "X:Y", "X\r\nY", "X\nY", "X\0", " X", "X\u{7f}", "é"] {
        assert!(bad_request(get("http://h/").header(name, "v")), "{name:?}");
    }
    for value in ["a\r\nHost: evil", "a\rb", "a\nb", "a\0b", "a\u{1}b", "a\u{7f}b", "a\u{b}b"] {
        assert!(bad_request(get("http://h/").header("X", value)), "{value:?}");
    }
    for name in ["Host", "host", "CONTENT-LENGTH", "Content-length", "Transfer-Encoding", "transfer-encoding", "Connection", "cOnNeCtIoN"] {
        assert!(bad_request(get("http://h/").header(name, "x")), "{name:?}");
    }
    // Whatever was refused, what is written has one head and one body.
    let ok = get("http://h/p?q").header("X", "a b\tc").unwrap().to_bytes();
    assert_eq!(ok.windows(4).filter(|w| *w == b"\r\n\r\n").count(), 1);
}

fn options() -> Options {
    Options::default()
}

fn head_of(text: &str) -> Head {
    match parse_head(text.as_bytes(), &options()) {
        Ok(Parsed::Done(head, used)) => {
            assert_eq!(used, text.len());
            head
        }
        other => panic!("{text:?} gave {other:?}"),
    }
}

#[test]
fn a_complete_head_parses_and_reports_its_length() {
    let input = "HTTP/1.1 404 Not Found\r\nContent-Length:  3 \r\nX-A: b: c\r\n\r\nabc";
    let Ok(Parsed::Done(head, used)) = parse_head(input.as_bytes(), &options()) else { panic!() };
    assert_eq!(head.status, 404);
    assert_eq!(head.header("content-length"), Some("3"));
    assert_eq!(head.header("x-a"), Some("b: c"));
    assert_eq!(&input[used..], "abc");
    // No reason phrase, with or without the space after the code.
    assert_eq!(head_of("HTTP/1.0 200 \r\n\r\n").status, 200);
    assert_eq!(head_of("HTTP/1.1 200\r\n\r\n").status, 200);
}

#[test]
fn every_prefix_of_a_head_is_incomplete_never_refused() {
    let input = "HTTP/1.1 200 OK\r\nX: y\r\n\r\n";
    for cut in 0..input.len() {
        assert_eq!(parse_head(&input.as_bytes()[..cut], &options()), Ok(Parsed::Incomplete), "cut at {cut}");
    }
}

#[test]
fn malformed_heads_are_refused() {
    let bad = [
        "HTTP/1.1\r\n\r\n",
        "HTTP/1.1 20\r\n\r\n",
        "HTTP/1.1 2000 OK\r\n\r\n",
        "HTTP/1.1 20x OK\r\n\r\n",
        "HTTP/1.1 099 No\r\n\r\n",
        "HTTP/1.1 200OK\r\n\r\n",
        "HTTP/1.1  200 OK\r\n\r\n",
        "HTTP/2.0 200 OK\r\n\r\n",
        "HTTP/1.2 200 OK\r\n\r\n",
        "http/1.1 200 OK\r\n\r\n",
        "200 OK\r\n\r\n",
        "HTTP/1.1 200 O\u{1}K\r\n\r\n",
        "HTTP/1.1 200 OK\r\nNoColon\r\n\r\n",
        "HTTP/1.1 200 OK\r\nBad Name: x\r\n\r\n",
        "HTTP/1.1 200 OK\r\n: x\r\n\r\n",
        "HTTP/1.1 200 OK\r\nX: a\r\n folded\r\n\r\n",
        "HTTP/1.1 200 OK\r\nX: a\u{1}b\r\n\r\n",
        "HTTP/1.1 200 OK\r\nX: a\0b\r\n\r\n",
        "HTTP/1.1 200 OK\nX: a\n\n",
    ];
    for head in bad {
        let wire = if head.contains("\r\n\r\n") { head.to_string() } else { format!("{head}\r\n\r\n") };
        assert!(matches!(parse_head(wire.as_bytes(), &options()), Err(Error::Malformed(_))), "{head:?}");
    }
    assert!(matches!(parse_head(b"HTTP/1.1 200 OK\r\nX: \xff\r\n\r\n", &options()), Err(Error::Malformed(_))));
}

#[test]
fn heads_over_the_limits_are_too_large() {
    let small = Options { max_head: 40, max_headers: 2, ..options() };
    let fits = "HTTP/1.1 200 OK\r\nA: 1\r\nB: 2\r\n\r\n";
    assert_eq!(fits.len(), 31);
    assert!(matches!(parse_head(fits.as_bytes(), &small), Ok(Parsed::Done(..))));
    let many = "HTTP/1.1 200 OK\r\nA: 1\r\nB: 2\r\nC: 3\r\n\r\n";
    assert!(matches!(parse_head(many.as_bytes(), &Options { max_head: 100, ..small }), Err(Error::TooLarge(_))));
    // Exactly max_head is accepted, one more is refused, with or without the blank line.
    let exact = Options { max_head: fits.len(), ..small };
    assert!(matches!(parse_head(fits.as_bytes(), &exact), Ok(Parsed::Done(..))));
    assert!(matches!(parse_head(fits.as_bytes(), &Options { max_head: fits.len() - 1, ..small }), Err(Error::TooLarge(_))));
    let long = format!("HTTP/1.1 200 OK\r\nX: {}", "y".repeat(100));
    assert!(matches!(parse_head(long.as_bytes(), &small), Err(Error::TooLarge(_))));
    assert_eq!(parse_head(&long.as_bytes()[..30], &small), Ok(Parsed::Incomplete));
}

fn framed(method: &str, status: u16, fields: &[(&str, &str)]) -> Result<Framing, Error> {
    let headers = fields.iter().map(|(n, v)| (n.to_string(), v.to_string())).collect();
    framing(method, &Head { status, headers }, &Options { max_body: 1000, ..options() })
}

#[test]
fn the_body_ends_where_the_status_method_and_fields_say() {
    let length = [("content-length", "5")];
    let chunked = [("Transfer-Encoding", "Chunked")];
    assert_eq!(framed("GET", 200, &[]), Ok(Framing::UntilClose));
    assert_eq!(framed("GET", 200, &length), Ok(Framing::Length(5)));
    assert_eq!(framed("GET", 200, &[("Content-Length", "0")]), Ok(Framing::Length(0)));
    assert_eq!(framed("GET", 200, &[("Content-Length", "5"), ("content-length", "05")]), Ok(Framing::Length(5)));
    assert_eq!(framed("GET", 200, &chunked), Ok(Framing::Chunked));
    assert_eq!(framed("PURGE", 404, &length), Ok(Framing::Length(5)));
    // No body, whatever the fields say.
    assert_eq!(framed("HEAD", 200, &length), Ok(Framing::None));
    assert_eq!(framed("HEAD", 200, &chunked), Ok(Framing::None));
    assert_eq!(framed("GET", 204, &length), Ok(Framing::None));
    assert_eq!(framed("GET", 304, &chunked), Ok(Framing::None));
    assert_eq!(framed("GET", 304, &[("Content-Length", "x"), ("Transfer-Encoding", "gzip")]), Ok(Framing::None));
    // A method is case sensitive: `head` is not HEAD.
    assert_eq!(framed("head", 200, &length), Ok(Framing::Length(5)));
}

#[test]
fn ambiguous_or_unsupported_framing_is_refused() {
    let malformed = |fields: &[(&str, &str)]| matches!(framed("GET", 200, fields), Err(Error::Malformed(_)));
    assert!(malformed(&[("Content-Length", "5"), ("Transfer-Encoding", "chunked")]));
    assert!(malformed(&[("Transfer-Encoding", "chunked"), ("Content-Length", "5")]));
    assert!(malformed(&[("Content-Length", "5"), ("Content-Length", "6")]));
    assert!(malformed(&[("Transfer-Encoding", "gzip")]));
    assert!(malformed(&[("Transfer-Encoding", "gzip, chunked")]));
    assert!(malformed(&[("Transfer-Encoding", "chunked, gzip")]));
    assert!(malformed(&[("Transfer-Encoding", "chunked"), ("Transfer-Encoding", "chunked")]));
    assert!(malformed(&[("Transfer-Encoding", "")]));
    for value in ["", "-1", "+5", "5 5", "5,5", "0x5", "5.0", " "] {
        assert!(malformed(&[("Content-Length", value)]), "{value:?}");
    }
    let large = |value: &str| matches!(framed("GET", 200, &[("Content-Length", value)]), Err(Error::TooLarge(_)));
    assert!(large("99999999999999999999999999"));
    assert!(large("1001"));
    assert_eq!(framed("GET", 200, &[("Content-Length", "1000")]), Ok(Framing::Length(1000)));
}

fn decode(wire: &[u8], limits: &Options, step: usize) -> Result<Vec<u8>, Error> {
    let mut chunked = Decoder::new(chunk_limits(limits));
    for piece in wire.chunks(step) {
        chunked.feed(piece).map_err(chunk_error)?;
    }
    if chunked.is_done() { Ok(chunked.into_body()) } else { Err(Error::Io(std::io::ErrorKind::UnexpectedEof)) }
}

#[test]
fn chunked_bodies_decode_whatever_the_split() {
    let wire: &[&[u8]] = &[
        b"0\r\n\r\n",
        b"5\r\nhello\r\n0\r\n\r\n",
        b"5;name=value\r\nhello\r\n6 ; x\r\n world\r\n00;\r\n\r\n",
        b"a\r\n0123456789\r\nA\r\nabcdefghij\r\n0\r\nX-Sum: 1\r\nY: 2\r\n\r\n",
        b"1\r\n\r\r\n0\r\n\r\n",
    ];
    let want: &[&[u8]] = &[b"", b"hello", b"hello world", b"0123456789abcdefghij", b"\r"];
    for (wire, want) in wire.iter().zip(want) {
        for step in [1, 2, 3, usize::MAX] {
            assert_eq!(decode(wire, &options(), step).as_deref(), Ok(*want), "{:?} by {step}", String::from_utf8_lossy(wire));
        }
    }
    // Bytes after the end are left alone.
    let mut chunked = Decoder::new(chunk_limits(&options()));
    assert_eq!(chunked.feed(b"1\r\nx\r\n0\r\n\r\nEXTRA"), Ok(11));
    assert!(chunked.is_done());
    assert_eq!(chunked.body(), b"x");
}

#[test]
fn bad_chunked_bodies_are_refused() {
    let small = Options { max_body: 10, max_head: 30, max_headers: 2, ..options() };
    let malformed: &[&[u8]] = &[
        b"\r\n",
        b"x\r\n",
        b"-1\r\n",
        b"+1\r\n",
        b" 1\r\n",
        b"1\n",
        b"1\r\nx\n",
        b"1\r\nxy\r\n",
        b"1\r\nx\r\n\r\n",
        b"1;a\nb\r\n",
        b"0\r\n\n",
        b"0\r\nX: y\n\r\n",
        b"0\r\nX: y\r\n\n",
        // The shared decoder is stricter than the client's own was: after the
        // blanks only `;` or the end of the line may follow, a control byte
        // is no part of an extension or a value, and a trailer is a field line.
        b"5 x\r\nhello\r\n0\r\n\r\n",
        b"1;a\x00b\r\nx\r\n0\r\n\r\n",
        b"0\r\nno colon\r\n\r\n",
        b"0\r\n folded: y\r\n\r\n",
        b"0\r\nX: y\x00\r\n\r\n",
    ];
    for wire in malformed {
        for step in [1, usize::MAX] {
            assert!(matches!(decode(wire, &small, step), Err(Error::Malformed(_))), "{:?}", String::from_utf8_lossy(wire));
        }
    }
    let too_large: Vec<Vec<u8>> = vec![
        b"FFFFFFFFFFFFFFFFFFFFFFFF\r\n".to_vec(),
        b"10000000000000000\r\n".to_vec(),
        b"FFFFFFFFFFFFFFFF\r\n".to_vec(),
        b"B\r\n".to_vec(),
        b"5\r\nhello\r\n6\r\n".to_vec(),
        format!("1;{}\r\n", "e".repeat(40)).into_bytes(),
        b"0\r\nA: 1\r\nB: 2\r\nC: 3\r\n\r\n".to_vec(),
        format!("0\r\nA: {}\r\n\r\n", "v".repeat(40)).into_bytes(),
        format!("0\r\nA: 1\r\nB: 2\r\n{}", "C: 3\r\n".repeat(5)).into_bytes(),
    ];
    for wire in &too_large {
        for step in [1, usize::MAX] {
            assert!(matches!(decode(wire, &small, step), Err(Error::TooLarge(_))), "{:?}", String::from_utf8_lossy(wire));
        }
    }
    // A size too big for a number, with nothing else to stop it.
    let big = Options { max_body: usize::MAX, ..small };
    for wire in [&b"10000000000000000\r\n"[..], b"FFFFFFFFFFFFFFFFF\r\n"] {
        assert!(matches!(decode(wire, &big, 1), Err(Error::TooLarge(_))), "{:?}", String::from_utf8_lossy(wire));
    }
    // Exactly at the limits is fine.
    assert_eq!(decode(b"5\r\nhello\r\n5\r\nworld\r\n0\r\nA: 1\r\nB: 2\r\n\r\n", &small, 1).unwrap().len(), 10);
}

#[test]
fn tiny_chunks_in_long_size_lines_are_refused_whatever_the_limit_the_caller_sets() {
    // One byte in each chunk and a 100 byte size line: the lines add up to far
    // more than the data, and `max_head` alone (here 1 MiB) would not stop it.
    let big = Options { max_head: 1 << 20, ..options() };
    let line = format!("1;{}\r\nx\r\n", "e".repeat(100));
    let wire = format!("{}0\r\n\r\n", line.repeat(1000));
    for step in [1, usize::MAX] {
        assert!(matches!(decode(wire.as_bytes(), &big, step), Err(Error::TooLarge(_))), "by {step}");
    }
    // The same size lines in fewer chunks are fine.
    let wire = format!("{}0\r\n\r\n", line.repeat(100));
    assert_eq!(decode(wire.as_bytes(), &big, 1).unwrap().len(), 100);
}

/// A connection in memory: reads from `input` at most `step` bytes at a time,
/// and a signal interrupts every other read.
struct Pipe {
    step: usize,
    input: Cursor<Vec<u8>>,
    interrupted: bool,
}

impl Read for Pipe {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        self.interrupted = !self.interrupted;
        if self.interrupted {
            return Err(std::io::ErrorKind::Interrupted.into());
        }
        let n = buf.len().min(self.step);
        self.input.read(&mut buf[..n])
    }
}

/// Reads `wire` as the answer to a `method` request, arriving a byte at a
/// time and all at once. Both results must be the same.
fn read(method: &str, wire: &[u8], limits: &Options) -> Result<Response, Error> {
    let results: Vec<_> = [1, usize::MAX]
        .into_iter()
        .map(|step| receive(&mut Pipe { step, input: Cursor::new(wire.to_vec()), interrupted: false }, method, limits))
        .collect();
    assert_eq!(results[0], results[1], "{}", String::from_utf8_lossy(wire));
    results[0].clone()
}

fn body_of(method: &str, wire: &str) -> Result<Vec<u8>, Error> {
    read(method, wire.as_bytes(), &options()).map(|r| r.body)
}

#[test]
fn answers_read_the_same_whatever_the_split() {
    let ok = "HTTP/1.1 200 OK\r\n";
    assert_eq!(body_of("GET", &format!("{ok}Content-Length: 5\r\n\r\nhelloEXTRA")), Ok(b"hello".to_vec()));
    assert_eq!(body_of("GET", &format!("{ok}Content-Length: 0\r\n\r\n")), Ok(Vec::new()));
    assert_eq!(body_of("GET", &format!("{ok}Transfer-Encoding: chunked\r\n\r\n3\r\nabc\r\n2;x\r\nde\r\n0\r\nT: 1\r\n\r\n")), Ok(b"abcde".to_vec()));
    assert_eq!(body_of("GET", &format!("{ok}\r\nuntil the end")), Ok(b"until the end".to_vec()));
    assert_eq!(body_of("GET", &format!("{ok}\r\n")), Ok(Vec::new()));
    // No body for HEAD, even when the fields promise one.
    assert_eq!(body_of("HEAD", &format!("{ok}Content-Length: 5\r\n\r\n")), Ok(Vec::new()));
    // The head and its fields come through.
    let r = read("GET", b"HTTP/1.1 301 Moved\r\nLocation: /elsewhere\r\nContent-Length: 0\r\n\r\n", &options()).unwrap();
    assert_eq!((r.status, r.header("location")), (301, Some("/elsewhere")));
}

#[test]
fn interim_answers_are_skipped_up_to_a_limit() {
    let wire = "HTTP/1.1 100 Continue\r\n\r\nHTTP/1.1 102 Processing\r\nX: y\r\n\r\nHTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nhi";
    let r = read("POST", wire.as_bytes(), &options()).unwrap();
    assert_eq!((r.status, r.body.as_slice()), (200, &b"hi"[..]));
    let interim = "HTTP/1.1 100 Continue\r\n\r\n";
    let fits = format!("{}HTTP/1.1 200 OK\r\nContent-Length: 0\r\n\r\n", interim.repeat(MAX_INTERIM));
    assert_eq!(read("GET", fits.as_bytes(), &options()).unwrap().status, 200);
    let over = format!("{}HTTP/1.1 200 OK\r\nContent-Length: 0\r\n\r\n", interim.repeat(MAX_INTERIM + 1));
    assert!(matches!(read("GET", over.as_bytes(), &options()), Err(Error::TooLarge(_))));
    // Only interim answers, then the end: no answer at all.
    assert!(matches!(read("GET", interim.as_bytes(), &options()), Err(Error::Malformed(_))));
}

#[test]
fn a_body_that_ends_early_is_an_error_never_a_short_answer() {
    let cuts = [
        "",
        "HTTP/1.1 200 OK\r\nContent-Length: 5\r\n",
        "HTTP/1.1 200 OK\r\nContent-Length: 5\r\n\r\nhell",
        "HTTP/1.1 200 OK\r\nContent-Length: 5\r\n\r\n",
        "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n",
        "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n5\r\nhel",
        "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n5\r\nhello\r\n",
        "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n5\r\nhello\r\n0\r\n",
        "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n5\r\nhello\r\n0\r\nT: 1\r\n",
    ];
    for wire in cuts {
        assert!(matches!(body_of("GET", wire), Err(Error::Malformed(_))), "{wire:?}");
    }
}

#[test]
fn answers_over_a_limit_are_too_large() {
    let small = Options { max_body: 10, max_head: 60, max_headers: 3, ..options() };
    let too_large = |wire: String| matches!(read("GET", wire.as_bytes(), &small), Err(Error::TooLarge(_)));
    let ok = |wire: String| read("GET", wire.as_bytes(), &small).unwrap().body.len();
    assert!(too_large(format!("HTTP/1.1 200 OK\r\nContent-Length: 11\r\n\r\n{}", "x".repeat(11))));
    assert_eq!(ok(format!("HTTP/1.1 200 OK\r\nContent-Length: 10\r\n\r\n{}", "x".repeat(10))), 10);
    assert!(too_large(format!("HTTP/1.1 200 OK\r\n\r\n{}", "x".repeat(11))));
    assert_eq!(ok(format!("HTTP/1.1 200 OK\r\n\r\n{}", "x".repeat(10))), 10);
    assert!(too_large(format!("HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n6\r\n{0}\r\n6\r\n{0}\r\n0\r\n\r\n", "x".repeat(6))));
    assert_eq!(ok(format!("HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n5\r\n{0}\r\n5\r\n{0}\r\n0\r\n\r\n", "x".repeat(5))), 10);
    assert!(too_large(format!("HTTP/1.1 200 OK\r\nX: {}\r\n\r\n", "y".repeat(60))));
    assert!(too_large("HTTP/1.1 200 OK\r\nA: 1\r\nB: 2\r\nC: 3\r\nD: 4\r\n\r\n".to_string()));
}

// Over real sockets.

fn router() -> Router<Handler> {
    Router::new()
        .route("GET", "/hi/:name", Box::new(|call: &Call| {
            Served::text(200, &format!("hi {}?{}", call.param("name").unwrap(), call.request.query.as_deref().unwrap_or("")))
        }) as Handler)
        .route("POST", "/echo", Box::new(|call: &Call| {
            let text = format!("{} {}", call.request.header("x-id").unwrap_or("-"), String::from_utf8_lossy(call.body));
            Served::text(201, &text)
        }) as Handler)
        .route("GET", "/old", Box::new(|_: &Call| Served::new(301).header("Location", "/hi/new").unwrap()) as Handler)
}

fn bind() -> (TcpListener, SocketAddr) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    (listener, address)
}

#[test]
fn the_client_talks_to_the_stack_server() {
    let (listener, address) = bind();
    std::thread::spawn(move || serve(listener, router()));
    let ask = |request: Request| send(&request, &options()).unwrap();
    let r = ask(get(&format!("http://{address}/hi/ann?x=1")));
    assert_eq!((r.status, r.body.as_slice()), (200, &b"hi ann?x=1"[..]));
    assert_eq!(r.header("Content-Type"), Some("text/plain; charset=utf-8"));
    let post = Request::new("POST", &format!("http://{address}/echo")).unwrap().header("X-Id", "42").unwrap();
    let r = ask(post.body(b"some bytes"));
    assert_eq!((r.status, r.body.as_slice()), (201, &b"42 some bytes"[..]));
    // An answer that says no is an answer, not an error.
    assert_eq!(ask(get(&format!("http://{address}/nope"))).status, 404);
    assert_eq!(ask(Request::new("DELETE", &format!("http://{address}/old")).unwrap()).status, 405);
    // A redirect is shown, not followed.
    let r = ask(get(&format!("http://{address}/old")));
    assert_eq!((r.status, r.header("location")), (301, Some("/hi/new")));
    // A name that resolves to the loopback works too.
    let r = ask(get(&format!("http://localhost:{}/hi/dns", address.port())));
    assert_eq!(r.body, b"hi dns?");
}

/// Accepts one connection, reads the request (head and its body), then
/// sends `script` `step` bytes at a time and closes. Gives back the request.
fn peer(script: Vec<u8>, step: usize) -> (SocketAddr, std::thread::JoinHandle<Vec<u8>>) {
    let (listener, address) = bind();
    let thread = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        stream.set_nodelay(true).unwrap();
        let mut request = Vec::new();
        let mut byte = [0u8; 1];
        while !request.ends_with(b"\r\n\r\n") {
            stream.read_exact(&mut byte).unwrap();
            request.push(byte[0]);
        }
        let text = String::from_utf8_lossy(&request).to_lowercase();
        let length = text.split("content-length: ").nth(1).map_or(0, |t| t.split("\r\n").next().unwrap().parse().unwrap());
        let mut body = vec![0u8; length];
        stream.read_exact(&mut body).unwrap();
        request.extend_from_slice(&body);
        for piece in script.chunks(step) {
            if stream.write_all(piece).is_err() {
                break;
            }
        }
        request
    });
    (address, thread)
}

#[test]
fn a_peer_is_read_the_same_all_at_once_and_a_byte_at_a_time() {
    let chunked = "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n3;e=1\r\nabc\r\n3\r\ndef\r\n0\r\nT: 1\r\n\r\n";
    let cases: [(&str, &str, &str); 5] = [
        ("GET", "HTTP/1.1 200 OK\r\nContent-Length: 5\r\n\r\nhello", "hello"),
        ("GET", chunked, "abcdef"),
        ("GET", "HTTP/1.0 200 OK\r\n\r\nuntil close", "until close"),
        ("GET", "HTTP/1.1 100 Continue\r\n\r\nHTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok", "ok"),
        ("HEAD", "HTTP/1.1 200 OK\r\nContent-Length: 5\r\n\r\n", ""),
    ];
    for (method, script, body) in cases {
        for step in [usize::MAX, 1] {
            let (address, thread) = peer(script.as_bytes().to_vec(), step);
            let request = Request::new(method, &format!("http://{address}/x")).unwrap();
            let r = send(&request, &options()).unwrap();
            assert_eq!(r.body, body.as_bytes(), "{script:?} by {step}");
            let want = format!("{method} /x HTTP/1.1\r\nHost: {address}\r\nConnection: close\r\n\r\n");
            assert_eq!(String::from_utf8(thread.join().unwrap()).unwrap(), want);
        }
    }
    let (address, thread) = peer(b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\n\r\n".to_vec(), 1);
    let request = Request::new("POST", &format!("http://{address}/p?q=1")).unwrap().header("X-A", "b").unwrap().body(b"payload");
    send(&request, &options()).unwrap();
    let want = format!("POST /p?q=1 HTTP/1.1\r\nHost: {address}\r\nX-A: b\r\nContent-Length: 7\r\nConnection: close\r\n\r\npayload");
    assert_eq!(String::from_utf8(thread.join().unwrap()).unwrap(), want);
}

/// The body of an answer read with `open`, as text, or the kind of error
/// that ended it.
fn opened_body(script: &str, step: usize) -> Result<String, std::io::ErrorKind> {
    let (address, _thread) = peer(script.as_bytes().to_vec(), step);
    let opened = open(&get(&format!("http://{address}/s")), &options()).unwrap();
    let mut body = String::new();
    let mut reader = opened.body;
    let mut buf = [0u8; 3];
    loop {
        match reader.read(&mut buf) {
            Ok(0) => return Ok(body),
            Ok(n) => body.push_str(std::str::from_utf8(&buf[..n]).unwrap()),
            Err(e) => return Err(e.kind()),
        }
    }
}

#[test]
fn an_opened_answer_gives_its_head_and_then_its_body_as_it_comes() {
    for step in [usize::MAX, 1] {
        let until_close = "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\n\r\ndata: 1\n\ndata: 2\n\n";
        assert_eq!(opened_body(until_close, step), Ok("data: 1\n\ndata: 2\n\n".to_string()), "by {step}");
        // A length ends the body there, whatever follows it.
        let sized = "HTTP/1.1 200 OK\r\nContent-Length: 4\r\n\r\nabcdEXTRA";
        assert_eq!(opened_body(sized, step), Ok("abcd".to_string()), "by {step}");
        // A close before the length is an error, never a short body.
        let short = "HTTP/1.1 200 OK\r\nContent-Length: 9\r\n\r\nabc";
        assert_eq!(opened_body(short, step), Err(std::io::ErrorKind::UnexpectedEof), "by {step}");
        let interim = "HTTP/1.1 103 Early Hints\r\n\r\nHTTP/1.1 204 No Content\r\n\r\n";
        assert_eq!(opened_body(interim, step), Ok(String::new()), "by {step}");
    }
    let (address, _thread) = peer(b"HTTP/1.1 200 OK\r\nX-A: b\r\n\r\n".to_vec(), 1);
    let opened = open(&get(&format!("http://{address}/s")), &options()).unwrap();
    assert_eq!((opened.head.status, opened.head.header("x-a")), (200, Some("b")));
    let (address, _thread) = peer(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n1\r\na\r\n0\r\n\r\n".to_vec(), 1);
    assert!(matches!(open(&get(&format!("http://{address}/s")), &options()), Err(Error::Malformed(_))));
    let (address, _thread) = peer(b"HTTP/1.1 200 OK\r\nX-A".to_vec(), 1);
    assert!(matches!(open(&get(&format!("http://{address}/s")), &options()), Err(Error::Malformed(_))));
}

#[test]
fn a_peer_that_sends_a_broken_answer_gets_an_error() {
    let cases: [(&str, fn(&Error) -> bool); 4] = [
        ("HTTP/1.1 200 OK\r\nContent-Length: 1\r\nContent-Length: 2\r\n\r\nab", |e| matches!(e, Error::Malformed(_))),
        ("HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n5\r\nhel", |e| matches!(e, Error::Malformed(_))),
        ("garbage\r\n\r\n", |e| matches!(e, Error::Malformed(_))),
        ("HTTP/1.1 200 OK\r\nContent-Length: 99999999\r\n\r\n", |e| matches!(e, Error::TooLarge(_))),
    ];
    for (script, expected) in cases {
        let (address, thread) = peer(script.as_bytes().to_vec(), usize::MAX);
        let error = send(&get(&format!("http://{address}/")), &options()).unwrap_err();
        assert!(expected(&error), "{script:?} gave {error:?}");
        thread.join().unwrap();
    }
}

#[test]
// On macOS the reset that the close sends drops the answer the client had not read yet.
#[cfg_attr(target_os = "macos", ignore = "macOS drops unread data when the peer resets")]
fn an_answer_sent_before_the_body_was_read_still_counts() {
    let (listener, address) = bind();
    let peer = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        stream.read_exact(&mut [0u8; 1]).unwrap();
        stream.write_all(b"HTTP/1.1 413 Content Too Large\r\nContent-Length: 0\r\n\r\n").unwrap();
        // Closes here, with most of the request unread: more than any socket buffers.
    });
    let request = Request::new("POST", &format!("http://{address}/")).unwrap().body(&vec![b'x'; 64 << 20]);
    assert_eq!(send(&request, &options()).map(|r| r.status), Ok(413));
    peer.join().unwrap();
}

#[test]
fn refusals_timeouts_and_a_trickling_peer_are_told_apart() {
    // Nothing listens: bind, note the port, close.
    let (listener, address) = bind();
    drop(listener);
    assert!(matches!(send(&get(&format!("http://{address}/")), &options()), Err(Error::Connect(_))));
    assert!(matches!(Request::new("GET", "https://h/"), Err(Error::BadUrl(_))));
    assert!(matches!(Request::new("GET", "http://u@h/"), Err(Error::BadUrl(_))));
    assert!(matches!(get("http://h/").header("Host", "x"), Err(Error::BadRequest(_))));

    let endless = Options { timeout: Duration::MAX, ..options() };
    assert!(matches!(send(&get(&format!("http://{address}/")), &endless), Err(Error::BadRequest(_))));

    let quick = Options { timeout: Duration::from_millis(300), ..options() };
    // Accepts and says nothing.
    let (listener, address) = bind();
    let silent = std::thread::spawn(move || {
        let held = listener.accept().unwrap();
        std::thread::sleep(Duration::from_millis(1500));
        drop(held);
    });
    let started = Instant::now();
    assert_eq!(send(&get(&format!("http://{address}/")), &quick), Err(Error::Timeout));
    assert!(started.elapsed() < Duration::from_millis(1200), "{:?}", started.elapsed());
    silent.join().unwrap();

    // Sends a byte every 40 ms, a head that never ends (for 4 s): the one
    // deadline still stops the caller.
    let (listener, address) = bind();
    let trickle = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        for byte in b"HTTP/1.1 200 OK\r\nX: ".iter().chain(&[b'a'; 100]) {
            if stream.write_all(&[*byte]).is_err() {
                break;
            }
            std::thread::sleep(Duration::from_millis(40));
        }
    });
    let started = Instant::now();
    assert_eq!(send(&get(&format!("http://{address}/")), &quick), Err(Error::Timeout));
    assert!(started.elapsed() < Duration::from_millis(1200), "{:?}", started.elapsed());
    trickle.join().unwrap();

    // The same with a body that trickles in after a good head.
    let (listener, address) = bind();
    let slow_body = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let _ = stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 100\r\n\r\n");
        for _ in 0..100 {
            if stream.write_all(b"a").is_err() {
                break;
            }
            std::thread::sleep(Duration::from_millis(40));
        }
    });
    assert_eq!(send(&get(&format!("http://{address}/")), &quick), Err(Error::Timeout));
    slow_body.join().unwrap();
}

#[test]
fn a_write_is_given_at_most_a_slice_so_the_deadline_is_checked_between_slices() {
    // On macOS the timeout of a socket counts each wait for room, not the
    // whole `write`, so a large one to a slow reader never ends. A reader
    // that takes everything at once shows what one `write` was given.
    let (listener, address) = bind();
    let reader = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut all = Vec::new();
        stream.read_to_end(&mut all).unwrap();
        all.len()
    });
    let stream = std::net::TcpStream::connect(address).unwrap();
    let mut within = Within { stream, deadline: Instant::now() + Duration::from_secs(30) };
    assert_eq!(within.write(&vec![0u8; 4 * WRITE_SLICE]).unwrap(), WRITE_SLICE);
    drop(within);
    assert_eq!(reader.join().unwrap(), WRITE_SLICE);
}

#[test]
fn a_peer_that_reads_slowly_cannot_hold_a_request_past_the_deadline() {
    // A body far bigger than the socket buffers, and a peer that takes
    // 64 KiB every 50 ms and gives up after 3 s. Each `write` makes some
    // progress, so a timeout that is set once never fires.
    let (listener, address) = bind();
    let peer = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let started = Instant::now();
        let mut buf = vec![0u8; 64 * 1024];
        while started.elapsed() < Duration::from_secs(3) {
            std::thread::sleep(Duration::from_millis(50));
            if stream.read(&mut buf).unwrap_or(0) == 0 {
                break;
            }
        }
    });
    let request = Request::new("POST", &format!("http://{address}/")).unwrap().body(&vec![b'x'; 32 * 1024 * 1024]);
    let quick = Options { timeout: Duration::from_millis(500), ..options() };
    let started = Instant::now();
    assert_eq!(send(&request, &quick), Err(Error::Timeout));
    assert!(started.elapsed() < Duration::from_millis(1500), "{:?}", started.elapsed());
    peer.join().unwrap();
}

#[test]
fn looking_up_a_host_has_the_deadline_too() {
    // A lookup that takes 1.5 s, against a deadline in 200 ms.
    let started = Instant::now();
    let slow = resolve(started + Duration::from_millis(200), || {
        std::thread::sleep(Duration::from_millis(1500));
        Ok(Vec::new())
    });
    assert_eq!(slow, Err(Error::Timeout));
    assert!(started.elapsed() < Duration::from_millis(1000), "{:?}", started.elapsed());
    // A quick one is found, and its failure is told as a failure to connect.
    let address: SocketAddr = "127.0.0.1:80".parse().unwrap();
    assert_eq!(resolve(Instant::now() + Duration::from_secs(30), move || Ok(vec![address])), Ok(vec![address]));
    let refused = resolve(Instant::now() + Duration::from_secs(30), || Err(std::io::ErrorKind::NotFound.into()));
    assert_eq!(refused, Err(Error::Connect(std::io::ErrorKind::NotFound)));
}
mod websocket;
