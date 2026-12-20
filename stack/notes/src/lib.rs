//! `notes`: a small example app that uses the whole stack. `ui` renders the
//! page on the server, `json` reads and writes the API, `http` routes, and
//! `server` owns the socket (only in `main.rs`).
//!
//! Owns: the notes list and its four routes.
//! The properties it keeps, tested in `tests.rs`: a note shows on the page
//! exactly as typed, escaped, so a note can never add markup or script; the
//! API accepts only `{"text": "..."}` with 1 to `MAX_NOTE` characters and
//! no U+0000 (which no page can show), and answers 400 otherwise; the list
//! never grows past `MAX_NOTES`, the oldest note is dropped first.

use http::response::Response;
use http::router::Router;
use json::Value;
use server::{Call, Handler};
use std::sync::{Arc, Mutex};
use ui::element::{Element, Node};
use ui::render::render_to_string;

pub const MAX_NOTE: usize = 500;
pub const MAX_NOTES: usize = 100;

pub type Notes = Arc<Mutex<Vec<String>>>;

/// The app's routes, sharing one notes list.
pub fn app(notes: Notes) -> Router<Handler> {
    let (page_notes, list_notes, add_notes) = (notes.clone(), notes.clone(), notes);
    Router::new()
        .route("GET", "/", Box::new(move |_: &Call| page(&page_notes.lock().unwrap())) as Handler)
        .route("GET", "/api/notes", Box::new(move |_: &Call| list(&list_notes.lock().unwrap())) as Handler)
        .route("POST", "/api/notes", Box::new(move |call: &Call| add(&add_notes, call.body)) as Handler)
        .route("GET", "/health", Box::new(|_: &Call| Response::text(200, "ok")) as Handler)
}

fn with_type(mut response: Response, kind: &str, body: String) -> Response {
    response.body = body.into_bytes();
    response.header("Content-Type", kind).expect("constant header")
}

/// The whole page, rendered on the server.
pub fn page(notes: &[String]) -> Response {
    let html = render_to_string(&view(notes).expect("constant tags"));
    with_type(Response::new(200), "text/html; charset=utf-8", format!("<!DOCTYPE html>{html}"))
}

fn view(notes: &[String]) -> Result<Element, ui::element::BuildError> {
    let text = |tag: &str, s: &str| Ok::<_, ui::element::BuildError>(Element::node(Node::new(tag)?.child(Element::text(s))?));
    let mut list = Node::new("ul")?.attr("id", "notes")?;
    for (i, note) in notes.iter().enumerate() {
        list = list.child(Element::node(Node::new("li")?.key(&i.to_string()).child(Element::text(note))?))?;
    }
    let head = Node::new("head")?
        .child(Element::node(Node::new("meta")?.attr("charset", "utf-8")?))?
        .child(text("title", "Notes, an Open Rattle stack example")?)?;
    let body = Node::new("body")?
        .child(text("h1", "Notes")?)?
        .child(text("p", &format!("{} notes. POST {{\"text\": \"...\"}} to /api/notes to add one.", notes.len()))?)?
        .child(Element::node(list))?;
    Ok(Element::node(Node::new("html")?.attr("lang", "en")?.child(Element::node(head))?.child(Element::node(body))?))
}

pub fn list(notes: &[String]) -> Response {
    let items = notes.iter().map(|n| Value::String(n.clone())).collect();
    with_type(Response::new(200), "application/json", json::encode(&Value::Object(vec![("notes".into(), Value::Array(items))])))
}

pub fn add(notes: &Notes, body: &[u8]) -> Response {
    let text = match read_note(body) {
        Ok(text) => text,
        Err(why) => return Response::text(400, why),
    };
    let mut notes = notes.lock().unwrap();
    if notes.len() == MAX_NOTES {
        notes.remove(0);
    }
    notes.push(text);
    with_type(Response::new(201), "application/json", json::encode(&Value::Object(vec![("count".into(), Value::Number(notes.len() as f64))])))
}

fn read_note(body: &[u8]) -> Result<String, &'static str> {
    let text = std::str::from_utf8(body).map_err(|_| "the body is not UTF-8")?;
    let value = json::decode(text).map_err(|_| "the body is not JSON")?;
    let Value::Object(entries) = value else { return Err("send {\"text\": \"...\"}") };
    let [(key, Value::String(note))] = entries.as_slice() else { return Err("send {\"text\": \"...\"}") };
    if key != "text" {
        return Err("send {\"text\": \"...\"}");
    }
    // No page can show U+0000: a parser drops it (see `ui::render`).
    if note.contains('\0') {
        return Err("the note has a NUL character");
    }
    match note.chars().count() {
        0 => Err("the note is empty"),
        n if n > MAX_NOTE => Err("the note is longer than 500 characters"),
        _ => Ok(note.clone()),
    }
}

#[cfg(test)]
mod tests;
