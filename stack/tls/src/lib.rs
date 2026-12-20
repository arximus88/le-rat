//! The formats of TLS 1.3 (RFC 9846): records, handshake messages, the
//! `ClientHello` that a server reads and the messages that it writes, and
//! alerts. No keys and no input or output: bytes in, values out, and values
//! in, bytes out.
//!
//! Plain Rust, tested and not proved. A grammar in AnTT with a theorem that
//! what is read is the one reading is the goal (as for `http`, see
//! `rattle/examples/http`); none exists yet. It reads what strangers send
//! before anything has been checked, so the rules are: no panic and no read
//! past the end for any input, no allocation that grows with a length field
//! (only with the bytes that are there), every refusal an [`Error`] that names
//! the alert to send (RFC 9846 section 6.2), every length checked against what
//! is there, and bytes left over refused where the RFC says so. It has had no
//! outside review. Do not put it in front of the internet on the strength of
//! these tests.
//!
//! | Module | What |
//! |---|---|
//! | `error` | alerts and the `Error` type |
//! | `reader` | the cursor and the writer that all formats use |
//! | `plaintext` | the record header and unprotected records |
//! | `handshake` | the handshake header and the joining of messages over records |
//! | `extension` | extension lists and the bodies of the extensions that a server uses |
//! | `client_hello` | reading a `ClientHello`, and writing it back |
//! | `server` | writing and reading `ServerHello`, `HelloRetryRequest`, `EncryptedExtensions`, `Certificate`, `CertificateVerify`, `Finished` |
//!
//! The tests are in a `mod tests` at the bottom of each source file, and in
//! `traces.rs` (the traces of RFC 8448, hellos of real clients, and the
//! mutation tests that go through every module).

pub mod client_hello;
pub mod error;
pub mod extension;
pub mod handshake;
pub mod plaintext;
pub mod reader;
pub mod server;

pub use error::{Alert, AlertDescription, AlertLevel, Error, Result};

#[cfg(test)]
mod builder;
#[cfg(test)]
mod rfc8448;
#[cfg(test)]
mod real_hellos;
#[cfg(test)]
mod traces;
