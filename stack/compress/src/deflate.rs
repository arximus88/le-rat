//! The DEFLATE encoder: repeats found with a hash chain, written with the
//! fixed Huffman codes (RFC 1951 section 3.2.6), or as stored blocks when
//! those are shorter.

use crate::{DIST_BASE, DIST_EXTRA, LENGTH_BASE, LENGTH_EXTRA};

/// How far back a repeat may start.
const WINDOW: usize = 32 * 1024;
/// The longest repeat one code can say.
const MAX_MATCH: usize = 258;
const MIN_MATCH: usize = 3;
/// How many earlier places with the same hash are tried for each position:
/// the cost of a search is bounded whatever the input.
const MAX_CHAIN: usize = 64;
const HASH_BITS: u32 = 15;
/// The most bytes in one stored block (its length field is 16 bits).
const MAX_STORED: usize = 65_535;
const NONE: u32 = u32::MAX;

/// Bits written from the least significant end of each byte up.
struct Bits {
    out: Vec<u8>,
    acc: u64,
    n: u32,
}

impl Bits {
    fn put(&mut self, value: u32, count: u32) {
        self.acc |= (value as u64) << self.n;
        self.n += count;
        while self.n >= 8 {
            self.out.push(self.acc as u8);
            self.acc >>= 8;
            self.n -= 8;
        }
    }

    /// A Huffman code, which is sent from its most significant bit.
    fn code(&mut self, code: u32, len: u32) {
        let reversed = code.reverse_bits() >> (32 - len);
        self.put(reversed, len);
    }

    fn finish(mut self) -> Vec<u8> {
        if self.n > 0 {
            self.out.push(self.acc as u8);
        }
        self.out
    }
}

/// The fixed code of a literal or length symbol 0..=287.
fn fixed(symbol: u32) -> (u32, u32) {
    match symbol {
        0..=143 => (0x30 + symbol, 8),
        144..=255 => (0x190 + symbol - 144, 9),
        256..=279 => (symbol - 256, 7),
        _ => (0xC0 + symbol - 280, 8),
    }
}

/// The code of a length or distance: the last base not above it.
fn bucket(base: &[u16], value: usize) -> usize {
    base.iter().rposition(|&b| b as usize <= value).expect("lengths start at 3 and distances at 1")
}

fn hash(bytes: &[u8]) -> usize {
    let v = (bytes[0] as u32) << 16 | (bytes[1] as u32) << 8 | bytes[2] as u32;
    (v.wrapping_mul(0x9E37_79B1) >> (32 - HASH_BITS)) as usize
}

/// For each hash, the latest place it was seen, and for each place in the
/// window, the place before it with the same hash.
struct Chains {
    head: Vec<u32>,
    prev: Vec<u32>,
}

impl Chains {
    fn insert(&mut self, data: &[u8], at: usize) {
        if at + MIN_MATCH <= data.len() {
            let h = hash(&data[at..]);
            self.prev[at % WINDOW] = self.head[h];
            self.head[h] = at as u32;
        }
    }

    /// The longest earlier repeat of the bytes at `at`: (length, distance).
    fn longest(&self, data: &[u8], at: usize) -> Option<(usize, usize)> {
        if at + MIN_MATCH > data.len() {
            return None;
        }
        let limit = (data.len() - at).min(MAX_MATCH);
        let mut best: Option<(usize, usize)> = None;
        let mut candidate = self.head[hash(&data[at..])];
        let mut tries = 0;
        while candidate != NONE && tries < MAX_CHAIN {
            let from = candidate as usize;
            let distance = at - from;
            if distance > WINDOW {
                break;
            }
            let len = data[from..from + limit].iter().zip(&data[at..at + limit]).take_while(|(a, b)| a == b).count();
            if len >= MIN_MATCH && best.is_none_or(|(l, _)| len > l) {
                best = Some((len, distance));
                if len == limit {
                    break;
                }
            }
            let next = self.prev[from % WINDOW];
            // Older places only: a slot reused for a newer place ends the chain.
            if next == NONE || next >= candidate {
                break;
            }
            candidate = next;
            tries += 1;
        }
        best
    }
}

/// All of `data` as one last block with the fixed codes.
fn fixed_block(data: &[u8]) -> Vec<u8> {
    let mut bits = Bits { out: Vec::with_capacity(data.len() / 2 + 8), acc: 0, n: 0 };
    bits.put(1, 1); // the last block
    bits.put(1, 2); // fixed codes
    let mut chains = Chains { head: vec![NONE; 1 << HASH_BITS], prev: vec![NONE; WINDOW] };
    let mut at = 0;
    while at < data.len() {
        match chains.longest(data, at) {
            Some((len, distance)) => {
                let l = bucket(&LENGTH_BASE, len);
                let (code, bits_len) = fixed(257 + l as u32);
                bits.code(code, bits_len);
                bits.put((len - LENGTH_BASE[l] as usize) as u32, LENGTH_EXTRA[l] as u32);
                let d = bucket(&DIST_BASE, distance);
                bits.code(d as u32, 5);
                bits.put((distance - DIST_BASE[d] as usize) as u32, DIST_EXTRA[d] as u32);
                for p in at..at + len {
                    chains.insert(data, p);
                }
                at += len;
            }
            None => {
                let (code, bits_len) = fixed(data[at] as u32);
                bits.code(code, bits_len);
                chains.insert(data, at);
                at += 1;
            }
        }
    }
    let (code, bits_len) = fixed(256);
    bits.code(code, bits_len);
    bits.finish()
}

/// `data` as stored blocks: each a 3-bit header, padding to a byte, the
/// length and its complement, then the bytes as they are.
fn stored_blocks(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len() + 5 * (data.len() / MAX_STORED + 1));
    let mut pieces: Vec<&[u8]> = data.chunks(MAX_STORED).collect();
    if pieces.is_empty() {
        pieces.push(&[]);
    }
    let last = pieces.len() - 1;
    for (i, piece) in pieces.into_iter().enumerate() {
        out.push(u8::from(i == last)); // BFINAL, then BTYPE 00, then padding
        let len = piece.len() as u16;
        out.extend_from_slice(&len.to_le_bytes());
        out.extend_from_slice(&(!len).to_le_bytes());
        out.extend_from_slice(piece);
    }
    out
}

/// `data` as a raw DEFLATE stream (no zlib or gzip wrapper): the shorter of
/// one fixed-code block and stored blocks.
pub fn deflate(data: &[u8]) -> Vec<u8> {
    let fixed = fixed_block(data);
    let stored_len = data.len() + 5 * data.len().div_ceil(MAX_STORED).max(1);
    if fixed.len() <= stored_len { fixed } else { stored_blocks(data) }
}
