//! `http2`: HTTP/2 for the Rattle back end. See issue #272.
//!
//! Owns (currently): pure RFC 7541 HPACK header compression (`hpack`), with
//! no I/O and no `unsafe`. HTTP/2 framing, stream multiplexing, and `server`
//! integration follow in later PRs.
//!
//! Like the rest of `stack/`, these files use Rattle's Rust dialect (`.rs`),
//! so `rustc` builds them today; contracts come when moved to `.rt`.

pub mod hpack;

#[cfg(test)]
mod tests;
