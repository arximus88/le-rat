//! RFC 7541 HPACK primitives test suite: integer coding, Huffman coding, and
//! static/dynamic tables.

use crate::hpack::huffman::{self, CODES};
use crate::hpack::integer;
use crate::hpack::table::{DynamicTable, Lookup, ENTRY_OVERHEAD, STATIC_LEN, STATIC_TABLE};
use crate::hpack::Error;

fn unhex(hex: &str) -> Vec<u8> {
    let clean: Vec<u8> = hex.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    assert_eq!(clean.len() % 2, 0);
    clean
        .chunks_exact(2)
        .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap())
        .collect()
}

#[test]
fn integer_rfc7541_appendix_c1_examples_and_round_trips() {
    let mut buf = Vec::new();
    integer::encode(5, 0x00, 10, &mut buf).unwrap();
    assert_eq!(buf, [0x0a]);
    assert_eq!(integer::decode(5, &buf), Ok((10, 1)));

    buf.clear();
    integer::encode(5, 0xe0, 1337, &mut buf).unwrap();
    assert_eq!(buf, [0xff, 0x9a, 0x0a]);
    assert_eq!(integer::decode(5, &buf), Ok((1337, 3)));

    buf.clear();
    integer::encode(8, 0x00, 42, &mut buf).unwrap();
    assert_eq!(buf, [0x2a]);
    assert_eq!(integer::decode(8, &buf), Ok((42, 1)));

    // High prefix bits must be preserved by encode and ignored by decode.
    buf.clear();
    integer::encode(4, 0x10, 0, &mut buf).unwrap();
    assert_eq!(buf, [0x10]);
    assert_eq!(integer::decode(4, &buf), Ok((0, 1)));

    for prefix in 1u8..=8 {
        let max_inline = (1u64 << prefix) - 1;
        for &val in &[0, 1, max_inline.saturating_sub(1), max_inline, max_inline + 1, 127, 128, 16384, u64::MAX] {
            let mut enc = Vec::new();
            let high_mask = if prefix < 8 { 0xffu8 << prefix } else { 0 };
            integer::encode(prefix, high_mask, val, &mut enc).unwrap();
            assert_eq!(integer::decode(prefix, &enc), Ok((val, enc.len())), "prefix={prefix} val={val}");
        }
    }
}

#[test]
fn integer_invalid_prefix_truncated_and_overflow_are_refused() {
    let mut buf = Vec::new();
    assert_eq!(integer::encode(0, 0, 1, &mut buf), Err(Error::InvalidPrefix));
    assert_eq!(integer::encode(9, 0, 1, &mut buf), Err(Error::InvalidPrefix));
    assert_eq!(integer::decode(0, &[0]), Err(Error::InvalidPrefix));
    assert_eq!(integer::decode(9, &[0]), Err(Error::InvalidPrefix));

    assert_eq!(integer::decode(5, &[]), Err(Error::Truncated));
    assert_eq!(integer::decode(5, &[0x1f]), Err(Error::Truncated));
    assert_eq!(integer::decode(5, &[0x1f, 0x80]), Err(Error::Truncated));

    // Overlong / u64-overflowing continuation sequences must fail cleanly.
    let overflow = [0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x02];
    assert_eq!(integer::decode(8, &overflow), Err(Error::IntegerOverflow));
    let overlong_zeros = [0x1f, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x00];
    assert_eq!(integer::decode(5, &overlong_zeros), Err(Error::IntegerOverflow));
}

#[test]
fn huffman_kraft_sum_and_all_256_byte_values_round_trip() {
    let kraft: u64 = CODES.iter().map(|&(_, len)| 1u64 << (30 - len)).sum();
    assert_eq!(kraft, 1u64 << 30);

    // Every individual byte 0x00..=0xFF must round-trip cleanly.
    for b in 0u8..=255 {
        let mut enc = Vec::new();
        huffman::encode(&[b], &mut enc);
        assert_eq!(enc.len(), huffman::encoded_len(&[b]));
        assert_eq!(huffman::decode(&enc), Ok(vec![b]), "byte {b}");
    }

    let all_bytes: Vec<u8> = (0u8..=255).collect();
    let mut enc = Vec::new();
    huffman::encode(&all_bytes, &mut enc);
    assert_eq!(enc.len(), huffman::encoded_len(&all_bytes));
    assert_eq!(huffman::decode(&enc), Ok(all_bytes));

    assert_eq!(huffman::decode(&[]), Ok(Vec::new()));
    assert_eq!(huffman::encoded_len(&[]), 0);

    // RFC 7541 Appendix C.4.1 "www.example.com"
    let mut host = Vec::new();
    huffman::encode(b"www.example.com", &mut host);
    assert_eq!(host, unhex("f1e3 c2e5 f23a 6ba0 ab90 f4ff"));
    assert_eq!(huffman::decode(&host), Ok(b"www.example.com".to_vec()));
}

#[test]
fn huffman_invalid_padding_and_eos_symbol_are_refused() {
    // 'a' is 5 bits (00011); valid 3-bit padding is 111 -> 0x1f.
    assert_eq!(huffman::decode(&[0x1f]), Ok(b"a".to_vec()));
    // Any 0 bit inside the 3-bit padding must be refused.
    for bad_pad in 0u8..7 {
        let byte = (0x03 << 3) | bad_pad;
        assert_eq!(huffman::decode(&[byte]), Err(Error::InvalidHuffmanPadding), "byte={byte:#04x}");
    }

    // 8 bits of 1s is > 7 bits of padding without forming a symbol -> refused.
    assert_eq!(huffman::decode(&[0xff]), Err(Error::InvalidHuffmanPadding));
    // '0' (5 bits: 00000) + 11 bits of 1s (3 bits in byte 0, 8 bits in byte 1).
    assert_eq!(huffman::decode(&[0x07, 0xff]), Err(Error::InvalidHuffmanPadding));

    // Explicit 30-bit EOS symbol (0x3fffffff) followed by 2 padding 1s -> 0xff, 0xff, 0xff, 0xff.
    assert_eq!(huffman::decode(&[0xff, 0xff, 0xff, 0xff]), Err(Error::HuffmanEos));
    // 'a' (5 bits: 00011) + 30-bit EOS (111 | ffffffff | 111) + 5 pad 1s.
    assert_eq!(huffman::decode(&[0x1f, 0xff, 0xff, 0xff, 0xff]), Err(Error::HuffmanEos));
}

#[test]
fn static_and_dynamic_tables_index_lookup_and_evict_per_rfc7541() {
    assert_eq!(STATIC_LEN, 61);
    let mut table = DynamicTable::new(128);
    assert_eq!(table.get(0), None);
    assert_eq!(table.get(1), Some((&b":authority"[..], &b""[..])));
    assert_eq!(table.get(2), Some((&b":method"[..], &b"GET"[..])));
    assert_eq!(table.get(61), Some((&b"www-authenticate"[..], &b""[..])));
    assert_eq!(table.get(62), None);
    assert_eq!(STATIC_TABLE[60], (&b"www-authenticate"[..], &b""[..]));

    // Entry overhead is 32 octets: "a" (1) + "b" (1) + 32 = 34.
    table.insert(b"a".to_vec(), b"b".to_vec());
    assert_eq!(table.size(), 2 + ENTRY_OVERHEAD);
    assert_eq!(table.len(), 1);
    assert_eq!(table.get(62), Some((&b"a"[..], &b"b"[..])));

    // Newest inserted entry is always at index 62.
    table.insert(b"c".to_vec(), b"dd".to_vec());
    assert_eq!(table.get(62), Some((&b"c"[..], &b"dd"[..])));
    assert_eq!(table.get(63), Some((&b"a"[..], &b"b"[..])));
    assert_eq!(table.size(), 34 + 35);

    // Lookup prefers exact match across static and dynamic tables.
    assert_eq!(table.find(b":method", b"GET"), Lookup::Exact(2));
    assert_eq!(table.find(b":method", b"PUT"), Lookup::NameOnly(2));
    assert_eq!(table.find(b"c", b"dd"), Lookup::Exact(62));
    assert_eq!(table.find(b"c", b"other"), Lookup::NameOnly(62));
    assert_eq!(table.find(b"missing", b"x"), Lookup::None);

    // Reducing max_size evicts oldest entries first.
    table.set_max_size(40);
    assert_eq!(table.len(), 1);
    assert_eq!(table.get(62), Some((&b"c"[..], &b"dd"[..])));
    assert_eq!(table.get(63), None);

    // RFC 7541 §4.4: inserting an entry larger than max_size empties the table without error.
    table.insert(b"too-big".to_vec(), b"for-40-byte-table".to_vec());
    assert!(table.is_empty());
    assert_eq!(table.size(), 0);
}
