//! HMAC-SHA-256 (RFC 2104, with the test vectors of RFC 4231).
//!
//! The construction is `H((K xor opad) || H((K xor ipad) || m))`, where `H` is
//! SHA-256, `K` is the key made as long as one block (64 bytes) and `ipad` and
//! `opad` are the bytes `0x36` and `0x5c`, repeated. A key longer than a block
//! is hashed first. A shorter key is padded with zero bytes, so the empty key
//! and a key of any number of zero bytes give the same tag.
//!
//! There is one implementation: `HmacSha256`, which takes the message in
//! pieces. `hmac_sha256` is a short way to call it. `HmacSha256` can be cloned,
//! so one key schedule serves many messages (HKDF does this).
//!
//! Status: plain Rust, tested on the vectors of RFC 4231, on key and message
//! lengths at the borders of a block, and against Python's `hmac` (see the
//! README). It is not proved, it has had no outside review, and nothing checks
//! by machine that its running time is independent of the key or the message.
//! The key schedule is not wiped from memory when a value is dropped.
//!
//! The constant-time compare lives in `ct`.

use crate::ct;
use crate::sha2::{sha256, Sha256};

const BLOCK: usize = 64;

/// The length of an HMAC-SHA-256 tag in bytes.
pub const TAG_LEN: usize = 32;

/// HMAC-SHA-256 that takes the message in pieces: `new(key)`, `update` any
/// number of times, then `finish` or `verify`.
///
/// It holds the hasher after the inner pad and the outer pad block, so it holds
/// secret material. It has no `Debug`, so that a log line cannot print it.
#[derive(Clone)]
pub struct HmacSha256 {
    /// `H` after it has read `K xor ipad`.
    inner: Sha256,
    /// `K xor opad`, read by the outer hash in `finish`.
    outer_pad: [u8; BLOCK],
}

impl HmacSha256 {
    /// Starts an HMAC under `key`, which may have any length (RFC 2104, section 2).
    pub fn new(key: &[u8]) -> Self {
        let mut k = [0u8; BLOCK];
        if key.len() > BLOCK {
            let h = sha256(key);
            k[..32].copy_from_slice(&h);
        } else {
            k[..key.len()].copy_from_slice(key);
        }
        let mut ipad = [0u8; BLOCK];
        let mut outer_pad = [0u8; BLOCK];
        for i in 0..BLOCK {
            ipad[i] = k[i] ^ 0x36;
            outer_pad[i] = k[i] ^ 0x5c;
        }
        let mut inner = Sha256::new();
        inner.update(&ipad);
        HmacSha256 { inner, outer_pad }
    }

    /// Adds `data` to the message.
    pub fn update(&mut self, data: &[u8]) {
        self.inner.update(data);
    }

    /// The tag of everything given to `update`.
    pub fn finish(self) -> [u8; TAG_LEN] {
        let inner_hash = self.inner.finish();
        let mut outer = Sha256::new();
        outer.update(&self.outer_pad);
        outer.update(&inner_hash);
        outer.finish()
    }

    /// True iff `tag` is the tag of everything given to `update`. The compare
    /// is `ct::eq`. `tag` has to be all 32 bytes: a shorter or longer one is
    /// refused, never cut to fit, because a tag cut to a few bytes is easy to
    /// guess.
    pub fn verify(self, tag: &[u8]) -> bool {
        ct::eq(&self.finish(), tag)
    }
}

/// HMAC-SHA-256 of `msg` under `key` (RFC 2104).
pub fn hmac_sha256(key: &[u8], msg: &[u8]) -> [u8; TAG_LEN] {
    let mut mac = HmacSha256::new(key);
    mac.update(msg);
    mac.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(b: &[u8]) -> String {
        b.iter().map(|x| format!("{:02x}", x)).collect()
    }

    /// `n` bytes that depend on the position, like Python's `bytes((i*a+b) % 251 ...)`.
    fn pattern(n: usize, a: usize, b: usize) -> Vec<u8> {
        (0..n).map(|i| ((i * a + b) % 251) as u8).collect()
    }

    #[test]
    fn hmac_known_answers() {
        // RFC 4231 test cases 1 to 7 (with the full tag of case 5).
        {
            // RFC 4231, section 4, test cases 1 to 7, HMAC-SHA-256 lines. Cases 6
            // and 7 have a key of 131 bytes, longer than one block.
            let case7_data = b"This is a test using a larger than block-size key and a larger than \
                               block-size data. The key needs to be hashed before being used by the \
                               HMAC algorithm.";
            let cases: [(Vec<u8>, &[u8], &str); 7] = [
                (vec![0x0b; 20], b"Hi There",
                 "b0344c61d8db38535ca8afceaf0bf12b881dc200c9833da726e9376c2e32cff7"),
                (b"Jefe".to_vec(), b"what do ya want for nothing?",
                 "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"),
                (vec![0xaa; 20], &[0xdd; 50],
                 "773ea91e36800e46854db8ebd09181a72959098b3ef8c122d9635514ced565fe"),
                ((1..=25).collect(), &[0xcd; 50],
                 "82558a389a443c0ea4cc819899f2083a85f0faa3e578f8077a2e3ff46729665b"),
                (vec![0x0c; 20], b"Test With Truncation",
                 // Case 5 gives only the first 128 bits; the rest is the full tag, from Python.
                 "a3b6167473100ee06e0c796c2955552b"),
                (vec![0xaa; 131], b"Test Using Larger Than Block-Size Key - Hash Key First",
                 "60e431591ee0b67f0d8a26aacbf5b77f8e0bc6213728c5140546040f0ee37f54"),
                (vec![0xaa; 131], case7_data,
                 "9b09ffa71b942fcb27635fbcd5b0e944bfdc63644f0713938a7f51535c3a35e2"),
            ];
            for (n, (key, data, want)) in cases.iter().enumerate() {
                let tag = hex(&hmac_sha256(key, data));
                assert!(tag.starts_with(want), "RFC 4231 case {}: {tag}", n + 1);
            }
            // The full tag of case 5, from Python's hmac.
            assert_eq!(
                hex(&hmac_sha256(&[0x0c; 20], b"Test With Truncation")),
                "a3b6167473100ee06e0c796c2955552bfa6f7c0a6a8aef8b93f860aab0cd20c5"
            );
        }
        // Long keys.
        {
            // A key longer than the block size must be hashed down (RFC 2104).
            let key = [0xa5u8; 131];
            let out = hmac_sha256(&key, b"data");
            assert_eq!(hex(&out),
                "10fae7e1a051c6bae391c9107bfabaf6cfe09afb09155180eb0acfd6d4764863");
            // A key of exactly one block is used as it is, and one byte more is hashed.
            assert_ne!(hmac_sha256(&[0xa5; 64], b"data"), hmac_sha256(&sha256(&[0xa5; 64]), b"data"));
            assert_eq!(hmac_sha256(&[0xa5; 65], b"data"), hmac_sha256(&sha256(&[0xa5; 65]), b"data"));
        }
        // Key and message lengths at the borders.
        {
            // Keys of 0 to 129 bytes and messages around the block and padding borders.
            // The expected digest is from Python's hmac and hashlib.
            let mut all = Vec::new();
            for k in [0, 1, 31, 32, 33, 63, 64, 65, 127, 128, 129] {
                for m in [0, 1, 55, 56, 63, 64, 65, 119, 120] {
                    all.extend_from_slice(&hmac_sha256(&pattern(k, 13, 7), &pattern(m, 7, 3)));
                }
            }
            assert_eq!(
                hex(&sha256(&all)),
                "b0063b85777ff7d2327ee69477eb833e6ce814bcc4672b5833a2ee599f0c5467"
            );
            // The empty key and a key of zero bytes are the same key (it is padded with zeros).
            assert_eq!(hmac_sha256(b"", b"m"), hmac_sha256(&[0; 32], b"m"));
            assert_eq!(hmac_sha256(b"", b"m"), hmac_sha256(&[0; 64], b"m"));
        }
        // The formula, written out.
        {
            // H((K xor opad) || H((K xor ipad) || m)), written out with the one-shot hash.
            let key = pattern(40, 3, 1);
            let msg = pattern(100, 5, 2);
            let mut inner: Vec<u8> = key.iter().map(|b| b ^ 0x36).chain([0x36; 24]).collect();
            inner.extend_from_slice(&msg);
            let mut outer: Vec<u8> = key.iter().map(|b| b ^ 0x5c).chain([0x5c; 24]).collect();
            outer.extend_from_slice(&sha256(&inner));
            assert_eq!(hmac_sha256(&key, &msg), sha256(&outer));
        }
    }

    #[test]
    fn hmac_in_pieces_is_the_same_as_in_one() {
        let key = pattern(70, 9, 4);
        let msg = pattern(300, 7, 1);
        let whole = hmac_sha256(&key, &msg);
        for size in [1, 3, 63, 64, 65, 150] {
            let mut mac = HmacSha256::new(&key);
            mac.update(b"");
            msg.chunks(size).for_each(|piece| mac.update(piece));
            assert_eq!(mac.finish(), whole, "pieces of {size}");
        }
    }

    #[test]
    fn a_copy_of_a_mac_goes_on_alone() {
        // HKDF keeps one keyed MAC and clones it for each block.
        let mut base = HmacSha256::new(b"key");
        base.update(b"start");
        let mut a = base.clone();
        let mut b = base.clone();
        a.update(b"-a");
        b.update(b"-b");
        assert_eq!(a.finish(), hmac_sha256(b"key", b"start-a"));
        assert_eq!(b.finish(), hmac_sha256(b"key", b"start-b"));
        assert_eq!(base.finish(), hmac_sha256(b"key", b"start"));
    }

    #[test]
    fn verify_wants_the_whole_tag() {
        let tag = hmac_sha256(b"key", b"message");
        let mac = || {
            let mut mac = HmacSha256::new(b"key");
            mac.update(b"message");
            mac
        };
        assert!(mac().verify(&tag));
        // A wrong byte, in any place, is refused.
        for i in 0..TAG_LEN {
            let mut bad = tag;
            bad[i] ^= 1;
            assert!(!mac().verify(&bad), "byte {i}");
        }
        // A tag that is cut short or made longer is refused, even when what is left is right.
        for n in [0, 1, 16, 31] {
            assert!(!mac().verify(&tag[..n]), "the first {n} bytes");
        }
        let mut longer = tag.to_vec();
        longer.push(0);
        assert!(!mac().verify(&longer));
        // The tag of another message or another key is refused.
        assert!(!mac().verify(&hmac_sha256(b"key", b"messagf")));
        assert!(!mac().verify(&hmac_sha256(b"kex", b"message")));
    }
}
