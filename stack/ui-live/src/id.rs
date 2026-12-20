//! Session ids. An id is all it takes to drive a session, so it has to be
//! unguessable: 128 bits from the system's random source.

use std::collections::hash_map::RandomState;
use std::hash::BuildHasher;
use std::io::Read;
use std::sync::atomic::{AtomicU64, Ordering};

/// The length of an id: 32 hex digits.
pub const LEN: usize = 32;

static COUNT: AtomicU64 = AtomicU64::new(0);

/// A new id. From `/dev/urandom` where there is one; elsewhere from the
/// keys of `RandomState`, which the standard library takes from the
/// system's random source, hashing a count so no two calls repeat.
pub fn new() -> String {
    let mut bytes = [0u8; 16];
    let read = std::fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut bytes));
    if read.is_err() {
        let count = COUNT.fetch_add(1, Ordering::Relaxed);
        bytes[..8].copy_from_slice(&RandomState::new().hash_one(count).to_le_bytes());
        bytes[8..].copy_from_slice(&RandomState::new().hash_one(!count).to_le_bytes());
    }
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Whether `id` could be one of ours: anything else is never looked up.
pub fn is_id(id: &str) -> bool {
    id.len() == LEN && id.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}
