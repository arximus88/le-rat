//! The properties the crate doc claims, through the real routes and the
//! real `server::handle`.

use crate::{app, Notes, MAX_NOTE, MAX_NOTES};
use std::io::{Cursor, Read, Write};
use std::sync::{Arc, Mutex};

struct Pipe(Cursor<Vec<u8>>, Vec<u8>);

impl Read for Pipe {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        self.0.read(buf)
    }
}

impl Write for Pipe {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.1.write(buf)
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// Sends one request to the app and returns (status, body).
fn ask(notes: &Notes, method: &str, path: &str, body: &str) -> (u16, String) {
    let request = format!("{method} {path} HTTP/1.1\r\nHost: a\r\nContent-Length: {}\r\n\r\n{body}", body.len());
    let mut pipe = Pipe(Cursor::new(request.into_bytes()), Vec::new());
    server::handle(&mut pipe, &app(notes.clone())).unwrap();
    let out = String::from_utf8(pipe.1).unwrap();
    let (head, body) = out.split_once("\r\n\r\n").unwrap();
    (head[9..12].parse().unwrap(), body.to_string())
}

fn new_notes() -> Notes {
    Arc::new(Mutex::new(Vec::new()))
}

#[test]
fn a_note_added_through_the_api_is_listed_and_shown() {
    let notes = new_notes();
    assert_eq!(ask(&notes, "POST", "/api/notes", r#"{"text": "buy milk"}"#), (201, r#"{"count":1}"#.into()));
    assert_eq!(ask(&notes, "GET", "/api/notes", ""), (200, r#"{"notes":["buy milk"]}"#.into()));
    let (status, page) = ask(&notes, "GET", "/", "");
    assert_eq!(status, 200);
    assert!(page.starts_with("<!DOCTYPE html><html lang=\"en\">"), "{page}");
    assert!(page.contains("<li>buy milk</li>"), "{page}");
    assert_eq!(ask(&notes, "GET", "/health", ""), (200, "ok".into()));
}

#[test]
fn a_note_cannot_add_markup_to_the_page() {
    let notes = new_notes();
    let attack = r#"{"text": "<script>alert(1)</script><img src=x onerror=y>&"}"#;
    assert_eq!(ask(&notes, "POST", "/api/notes", attack).0, 201);
    let page = ask(&notes, "GET", "/", "").1;
    assert!(!page.contains("<script") && !page.contains("<img"), "{page}");
    assert!(page.contains("&lt;script&gt;alert(1)&lt;/script&gt;&lt;img src=x onerror=y&gt;&amp;"), "{page}");
}

#[test]
fn a_note_shows_exactly_as_typed_or_is_refused() {
    let notes = new_notes();
    assert_eq!(ask(&notes, "POST", "/api/notes", r#"{"text": "one\r\ntwo\rthree\tfour\u0001"}"#).0, 201);
    let page = ask(&notes, "GET", "/", "").1;
    assert!(page.contains("<li>one&#13;\ntwo&#13;three\tfour\u{1}</li>"), "{page:?}");
    // No page can show U+0000 (a parser drops it), so such a note is refused.
    assert_eq!(ask(&notes, "POST", "/api/notes", r#"{"text": "a\u0000b"}"#), (400, "the note has a NUL character".into()));
    assert_eq!(notes.lock().unwrap().len(), 1);
}

#[test]
fn bad_notes_are_refused_and_change_nothing() {
    let notes = new_notes();
    let long = format!(r#"{{"text": "{}"}}"#, "é".repeat(MAX_NOTE + 1));
    let exact = format!(r#"{{"text": "{}"}}"#, "é".repeat(MAX_NOTE));
    for body in ["", "nope", "[]", r#"{"text": 1}"#, r#"{"txt": "a"}"#, r#"{"text": "a", "x": 1}"#, r#"{"text": ""}"#, long.as_str()] {
        assert_eq!(ask(&notes, "POST", "/api/notes", body).0, 400, "{body}");
    }
    assert!(notes.lock().unwrap().is_empty());
    assert_eq!(ask(&notes, "POST", "/api/notes", &exact).0, 201);
}

#[test]
fn the_list_keeps_only_the_newest_notes() {
    let notes = new_notes();
    for i in 0..MAX_NOTES + 3 {
        assert_eq!(ask(&notes, "POST", "/api/notes", &format!(r#"{{"text": "n{i}"}}"#)).0, 201);
    }
    let kept = notes.lock().unwrap().clone();
    assert_eq!(kept.len(), MAX_NOTES);
    assert_eq!(kept.first().map(String::as_str), Some("n3"));
    assert_eq!(kept.last().map(String::as_str), Some(format!("n{}", MAX_NOTES + 2).as_str()));
}
