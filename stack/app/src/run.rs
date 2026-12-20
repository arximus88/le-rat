// Copyright 2026 Open Rattle contributors
// SPDX-License-Identifier: Apache-2.0

//! The part that touches the disk and the socket: each command, done.
//!
//! Every decision comes from the pure modules (`args`, `template`, `page`,
//! `watch`);
//! what stays here is making folders, reading and writing files, and
//! listening.

use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::time::{Duration, UNIX_EPOCH};

use assets::Manifest;
use files::Files;
use http::response::Response;
use http::router::Router;
use server::{Call, Handler};

use crate::page;
use crate::template;
use crate::watch::{self, Snapshot};

/// Writes a new app called `name` into `parent/name` and gives that folder.
/// Refuses a name `template::valid_name` refuses, and a folder that is
/// already there, before writing anything.
pub fn create(parent: &Path, name: &str) -> io::Result<PathBuf> {
    let files = template::files(name).ok_or_else(|| {
        io::Error::new(io::ErrorKind::InvalidInput, format!("{name:?} is not a valid name: use lowercase letters, digits and inner hyphens, starting with a letter"))
    })?;
    let folder = parent.join(name);
    // `create_dir`, not `create_dir_all`: it fails if the folder is there.
    fs::create_dir(&folder)?;
    for (path, text) in files {
        let path = folder.join(path);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        OpenOptions::new().write(true).create_new(true).open(&path)?.write_all(text.as_bytes())?;
    }
    Ok(folder)
}

/// The router `serve` uses: every request goes to the files of `dir`, and a
/// path that ends in `/` to that folder's `index.html`. Each page gets
/// `watch::SCRIPT_TAG`, and `/__app/reload.js` and `/__app/changes` (the
/// events of `watch`, looked for every `POLL`) make it reload as `dir` changes.
pub fn router(dir: &Path) -> io::Result<Router<Handler>> {
    let files = Files::new(dir, "")?;
    let root = fs::canonicalize(dir)?;
    let handler = move |call: &Call| {
        let response = match page::with_index(&call.request.path) {
            Some(index) => {
                let mut request = call.request.clone();
                request.path = index;
                files.respond(&request)
            }
            None => files.respond(call.request),
        };
        with_reload(response)
    };
    let script = |_: &Call| {
        Response::new(200)
            .header("Content-Type", "text/javascript; charset=utf-8")
            .and_then(|r| r.header("Cache-Control", "no-store"))
            .map(|mut r| {
                r.body = watch::RELOAD_JS.as_bytes().to_vec();
                r
            })
            .unwrap_or_else(|_| Response::new(500))
    };
    let changes = move |_: &Call| changes(root.clone(), POLL);
    Ok(Router::new()
        .route("GET", "/__app/reload.js", Box::new(script) as Handler)
        .route("GET", "/__app/changes", Box::new(changes) as Handler)
        .fallback(Box::new(handler) as Handler))
}

/// How often `serve` looks at the folder for changes.
pub const POLL: Duration = Duration::from_millis(250);

/// The most bytes of a page `serve` reads to put the script in; a larger
/// page goes out as it is.
pub const MAX_PAGE: usize = 4 << 20;

/// A whole HTML page (200) with `watch::SCRIPT_TAG` put in, and with nothing
/// that lets a browser keep it, since it must ask again after each change.
/// Any other answer is `response` as it was.
pub fn with_reload(response: Response) -> Response {
    let html = response.headers().iter().any(|(n, v)| n.eq_ignore_ascii_case("content-type") && v.starts_with("text/html"));
    if response.status != 200 || !html || !response.is_streamed() {
        return response;
    }
    if response.promised_length().is_none_or(|n| n > MAX_PAGE as u64) {
        return response;
    }
    let mut bytes = Vec::new();
    while let Some(piece) = response.next_piece() {
        match piece {
            Ok(piece) => bytes.extend_from_slice(&piece),
            Err(_) => return Response::text(500, "the page could not be read"),
        }
    }
    let Ok(text) = String::from_utf8(bytes) else { return Response::text(500, "the page is not UTF-8") };
    let dropped = ["etag", "last-modified", "accept-ranges", "cache-control"];
    let headers = response.headers().iter().filter(|(n, _)| !dropped.iter().any(|k| n.eq_ignore_ascii_case(k))).cloned().collect();
    let mut out = match Response::new(200).with_headers(headers).and_then(|r| r.header("Cache-Control", "no-store")) {
        Ok(out) => out,
        Err(_) => return Response::new(500),
    };
    out.body = watch::inject(&text).into_bytes();
    out
}

/// The files under `dir` with their stamps: not names that start with a dot,
/// nor the top folder `args::DEFAULT_OUT`, where `bundle` writes. Links are
/// not followed.
pub fn snapshot(dir: &Path) -> Snapshot {
    let mut out = Snapshot::new();
    let mut folders = vec![(dir.to_path_buf(), String::new())];
    while let Some((folder, prefix)) = folders.pop() {
        let Ok(entries) = fs::read_dir(&folder) else { continue };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') || (prefix.is_empty() && name == crate::args::DEFAULT_OUT) {
                continue;
            }
            let path = format!("{prefix}{name}");
            let Ok(meta) = fs::symlink_metadata(entry.path()) else { continue };
            if meta.is_dir() {
                folders.push((entry.path(), format!("{path}/")));
            } else if meta.is_file() {
                let time = meta.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_nanos());
                out.insert(path, (meta.len(), time));
            }
        }
    }
    out
}

/// The event stream of `/__app/changes`: a comment at once, then the
/// events of each change to `dir`, looked for every `poll`, and a comment
/// every 15 seconds so a closed page ends the stream.
pub fn changes(dir: PathBuf, poll: Duration) -> Response {
    let mut seen = snapshot(&dir);
    let mut started = false;
    let mut quiet = Duration::ZERO;
    let pieces = std::iter::from_fn(move || {
        if !started {
            started = true;
            return Some(Ok(b": watching\n\n".to_vec()));
        }
        loop {
            std::thread::sleep(poll);
            let now = snapshot(&dir);
            let text = watch::events(&watch::changes(&seen, &now));
            seen = now;
            quiet += poll;
            if !text.is_empty() || quiet >= Duration::from_secs(15) {
                quiet = Duration::ZERO;
                return Some(Ok(if text.is_empty() { b": \n\n".to_vec() } else { text.into_bytes() }));
            }
        }
    });
    Response::streaming(200, pieces)
        .header("Content-Type", "text/event-stream")
        .and_then(|r| r.header("Cache-Control", "no-store"))
        .unwrap_or_else(|_| Response::new(500))
}

/// Serves `dir` at http://127.0.0.1:`port`/ until the process is stopped.
pub fn serve(dir: &Path, port: u16) -> io::Result<()> {
    let router = router(dir)?;
    let listener = TcpListener::bind(("127.0.0.1", port))?;
    eprintln!("app: serving {} at http://{}/", dir.display(), listener.local_addr()?);
    server::serve(listener, router)
}

/// What `bundle` wrote.
#[derive(Debug)]
pub struct Bundled {
    pub out: PathBuf,
    pub pages: Vec<String>,
    pub manifest: Manifest,
}

/// Writes the app in `dir` into `out` (`dir/dist` when `None`): `assets/`
/// under hashed names, then each page at the top of `dir` pointed at them.
/// A page that names a missing asset stops it before any page is written.
pub fn bundle(dir: &Path, out: Option<&Path>) -> Result<Bundled, String> {
    let shown = |path: &Path, e: io::Error| format!("{}: {e}", path.display());
    let dir = fs::canonicalize(dir).map_err(|e| shown(dir, e))?;
    let out = out.map_or_else(|| dir.join(crate::args::DEFAULT_OUT), Path::to_path_buf);
    fs::create_dir_all(&out).map_err(|e| shown(&out, e))?;
    let out = fs::canonicalize(&out).map_err(|e| shown(&out, e))?;
    if dir.starts_with(&out) {
        return Err(format!("{} would write over the app in {}", out.display(), dir.display()));
    }
    let source = dir.join(page::ASSETS);
    let manifest = if source.is_dir() {
        assets::build(&source, &out.join(page::ASSETS)).map_err(|e| format!("{e:?}"))?
    } else {
        Manifest::default()
    };
    let map = manifest.import_map(&format!("/{}", page::ASSETS));
    let mut names: Vec<String> = Vec::new();
    for entry in fs::read_dir(&dir).map_err(|e| shown(&dir, e))? {
        let entry = entry.map_err(|e| shown(&dir, e))?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.ends_with(".html") && entry.file_type().map_err(|e| shown(&entry.path(), e))?.is_file() {
            names.push(name);
        }
    }
    names.sort();
    // Every page first, so one with a missing asset leaves none half done.
    let mut pages = Vec::new();
    for name in &names {
        let path = dir.join(name);
        let html = fs::read_to_string(&path).map_err(|e| shown(&path, e))?;
        let text = page::rewrite(&html, |asset| manifest.get(asset).map(String::from), map.as_deref()).map_err(|e| format!("{name}: {e}"))?;
        pages.push((name, text));
    }
    for (name, text) in &pages {
        let path = out.join(name);
        let beside = out.join(format!("{name}.partial"));
        fs::write(&beside, text).map_err(|e| shown(&beside, e))?;
        fs::rename(&beside, &path).map_err(|e| shown(&path, e))?;
    }
    Ok(Bundled { out, pages: names, manifest })
}
