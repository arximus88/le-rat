//! What to answer for a file that exists: status, fields and which bytes.
//!
//! Owns: `check_method` and `plan`, the whole decision of a response, as
//! data. The numbers it needs (length, modification time, now) are
//! arguments, so no test needs a file, a clock or a socket.
//! Never absorbs: opening or reading the file, or writing the answer
//! (`serve`).
//! The properties it keeps, tested in `tests.rs`: only `GET` and `HEAD` are
//! served; any other method is 405 with `Allow: GET, HEAD` (RFC 9110 section
//! 15.5.6); a whole file is 200 with `Content-Type`, `X-Content-Type-Options:
//! nosniff`, `ETag`, `Last-Modified` and `Accept-Ranges: bytes`; the
//! preconditions come before `Range` (section 13.2.2, and 14.2: a `Range` is
//! ignored when the answer would be 304); a 304 carries the `ETag` and
//! `Last-Modified` and no body (section 15.4.5), a 412 nothing; one satisfiable
//! range is 206 with `Content-Range: bytes first-last/length` and exactly
//! those bytes; an unsatisfiable one is 416 with `Content-Range: bytes */length`;
//! `Range` is only for `GET` (section 14.2), so `HEAD` says what `GET`
//! says, whole; with `If-Range` false, `Range` is ignored and the whole file
//! goes out.

use crate::condition::{self, Conditions, Validators, Verdict};
use crate::mime;
use crate::range::{self, Selection};
use http::request::Request;

/// What is known of the file.
#[derive(Clone, Copy, Debug)]
pub struct Meta<'a> {
    /// The last name of the path, for the content type.
    pub name: &'a str,
    pub len: u64,
    /// The modification time: seconds since the epoch, and nanoseconds.
    pub secs: i64,
    pub nanos: u32,
}

/// The answer, as data.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan {
    pub status: u16,
    pub headers: Vec<(&'static str, String)>,
    /// The first byte and how many bytes of the file to send, if any.
    pub body: Option<(u64, u64)>,
}

/// The answer to a method that is not `GET` or `HEAD`, or None.
pub fn check_method(method: &str) -> Option<Plan> {
    match method {
        "GET" | "HEAD" => None,
        _ => Some(Plan { status: 405, headers: vec![("Allow", "GET, HEAD".to_string())], body: None }),
    }
}

/// The answer to `request` (a `GET` or `HEAD`) for the file `meta`, at `now`.
pub fn plan(request: &Request, meta: &Meta, now: i64) -> Plan {
    let v = Validators::new(meta.len, meta.secs, meta.nanos, now);
    let conditions = Conditions {
        if_match: field(request, "if-match"),
        if_unmodified_since: field(request, "if-unmodified-since"),
        if_none_match: field(request, "if-none-match"),
        if_modified_since: field(request, "if-modified-since"),
        if_range: field(request, "if-range"),
    };
    let validators = vec![("ETag", v.etag()), ("Last-Modified", crate::date::format(v.last_modified))];
    match condition::evaluate(&request.method, &conditions, &v, now) {
        Verdict::NotModified => return Plan { status: 304, headers: validators, body: None },
        Verdict::PreconditionFailed => return Plan { status: 412, headers: Vec::new(), body: None },
        Verdict::Proceed => {}
    }
    let wanted = field(request, "range");
    let if_range_ok = conditions.if_range.as_deref().map_or(true, |field| condition::if_range_holds(field, &v, now));
    let applies = request.method == "GET" && if_range_ok;
    let selection = match &wanted {
        Some(value) if applies => range::select(value, meta.len),
        _ => Selection::Whole,
    };
    let mut headers = validators;
    match selection {
        Selection::Unsatisfiable => {
            return Plan { status: 416, headers: vec![("Content-Range", format!("bytes */{}", meta.len))], body: None };
        }
        Selection::Whole => {}
        Selection::Partial { first, last } => headers.push(("Content-Range", format!("bytes {first}-{last}/{}", meta.len))),
    }
    headers.push(("Content-Type", mime::content_type(meta.name).to_string()));
    headers.push(("X-Content-Type-Options", "nosniff".to_string()));
    headers.push(("Accept-Ranges", "bytes".to_string()));
    match selection {
        Selection::Partial { first, last } => Plan { status: 206, headers, body: Some((first, last - first + 1)) },
        _ => Plan { status: 200, headers, body: Some((0, meta.len)) },
    }
}

/// All the lines of a field, joined with `, `: None when it is absent.
fn field(request: &Request, name: &str) -> Option<String> {
    let lines: Vec<&str> =
        request.headers.iter().filter(|(n, _)| n.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str()).collect();
    if lines.is_empty() { None } else { Some(lines.join(", ")) }
}
