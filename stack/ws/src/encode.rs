//! Writing frames: a server's with no mask, a client's each with a mask key
//! of its own (RFC 6455 section 5.1 and 5.3).
//!
//! Owns: `Encoder`, `Keys` and `SendError`.
//! Never absorbs: what may be sent after the peer's close, which is
//! `connection`, the socket, or where mask keys come from: this crate has no
//! randomness, so a client's encoder takes them from its caller.
//! The properties it keeps, tested in `tests.rs`: every byte string that it
//! returns is a frame that `Decoder` of the other role reads back, with the
//! length in its shortest form, no reserved bit, no mask from a server and
//! a fresh key from the caller on every frame of a client, control frames
//! included; a text frame takes
//! `&str`, so its message is UTF-8 in whatever fragments; a message is one
//! frame, or a first frame, continuations and a last one with FIN, and
//! the encoder refuses a second message begun inside an unfinished one;
//! control frames carry at most 125 bytes, and may come between fragments;
//! a close frame takes a `CloseCode`, so no code that may not be on the wire,
//! and a reason that leaves the body within 125 bytes; after a close frame
//! nothing else is written (section 5.5.1).

use crate::close::CloseCode;
use crate::frame::{Opcode, MAX_CONTROL};

/// Why a frame was not written. The encoder is left as it was.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SendError {
    /// A close frame went out already: nothing may follow it.
    Closed,
    /// The peer's close frame came first: it reads no ping or pong now.
    PeerClosed,
    /// A message of another type is unfinished: send its last fragment first.
    Interleaved,
    /// A control frame body over 125 bytes: a ping or pong payload, or a
    /// close reason over 123.
    TooLong,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Open {
    Text,
    Binary,
}

/// Where a client's mask keys come from: one call for each frame. The keys
/// must not be predictable to whoever chooses the payload (section 10.3),
/// so take them from a source of entropy, never from a counter.
pub type Keys = Box<dyn FnMut() -> [u8; 4] + Send>;

/// Writes frames, for a server (`new`) or a client (`client`). See the
/// module doc.
#[derive(Default)]
pub struct Encoder {
    /// The type of the message whose last fragment is not yet sent.
    open: Option<Open>,
    closed: bool,
    /// A client's mask keys; None for a server, which does not mask.
    keys: Option<Keys>,
}

impl std::fmt::Debug for Encoder {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Encoder")
            .field("open", &self.open)
            .field("closed", &self.closed)
            .field("client", &self.keys.is_some())
            .finish()
    }
}

impl Encoder {
    /// A server's encoder: no frame is masked.
    pub fn new() -> Encoder {
        Encoder::default()
    }

    /// A client's encoder: every frame is masked with the next of `keys`.
    pub fn client(keys: Keys) -> Encoder {
        Encoder { keys: Some(keys), ..Encoder::default() }
    }

    /// The key for the next frame: a client's next one, or none.
    fn key(&mut self) -> Option<[u8; 4]> {
        self.keys.as_mut().map(|next| next())
    }

    /// Whether a close frame has been written.
    pub fn is_closed(&self) -> bool {
        self.closed
    }

    /// A text fragment: the first of a message if none is open, then the
    /// next one. `last` ends the message. A whole message is `text(s, true)`.
    pub fn text(&mut self, text: &str, last: bool) -> Result<Vec<u8>, SendError> {
        self.data(Open::Text, text.as_bytes(), last)
    }

    /// A binary fragment; see `text`.
    pub fn binary(&mut self, data: &[u8], last: bool) -> Result<Vec<u8>, SendError> {
        self.data(Open::Binary, data, last)
    }

    fn data(&mut self, kind: Open, data: &[u8], last: bool) -> Result<Vec<u8>, SendError> {
        if self.closed {
            return Err(SendError::Closed);
        }
        let opcode = match (self.open, kind) {
            (None, Open::Text) => Opcode::Text,
            (None, Open::Binary) => Opcode::Binary,
            (Some(open), kind) if open == kind => Opcode::Continuation,
            _ => return Err(SendError::Interleaved),
        };
        self.open = if last { None } else { Some(kind) };
        Ok(frame(opcode, last, data, self.key()))
    }

    /// A ping. It may come between the fragments of a message.
    pub fn ping(&mut self, data: &[u8]) -> Result<Vec<u8>, SendError> {
        self.control(Opcode::Ping, data)
    }

    /// A pong; the answer to a ping carries that ping's payload (section 5.5.3).
    pub fn pong(&mut self, data: &[u8]) -> Result<Vec<u8>, SendError> {
        self.control(Opcode::Pong, data)
    }

    fn control(&mut self, opcode: Opcode, data: &[u8]) -> Result<Vec<u8>, SendError> {
        if self.closed {
            return Err(SendError::Closed);
        }
        if data.len() > MAX_CONTROL {
            return Err(SendError::TooLong);
        }
        Ok(frame(opcode, true, data, self.key()))
    }

    /// A close frame with a code and a reason; nothing can follow it.
    pub fn close(&mut self, code: CloseCode, reason: &str) -> Result<Vec<u8>, SendError> {
        if self.closed {
            return Err(SendError::Closed);
        }
        if reason.len() + 2 > MAX_CONTROL {
            return Err(SendError::TooLong);
        }
        let mut body = code.get().to_be_bytes().to_vec();
        body.extend_from_slice(reason.as_bytes());
        self.closed = true;
        Ok(frame(Opcode::Close, true, &body, self.key()))
    }

    /// A close frame with no body: the reply to a close that had no code.
    pub fn close_without_code(&mut self) -> Result<Vec<u8>, SendError> {
        if self.closed {
            return Err(SendError::Closed);
        }
        self.closed = true;
        Ok(frame(Opcode::Close, true, &[], self.key()))
    }
}

/// One frame with the shortest length (section 5.2), masked with `key` if
/// there is one (section 5.3).
fn frame(opcode: Opcode, fin: bool, payload: &[u8], key: Option<[u8; 4]>) -> Vec<u8> {
    let mut out = Vec::with_capacity(payload.len() + 14);
    out.push(if fin { 0x80 } else { 0 } | opcode as u8);
    let masked = if key.is_some() { 0x80 } else { 0 };
    match payload.len() {
        n if n < 126 => out.push(masked | n as u8),
        n if n < 65536 => {
            out.push(masked | 126);
            out.extend_from_slice(&(n as u16).to_be_bytes());
        }
        n => {
            out.push(masked | 127);
            out.extend_from_slice(&(n as u64).to_be_bytes());
        }
    }
    match key {
        None => out.extend_from_slice(payload),
        Some(key) => {
            out.extend_from_slice(&key);
            out.extend(payload.iter().enumerate().map(|(i, b)| b ^ key[i % 4]));
        }
    }
    out
}
