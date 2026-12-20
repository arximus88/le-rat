//! SHA-2 (256/512), HMAC-SHA-256, HKDF, PBKDF2, ChaCha20-Poly1305, X25519, ECDSA P-256 and
//! constant-time compare.
//!
//! Plain Rust, tested and not proved: each module is checked against the
//! published test vectors and, for the larger sets, against Python's `hashlib`
//! and `hmac`. No theorem covers any of it. It has had no outside review, and
//! nothing checks by machine that the running time is independent of secrets.
//! Do not put it in front of the internet on the strength of these tests. The
//! tests are in a `mod tests` at the bottom of each source file.

pub mod sha2;
pub mod hmac;
pub mod hkdf;
pub mod pbkdf2;
pub mod ct;
pub mod chacha20;
pub mod poly1305;
pub mod aead;
pub mod x25519;
mod mont;
pub mod p256;
#[cfg(test)]
mod testbig;
#[cfg(test)]
mod rfc8439_vectors;

pub use sha2::{sha256, sha512};
pub use hmac::{hmac_sha256, HmacSha256};
pub use ct::eq;
pub use pbkdf2::pbkdf2_sha256;
