//! The part that touches the disk: find the file, open it, send it in pieces.
//!
//! Owns: `Files`, which turns a request into a `Response`, and `mount`,
//! which puts it on a router. Every decision it needs comes from the pure
//! modules; what stays here is the file system and the clock.
//! Never absorbs: the rules of paths, conditions and ranges (`path`,
//! `condition`, `range`, `plan`), or the socket (`server`).
//! The properties it keeps, tested in `tests.rs`: a file is never read
//! whole: it goes out in pieces of at most `PIECE` bytes (`Response::
//! streaming_sized`, with the length in `Content-Length`); the length and the
//! time come from the open handle, so they describe the file that is sent,
//! not another one put in its place after a `stat`; a file that grows
//! while it is sent is cut at the length that was promised, and one that
//! shrinks gives an error, which makes the server cut the body and close the
//! connection, so the client sees fewer bytes than `Content-Length` and
//! knows it has a part (the 200 and its head are already out; nothing else can
//! be said); a link that leads out of the folder is not followed (404), and
//! neither is one that leads to a hidden file inside it; a directory, a
//! device, a pipe and anything that cannot be resolved is 404, and a file
//! this process may not read is 403; `Files::new` refuses what is not a
//! folder and a prefix that the router could not match.
//!
//! The decision on links: the real path of the file (every link resolved) must
//! lie under the real path of the folder, checked on each request. A link
//! inside the folder to another place inside it works. Between that check
//! and the open, someone who can write in the folder could swap a link; the
//! folder must not be writable by the people it is served to. No `O_NOFOLLOW`
//! walk is done: std has none, and a swap needs write access anyway.
//!
//! Only `GET` is routed here (`HEAD` is `GET` without the body, which `server`
//! does); so for any other method on a path, `server` answers 405 with `Allow:
//! GET`. `Files::respond` itself answers 405 with `Allow: GET, HEAD`, for
//! a caller that routes every method to it. A path that goes deeper than
//! `MAX_DEPTH` names is 404, as the router has no pattern for the rest of a path.

use crate::path::{self, Refusal};
use crate::plan::{self, Meta, Plan};
use http::request::Request;
use http::response::Response;
use http::router::Router;
use server::{Call, Handler};
use std::fs::{self, File};
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

/// The most bytes of a file in one piece, so memory use does not grow with the file.
pub const PIECE: usize = 64 * 1024;
/// How many names deep below the prefix `mount` serves.
pub const MAX_DEPTH: usize = 16;

/// What `Files::immutable(true)` sends: kept for a year, and not asked for
/// again on reload (RFC 8246).
pub const IMMUTABLE: &str = "public, max-age=31536000, immutable";

/// A folder, served under a prefix.
#[derive(Clone, Debug)]
pub struct Files {
    /// The real path of the folder.
    root: PathBuf,
    prefix: String,
    dotfiles: bool,
    immutable: bool,
}

impl Files {
    /// Serves `root` at `prefix`: `""` for the whole site, or `/static`.
    /// Fails if `root` is not a folder, or the prefix is not `""` or a path
    /// that starts with a slash and has no `%`, `?` or `#` or trailing slash.
    pub fn new(root: impl AsRef<Path>, prefix: &str) -> io::Result<Files> {
        let root = fs::canonicalize(root)?;
        if !root.is_dir() {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "not a folder"));
        }
        let plain = prefix.is_empty() || (prefix.starts_with('/') && !prefix.ends_with('/') && !prefix.contains(['%', '?', '#', ':']));
        if !plain {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "the prefix must be empty or like /static"));
        }
        Ok(Files { root, prefix: prefix.to_string(), dotfiles: false, immutable: false })
    }

    /// Whether names that start with a dot are served (not by default).
    pub fn serve_dotfiles(mut self, yes: bool) -> Files {
        self.dotfiles = yes;
        self
    }

    /// Whether every file here has its content in its name, as `assets`
    /// writes them, so a browser may keep it for good: each answer with the
    /// file (200, 206) or that it is unchanged (304, which carries what the
    /// 200 would, RFC 9110 section 15.4.5) says
    /// `Cache-Control: public, max-age=31536000, immutable` (RFC 8246). Not
    /// by default, since a file whose bytes change under the same name would
    /// then be kept stale for a year.
    pub fn immutable(mut self, yes: bool) -> Files {
        self.immutable = yes;
        self
    }

    /// Routes `GET` for the prefix and up to `MAX_DEPTH` names below it here.
    pub fn mount(self, mut router: Router<Handler>) -> Router<Handler> {
        let files = Arc::new(self);
        for depth in 0..=MAX_DEPTH {
            let mut pattern = files.prefix.clone();
            for i in 0..depth {
                pattern.push_str(&format!("/:name{i}"));
            }
            let files = Arc::clone(&files);
            let handler = move |call: &Call| files.respond(call.request);
            router = router.route("GET", if pattern.is_empty() { "/" } else { &pattern }, Box::new(handler) as Handler);
        }
        router
    }

    /// The answer to `request`, by the clock of this machine.
    pub fn respond(&self, request: &Request) -> Response {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
        self.respond_at(request, now)
    }

    /// The answer to `request` at `now` (seconds since the epoch).
    pub fn respond_at(&self, request: &Request, now: i64) -> Response {
        let (plan, file) = match self.decide(request, now) {
            Ok((mut plan, file)) => {
                if self.immutable && matches!(plan.status, 200 | 206 | 304) {
                    plan.headers.push(("Cache-Control", IMMUTABLE.to_string()));
                }
                (plan, file)
            }
            Err(status) => (Plan { status, headers: Vec::new(), body: None }, None),
        };
        finish(plan, file, now)
    }

    fn decide(&self, request: &Request, now: i64) -> Result<(Plan, Option<File>), u16> {
        if let Some(refused) = plan::check_method(&request.method) {
            return Ok((refused, None));
        }
        let names = path::resolve(&self.prefix, &request.path, self.dotfiles).map_err(|r| match r {
            Refusal::BadEncoding => 400u16,
            Refusal::Outside => 404,
        })?;
        let real = self.find(&names)?;
        let file = File::open(&real).map_err(open_status)?;
        let meta = file.metadata().map_err(open_status)?;
        if !meta.is_file() {
            return Err(404);
        }
        let modified = meta.modified().map_err(|_| 500u16)?;
        let (secs, nanos) = modified.duration_since(UNIX_EPOCH).map_or((0, 0), |d| (d.as_secs() as i64, d.subsec_nanos()));
        let name = names.last().map_or("", String::as_str);
        let plan = plan::plan(request, &Meta { name, len: meta.len(), secs, nanos }, now);
        Ok((plan, Some(file)))
    }

    /// The real path of the file `names` means, if it is a file under the folder.
    fn find(&self, names: &[String]) -> Result<PathBuf, u16> {
        let mut wanted = self.root.clone();
        wanted.extend(names);
        let real = fs::canonicalize(&wanted).map_err(|e| if e.kind() == io::ErrorKind::PermissionDenied { 403u16 } else { 404 })?;
        let Ok(inside) = real.strip_prefix(&self.root) else { return Err(404) };
        // A link inside the folder must not lead to a name that is hidden.
        let hides = inside.components().enumerate().any(|(i, c)| match c {
            Component::Normal(name) => path::hidden(&name.to_string_lossy(), i == 0),
            _ => true,
        });
        if hides && !self.dotfiles {
            return Err(404);
        }
        // A pipe would block `open`, so look before opening.
        match fs::metadata(&real) {
            Ok(meta) if meta.is_file() => Ok(real),
            Ok(_) => Err(404),
            Err(e) => Err(open_status(e)),
        }
    }
}

fn open_status(e: io::Error) -> u16 {
    match e.kind() {
        io::ErrorKind::NotFound => 404,
        io::ErrorKind::PermissionDenied => 403,
        _ => 500,
    }
}

/// A plan as a response: the body is the file, from its first byte.
fn finish(plan: Plan, file: Option<File>, now: i64) -> Response {
    let mut response = match (plan.body, file) {
        (Some((first, count)), Some(mut file)) => match file.seek(SeekFrom::Start(first)) {
            Ok(_) => Response::streaming_sized(plan.status, count, Pieces { file, left: count }),
            Err(_) => return finish(Plan { status: 500, headers: Vec::new(), body: None }, None, now),
        },
        _ if plan.status == 304 => Response::new(304),
        _ => Response::text(plan.status, message(plan.status)),
    };
    // `Date` on every answer (RFC 9110 section 6.6.1).
    let date = crate::date::format(now);
    for (name, value) in plan.headers.iter().map(|(n, v)| (*n, v.as_str())).chain([("Date", date.as_str())]) {
        response = response.header(name, value).expect("these names and values are valid");
    }
    response
}

fn message(status: u16) -> &'static str {
    match status {
        400 => "bad request",
        403 => "forbidden",
        404 => "not found",
        405 => "method not allowed",
        412 => "precondition failed",
        416 => "range not satisfiable",
        _ => "internal server error",
    }
}

/// The pieces of a file: at most `left` bytes in all, `PIECE` at a time.
struct Pieces {
    file: File,
    left: u64,
}

impl Iterator for Pieces {
    type Item = io::Result<Vec<u8>>;

    fn next(&mut self) -> Option<io::Result<Vec<u8>>> {
        if self.left == 0 {
            return None;
        }
        let mut piece = vec![0u8; self.left.min(PIECE as u64) as usize];
        loop {
            match self.file.read(&mut piece) {
                Ok(0) => {
                    self.left = 0;
                    return Some(Err(io::Error::new(io::ErrorKind::UnexpectedEof, "the file got shorter while it was sent")));
                }
                Ok(n) => {
                    piece.truncate(n);
                    self.left -= n as u64;
                    return Some(Ok(piece));
                }
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(e) => {
                    self.left = 0;
                    return Some(Err(e));
                }
            }
        }
    }
}
