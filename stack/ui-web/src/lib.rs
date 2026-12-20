//! A single app per WebAssembly instance. The first frame is a tree.
//! Later frames contain just the patches from the existing runtime.
//! Only the JavaScript host touches the DOM.

use json::{Value, encode};
use std::cell::RefCell;
use ui::diff::Patch;
use ui::element::Element;
use ui_state::events::{Event, EventResult};
use ui_state::runtime::{App, Runtime};

pub mod emit;
pub mod hydration;
pub mod lazy;
pub mod script;
#[cfg(not(target_arch = "wasm32"))]
pub mod stream;

fn string(s: &str) -> Value {
    Value::String(s.to_owned())
}

fn attributes(attrs: &[(String, String)]) -> Value {
    Value::Object(attrs.iter().map(|(k, v)| (k.clone(), string(v))).collect())
}

/// A tree as a frame carries it: a text is a string, a node
/// `[tag, {attrs}, [children]]`. Also what `ui-live` sends.
pub fn tree(element: &Element) -> Value {
    match element {
        Element::Text(s) => string(s),
        Element::Node(n) => Value::Array(vec![
            string(n.tag()),
            attributes(n.attrs()),
            Value::Array(n.children().iter().map(tree).collect()),
        ]),
    }
}

// Paths use child-node indices (including text). All wasm32 indices fit
// exactly in a JavaScript number. Keys stay on the Rust side of the diff.
/// One patch as a frame carries it, for `apply` in `ui.js`.
pub fn patch(change: &Patch) -> Value {
    let index = |i: &usize| Value::Number(*i as f64);
    let path = |p: &[usize]| Value::Array(p.iter().map(index).collect());
    Value::Array(match change {
        Patch::Replace { path: p, with } => vec![string("replace"), path(p), tree(with)],
        Patch::SetText { path: p, text } => vec![string("text"), path(p), string(text)],
        Patch::SetAttrs { path: p, attrs } => vec![string("attrs"), path(p), attributes(attrs)],
        Patch::Insert {
            path: p,
            index: at,
            child,
        } => {
            vec![string("insert"), path(p), index(at), tree(child)]
        }
        Patch::Remove { path: p, index: at } => vec![string("remove"), path(p), index(at)],
        Patch::Move { path: p, from, to } => vec![string("move"), path(p), index(from), index(to)],
    })
}

// Read the fixed-width fields directly. Web views send no JSON numbers,
// so this side of the bridge needs no floating-point parser.
fn word(input: &mut &[u8]) -> Option<u32> {
    let (bytes, rest) = input.split_first_chunk::<4>()?;
    *input = rest;
    Some(u32::from_le_bytes(*bytes))
}

/// The events this renderer delivers, by name; every other event in
/// `ui_state::events::names()` is reported by `unsupported()`. Kind `n`
/// in an event frame is `DELIVERED[n]`.
pub const DELIVERED: &[&str] = &["click", "input", "submit", "keydown"];

/// The events this renderer cannot deliver yet.
pub fn unsupported() -> Vec<&'static str> {
    ui_state::events::unsupported(DELIVERED)
}

/// The frame kind of an event a listener names that is not in `DELIVERED`:
/// a custom element's own, say. Its payload is the name's length as a
/// word, the name, then the detail as JSON.
pub const CUSTOM: u32 = 4;

// Kind and path length, then child indices followed by the payload.
// Kinds follow the events array in ui.js. Click coordinates are signed.
/// Reads an event frame: the target's path and the event, or `None`
/// for anything malformed.
pub fn event(mut input: &[u8]) -> Option<(Vec<usize>, Event<'_>)> {
    let kind = word(&mut input)?;
    let count = word(&mut input)? as usize;
    if count > input.len() / 4 {
        return None;
    }
    let mut path = Vec::with_capacity(count);
    for _ in 0..count {
        path.push(word(&mut input)? as usize);
    }
    let event = match kind {
        0 if input.len() == 8 => Event::Click {
            x: word(&mut input)? as i32,
            y: word(&mut input)? as i32,
        },
        1 => Event::Input {
            value: std::str::from_utf8(input).ok()?,
        },
        2 if input.is_empty() => Event::Submit,
        3 => Event::KeyDown {
            key: std::str::from_utf8(input).ok()?,
        },
        CUSTOM => {
            let length = word(&mut input)? as usize;
            if length > input.len() {
                return None;
            }
            let (name, detail) = input.split_at(length);
            let name = std::str::from_utf8(name).ok()?;
            // The four delivered events always come typed.
            if !emit::is_event_name(name) || DELIVERED.contains(&name) {
                return None;
            }
            Event::Custom {
                name,
                detail: std::str::from_utf8(detail).ok()?,
            }
        }
        _ => return None,
    };
    Some((path, event))
}

type Dispatch = dyn FnMut(&[usize], Event<'_>) -> EventResult;

struct Page {
    dispatch: Box<Dispatch>,
    bytes: Vec<u8>,
}

thread_local! {
    static PAGE: RefCell<Option<Page>> = const { RefCell::new(None) };
}

/// Call from the app's exported ui_start. Returns the initial frame length.
pub fn start<A: App + 'static>(state: A::State) -> usize {
    // Nothing a handler emitted before this app started is its to send.
    emit::take();
    let mut app = Runtime::<A>::new(state);
    let bytes = encode(&tree(app.shown())).into_bytes();
    let len = bytes.len();
    PAGE.set(Some(Page {
        dispatch: Box::new(move |path, event| app.event_at(path, event)),
        bytes,
    }));
    len
}

// The host reads or writes exactly len bytes before its next call. Rust
// owns the buffer throughout, including when WebAssembly memory grows.
#[cfg_attr(target_arch = "wasm32", unsafe(no_mangle))]
pub extern "C" fn ui_bytes(len: usize) -> *mut u8 {
    PAGE.with_borrow_mut(|slot| {
        let Some(page) = slot else {
            return std::ptr::null_mut();
        };
        page.bytes.resize(len, 0);
        page.bytes.as_mut_ptr()
    })
}

// A malformed request returns zero. For a runaway dispatch, the host
// still gets cancellation flags, but the patch list is null.
#[cfg_attr(target_arch = "wasm32", unsafe(no_mangle))]
pub extern "C" fn ui_event() -> usize {
    PAGE.with_borrow_mut(|slot| {
        let Some(page) = slot else { return 0 };
        let Some((path, event)) = event(&page.bytes) else {
            return 0;
        };
        let result = script::in_page_event(|| (page.dispatch)(&path, event));
        let changes = match result.patches {
            Ok(changes) => Value::Array(changes.iter().map(patch).collect()),
            Err(_) => Value::Null,
        };
        let mut answer = vec![
            Value::Bool(result.control.propagation_stopped()),
            Value::Bool(result.control.default_prevented()),
            changes,
        ];
        // Events the handlers emitted leave after the patches, in order.
        // Then the scripts and messages, in the order they were queued.
        let emitted = emit::take();
        let scripts = script::take();
        if !emitted.is_empty() || !scripts.is_empty() {
            let pairs = emitted.into_iter().map(|(name, detail)| Value::Array(vec![string(&name), detail]));
            answer.push(Value::Array(pairs.collect()));
        }
        if !scripts.is_empty() {
            answer.push(Value::Array(scripts));
        }
        page.bytes = encode(&Value::Array(answer)).into_bytes();
        page.bytes.len()
    })
}

#[cfg_attr(target_arch = "wasm32", unsafe(no_mangle))]
pub extern "C" fn ui_stop() {
    hydration::SEED.set(Vec::new());
    emit::take();
    PAGE.set(None);
}

#[cfg(test)]
mod tests;
