//! `compress`: DEFLATE (RFC 1951) and gzip (RFC 1952), in plain Rust. See
//! issue #276.
//!
//! Owns: CRC-32, a DEFLATE encoder, a DEFLATE decoder and the gzip member
//! format around them. Never absorbs: HTTP (`Accept-Encoding`, headers),
//! which is `middleware::compress`.
//!
//! The encoder finds repeats with a hash chain over a 32 KiB window and
//! writes one block with the fixed Huffman codes, or stored blocks when those
//! come out shorter: never the dynamic codes, so its output is larger than
//! zlib's, but always valid. The decoder reads all three block types, and
//! stops at a limit on the output, so a small input cannot fill the memory.
//!
//! The properties kept, tested in `tests.rs`:
//! - `inflate(deflate(x)) == x` for every input tried, of every length up to
//!   a few blocks, repetitive or not;
//! - the decoder reads streams that other encoders wrote (zlib's, with
//!   dynamic codes, and stored blocks), checked against fixed bytes;
//! - `gunzip` refuses a wrong CRC-32 or length, a reserved flag, a
//!   truncated stream and bytes after the member, and an output over the limit.

pub mod crc32;
pub mod deflate;
pub mod gzip;
pub mod inflate;

pub use crc32::crc32;
pub use deflate::deflate;
pub use gzip::{gunzip, gzip};
pub use inflate::inflate;

/// Why a stream could not be read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// The stream ends before it should.
    Truncated,
    /// Not a valid DEFLATE stream: a reserved block type, a bad code table,
    /// a code that is not in its table, or a stored length whose complement
    /// is wrong.
    Invalid,
    /// A distance that reaches before the start of the output.
    Distance,
    /// The output would be longer than the limit given.
    TooLarge,
    /// Not a gzip member: wrong magic, method or reserved flags.
    Header,
    /// The CRC-32 or the length at the end of a gzip member is wrong.
    Check,
    /// Bytes after the end of the stream.
    Trailing,
}

/// The base length of each length code 257..=285, and its extra bits.
pub(crate) const LENGTH_BASE: [u16; 29] = [
    3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131, 163, 195, 227, 258,
];
pub(crate) const LENGTH_EXTRA: [u8; 29] = [0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0];
/// The base distance of each distance code 0..=29, and its extra bits.
pub(crate) const DIST_BASE: [u16; 30] = [
    1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537, 2049, 3073, 4097, 6145,
    8193, 12289, 16385, 24577,
];
pub(crate) const DIST_EXTRA: [u8; 30] =
    [0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13, 13];

#[cfg(test)]
mod tests;
