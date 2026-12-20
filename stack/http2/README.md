# http2

HTTP/2 for the Rattle back end, starting with HPACK primitives (RFC 7541). Tracking: [#272](https://github.com/openrattleorg/rattle/issues/272).

All code here is pure (no sockets, no clocks, no threads, no `unsafe`, standard library only) so it can be verified in AnTT when moved from `.rs` to `.rt`.

## Current scope (PR 1A: HPACK primitives)

| Module | What it does |
|---|---|
| `hpack::integer` | Prefix-coded integers for 1–8 bit prefixes (RFC 7541 section 5.1) |
| `hpack::huffman` | Canonical Huffman encoder and strict decoder for all 256 byte values + EOS rejection (RFC 7541 section 5.2 and Appendix B) |
| `hpack::table` | The 61-entry static table (Appendix A) and FIFO dynamic table with size accounting (`name.len() + value.len() + 32`), eviction, and max-size updates |

HPACK header block encoding/decoding, HTTP/2 binary framing, stream multiplexing, and `server` integration follow in later PRs.

## Tests

```sh
stack/test.sh http2
```

They check RFC 7541 Appendix C.1 integer vectors and overflow handling, all 256 byte values through Huffman encode/decode, invalid Huffman padding and explicit EOS rejection, and static/dynamic table indexing and eviction rules.
