//! `ws`: the WebSocket protocol (RFC 6455) for the Rattle back end, as pure
//! code, and a socket run over any blocking stream. See issue #274 (part of #69).
//!
//! Owns: the opening handshake of both sides (`handshake`), reading frames from
//! bytes and putting messages together (`decode`), writing frames
//! (`encode`, a client's masked), the closing handshake as a state machine (`connection`) and
//! what a close frame may hold (`close`). All of it is pure: no socket, no
//! clock, no thread. `http` is used only for the request it reads and the
//! response it writes. `blocking` runs a connection over any stream that
//! reads and writes; the `server` crate hands one over after a `101`, and
//! the `client` crate opens one (`websocket::connect`).
//!
//! Not here: extensions (`permessage-deflate` and the rest: no extension is
//! offered, and a reserved bit is an error), randomness (a client's nonce
//! and mask keys come from its caller), and a clock for pings and for a peer
//! that never answers a close.
//!
//! Like `http`, these files are Rattle's Rust dialect (`.rs`), so rustc
//! builds them today; contracts come when a file is renamed to `.rt`.

mod base64;
pub mod blocking;
pub mod close;
pub mod connection;
pub mod decode;
pub mod encode;
mod frame;
pub mod handshake;
mod sha1;
mod utf8;

#[cfg(test)]
mod tests;
