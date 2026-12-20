//! One HTTP event (payload version 2.0, as a Lambda function URL and an API
//! Gateway HTTP API send it) in, the app's answer out, both as JSON.
//!
//! Owns: checking every field of the event before it becomes a request line
//! or a header, and the shape of the answer Lambda expects.
//! Never absorbs: routing and answering, which are `server::handle`'s.

use crate::base64;
use client::Options;
use http::router::Router;
use json::Value;
use server::Handler;
use std::io::{self, Cursor, Read, Write};

/// The largest answer Lambda takes from a function (6 MB).
const MAX_ANSWER: usize = 6 * 1024 * 1024;

/// Why an event got no answer from the app.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BadEvent {
    /// Not JSON at all.
    NotJson,
    /// A field the event must have is missing or of the wrong kind.
    Missing(&'static str),
    /// A field holds bytes that could end its line in the request.
    Unsafe(&'static str),
    /// `body` is marked base64 but is not.
    BadBody,
    /// The app's answer could not be read back (too large, say).
    NoAnswer,
}

/// Answers the event `event` with `router`, giving the JSON Lambda expects.
pub fn invoke(event: &str, router: &Router<Handler>) -> Result<String, BadEvent> {
    let event = json::decode(event).map_err(|_| BadEvent::NotJson)?;
    let (method, request) = request_bytes(&event)?;
    let mut pipe = Pipe { input: Cursor::new(request), output: Vec::new() };
    server::handle(&mut pipe, router).map_err(|_| BadEvent::NoAnswer)?;
    let options = Options { max_body: MAX_ANSWER, ..Options::default() };
    let answer = client::receive(&mut Cursor::new(pipe.output), &method, &options).map_err(|_| BadEvent::NoAnswer)?;
    Ok(json::encode(&answer_value(&answer)))
}

/// The request the event stands for, written as HTTP/1.1, and its method.
fn request_bytes(event: &Value) -> Result<(String, Vec<u8>), BadEvent> {
    let method = event
        .get("requestContext")
        .and_then(|c| c.get("http"))
        .and_then(|h| h.get("method"))
        .and_then(Value::as_str)
        .ok_or(BadEvent::Missing("requestContext.http.method"))?;
    if method.is_empty() || !method.bytes().all(is_token) {
        return Err(BadEvent::Unsafe("method"));
    }
    let path = event.get("rawPath").and_then(Value::as_str).ok_or(BadEvent::Missing("rawPath"))?;
    if !path.starts_with('/') || !path.bytes().all(is_target) {
        return Err(BadEvent::Unsafe("rawPath"));
    }
    let query = match event.get("rawQueryString") {
        None => "",
        Some(q) => q.as_str().ok_or(BadEvent::Missing("rawQueryString"))?,
    };
    if !query.bytes().all(is_target) {
        return Err(BadEvent::Unsafe("rawQueryString"));
    }
    let mut head = format!("{method} {path}{}{query} HTTP/1.1\r\n", if query.is_empty() { "" } else { "?" });
    let mut has_host = false;
    match event.get("headers") {
        None => {}
        Some(Value::Object(headers)) => {
            for (name, value) in headers {
                let value = value.as_str().ok_or(BadEvent::Missing("headers"))?;
                if name.is_empty() || !name.bytes().all(is_token) {
                    return Err(BadEvent::Unsafe("header name"));
                }
                if !value.bytes().all(is_field_byte) {
                    return Err(BadEvent::Unsafe("header value"));
                }
                // The body's own length and this one exchange's framing are
                // ours to say, never the client's.
                match name.to_ascii_lowercase().as_str() {
                    "content-length" | "transfer-encoding" | "connection" | "keep-alive" | "te" | "upgrade" => continue,
                    "host" => has_host = true,
                    _ => {}
                }
                head.push_str(&format!("{name}: {value}\r\n"));
            }
        }
        Some(_) => return Err(BadEvent::Missing("headers")),
    }
    if !has_host {
        head.push_str("Host: lambda\r\n");
    }
    match event.get("cookies") {
        None => {}
        Some(Value::Array(cookies)) => {
            let mut pairs = Vec::new();
            for cookie in cookies {
                let cookie = cookie.as_str().ok_or(BadEvent::Missing("cookies"))?;
                if cookie.is_empty() || !cookie.bytes().all(|b| is_field_byte(b) && b != b';') {
                    return Err(BadEvent::Unsafe("cookie"));
                }
                pairs.push(cookie);
            }
            if !pairs.is_empty() {
                head.push_str(&format!("Cookie: {}\r\n", pairs.join("; ")));
            }
        }
        Some(_) => return Err(BadEvent::Missing("cookies")),
    }
    let body = match (event.get("body"), event.get("isBase64Encoded")) {
        (None | Some(Value::Null), _) => Vec::new(),
        (Some(Value::String(text)), Some(Value::Bool(true))) => base64::decode(text).ok_or(BadEvent::BadBody)?,
        (Some(Value::String(text)), _) => text.as_bytes().to_vec(),
        (Some(_), _) => return Err(BadEvent::Missing("body")),
    };
    head.push_str(&format!("Content-Length: {}\r\nConnection: close\r\n\r\n", body.len()));
    let mut bytes = head.into_bytes();
    bytes.extend_from_slice(&body);
    Ok((method.to_owned(), bytes))
}

/// The app's answer as Lambda expects it.
fn answer_value(answer: &client::Response) -> Value {
    let mut headers: Vec<(String, Value)> = Vec::new();
    let mut cookies = Vec::new();
    for (name, value) in &answer.headers {
        let name = name.to_ascii_lowercase();
        match name.as_str() {
            // Each cookie on its own: joined with commas they would be read
            // as one (a date in `Expires` has a comma of its own).
            "set-cookie" => cookies.push(Value::String(value.clone())),
            "connection" | "keep-alive" | "transfer-encoding" | "content-length" => {}
            _ => match headers.iter_mut().find(|(n, _)| *n == name) {
                Some((_, Value::String(joined))) => {
                    joined.push_str(", ");
                    joined.push_str(value);
                }
                _ => headers.push((name, Value::String(value.clone()))),
            },
        }
    }
    let (body, encoded) = match std::str::from_utf8(&answer.body) {
        Ok(text) => (text.to_owned(), false),
        Err(_) => (base64::encode(&answer.body), true),
    };
    Value::Object(vec![
        ("statusCode".into(), Value::Number(f64::from(answer.status))),
        ("headers".into(), Value::Object(headers)),
        ("cookies".into(), Value::Array(cookies)),
        ("body".into(), Value::String(body)),
        ("isBase64Encoded".into(), Value::Bool(encoded)),
    ])
}

/// A token (RFC 9110 section 5.6.2): a method or a field name.
fn is_token(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&b)
}

/// A byte of a request target: visible ASCII, so no blank and no line end.
fn is_target(b: u8) -> bool {
    b.is_ascii_graphic()
}

/// A byte of a field value: anything but a control character other than tab.
fn is_field_byte(b: u8) -> bool {
    b == b'\t' || (b' '..=b'~').contains(&b) || b >= 0x80
}

/// The request in, the answer out, for `server::handle`.
struct Pipe {
    input: Cursor<Vec<u8>>,
    output: Vec<u8>,
}

impl Read for Pipe {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.input.read(buf)
    }
}

impl Write for Pipe {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.output.extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
