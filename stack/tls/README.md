# rattle-tls

The formats of TLS 1.3 ([RFC 9846](https://www.rfc-editor.org/rfc/rfc9846), which obsoletes RFC 8446) for the Rattle back end: records, handshake messages, the `ClientHello` that a server reads, the messages that it writes, and alerts. No keys and no input or output: bytes in, values out, and values in, bytes out. Step 6 of [the HTTPS plan](../../rfcs/0000-https.md), the tested half.

## Read this first

This is plain Rust, **tested and not proved**. No grammar and no theorem cover it yet (see "Shaped for a grammar" below), and it has had **no outside review**. It handles no secret: there is no key, no signature and no hash in it, so nothing here depends on timing. Its job is to read what strangers send before anything has been checked, and the rules for that are the ones the tests hold it to:

- No panic and no read past the end for any input.
- No allocation that grows with a length field. Reading allocates nothing but the one message that is being joined from records, and that is bounded by a limit that the caller sets (see `handshake`).
- Every refusal is an `Error` that names the alert to send (RFC 9846 section 6.2): `decode_error` for bytes that do not fit the syntax, `illegal_parameter` for a syntax that fits and says something that is not allowed, `missing_extension`, `protocol_version` and the rest where the RFC names them.
- Every length is checked against what is there, and bytes left over are refused where the RFC says so (section 4.3).
- Where the RFC leaves a receiver a choice, the strict side is taken, and the tables below say so.

Nothing here sends anything. The caller turns an `Error` into an alert record (`Alert::from_error`, `plaintext::write_record`) and closes the connection.

## What is here

| Module | What it does |
|---|---|
| `error` | `AlertDescription` (all 28 values of section 6, and `Unknown`), `Alert` (two bytes), `Error` (an alert and a fixed text for the log, never made from input) |
| `reader` | `Reader` (a cursor with checked reads of `u8`, `u16`, `u24` and vectors with a one-, two- or three-byte length) and `Writer` (`vec` writes a length in front of a body and refuses a body that does not fit its range) |
| `plaintext` | `RecordHeader::parse` and `split`: the five-byte header with the limits of section 5.1, a record cut off the front of a stream. `write_record` |
| `handshake` | The four-byte header, `parse_header`, `write_message`, and `MessageReader`, which joins the fragments of handshake records into whole messages (cut over records, or several in one) and says when it is at a message boundary |
| `extension` | An extension list read once as a whole (no type twice), and the bodies of `supported_versions`, `supported_groups`, `key_share`, `signature_algorithms`, `server_name`, ALPN and `cookie`, each with a reader and a writer |
| `client_hello` | `ClientHello::parse` and `parse_message`: the fields of a hello as views into the input, the rules of sections 4.2.2 and 9.2, and `to_body`, which writes the same hello again from the values that were read |
| `server` | Writers (and readers, for the tests and for a client) of `ServerHello`, `HelloRetryRequest`, `EncryptedExtensions`, `Certificate`, `CertificateVerify` and `Finished`, and the bytes that a `CertificateVerify` signs |

The names `schedule` and `record` are left free for the key schedule and record protection that come next.

## What is refused

Records (`plaintext`):

| Input | Alert |
|---|---|
| A content type that is not 20, 21, 22 or 23 | `unexpected_message` |
| A fragment over 2^14 bytes (2^14 + 256 if protected), judged as soon as the header is there | `record_overflow` |
| Unprotected `application_data` | `unexpected_message` |
| An unprotected `handshake` record with no bytes, or an `alert` record that is not two bytes | `decode_error` |
| A `change_cipher_spec` record that is not the single byte 1 | `unexpected_message` |

`legacy_record_version` is read and never checked, as section 5.1 says.

`ClientHello` (`client_hello`, `extension`):

| Input | Alert |
|---|---|
| `legacy_version` other than 0x0303 | `protocol_version` |
| A length that runs past the end, bytes left over, a session id over 32 bytes, no cipher suite or an odd number of bytes of them | `decode_error` |
| Compression methods other than the single byte 0 | `illegal_parameter` |
| An extension type twice, a `pre_shared_key` that is not last | `illegal_parameter` |
| A body of a known extension that does not fit its structure | `decode_error` |
| A group twice in `supported_groups` (the RFC allows refusing it) | `illegal_parameter` |
| A key share for a group that `supported_groups` does not have, for a group twice, or out of the order of `supported_groups` | `illegal_parameter` |
| A `server_name` with more than one name, a name type other than `host_name`, or a name that is not letters, digits, `-`, `.` and `_` in labels of 1 to 63 bytes, 253 bytes at most, an IPv4 address, or with a trailing dot | `illegal_parameter` |
| A hello that offers TLS 1.3 (0x0304 in `supported_versions`) and has no `signature_algorithms` or no `supported_groups` with no `pre_shared_key`, or only one of `supported_groups` and `key_share` | `missing_extension` |

A hello with no `supported_versions`, or without 0x0304 in it, is read and returned: it is not a TLS 1.3 hello, and answering it with `protocol_version` is the caller's decision (`offers_tls13`). A hello with no extension block at all is read too (a TLS 1.2 client may send one).

Extensions that this crate does not read (`psk_key_exchange_modes`, `early_data`, `signature_algorithms_cert`, padding, `encrypted_client_hello`, GREASE values and the rest) are skipped, but a doubled one is refused like any other. `pre_shared_key` is not read inside: its place (last) is checked, and `ClientHello::pre_shared_key` says that it was there. This stack has no resumption and no 0-RTT, and ignores both.

The length of a `key_exchange` is not checked per group here (32 bytes for X25519, 65 for P-256): that belongs to the key exchange, which has to check its input anyway.

Joining messages (`handshake`): an empty fragment is `decode_error`; a message whose header says more than the limit given to `MessageReader::new` is `decode_error`, judged as soon as its four header bytes are there, before any of its body is stored; a whole message that was not taken before more bytes were fed is `internal_error` (a fault of the caller). The reader holds at most `4 + max_len + 2^14` bytes. `at_boundary` is what a caller asks when a record of another type arrives or the keys change: section 5.1 forbids a message that spans either.

## The messages that a server writes

Each `write_*` returns the whole message with its header, ready for records and for the transcript hash. The writers refuse, with `internal_error`, a value that does not fit its field (a session id echo over 32 bytes, an empty certificate, a context over 255 bytes, a signature over 65,535 bytes, a list that does not fit its length). The extension order is fixed (`server` module doc) so the same input gives the same bytes. `certificate_verify_input(server, transcript_hash)` gives the bytes that the signature covers (section 4.5.2). The HelloRetryRequest `random` is the constant of section 4.2.3.

## Shaped for a grammar

The reader is written so that a grammar like [`rattle/examples/http`](../../rattle/examples/http/README.md) can be written for it and the theorem "what it reads is the one reading" (as `head_reads` and `one_head` there) added later. Each message is read by one function that takes a `Reader`, reads the fields in the order of the RFC's `struct`, and calls `finish` where the struct ends; each variable-length field goes through `vec8`, `vec16` or `vec24` and then one range check; lists are checked once and then walked by an iterator that cannot fail. The hello writes back to the bytes that were read (`to_body`), which is the second half of such a theorem. **None of that is done: there is no grammar, no AnTT and no proof in this crate.** What exists is the tests below.

## Tests

`stack/test.sh tls` runs them; each source file has a `mod tests` at the bottom, and `src/traces.rs` holds the ones that go through several modules.

- **RFC 8448.** `vectors.py` cuts all 41 "send ... record" blocks of the traces (sections 3 to 7) out of the text of the RFC, checks the octet counts that the RFC states, and writes `src/rfc8448.rs`; `vectors.py RFC8448.txt RFC9846.txt` (no `--write`) checks that the file is what the texts give. The tests take every handshake message in them (6 or more ClientHellos, ServerHellos and the HelloRetryRequest, EncryptedExtensions, Certificate (also a client's, with a request context), CertificateVerify, Finished), read it through the record layer and the joiner, read it with the matching reader and write it again from what was read: **byte for byte the same**. The records that are protected are found by their length; the alerts and `change_cipher_spec` records are read. The signed content of RFC 9846 section 4.5.2 is built and compared with the RFC's own example.
- **Real programs.** `capture.py` runs `openssl s_client` (OpenSSL 3.5.5) and `curl` (8.18.0) against a listener on 127.0.0.1 and records the first record, with variants (default groups with the hybrid ML-KEM share, X25519 only, P-256 first, ChaCha20 only, one signature algorithm, SNI and ALPN, `--http1.1`). Two sessions of `openssl s_client` against `openssl s_server` go through a small relay that keeps the plaintext records of both sides: one plain, one with a HelloRetryRequest (the server only does P-256). `src/real_hellos.rs` is that recording. The tests read the hellos, the ServerHello and the HelloRetryRequest and check the fields against what each program was told.
- **Every cut and every changed byte.** Each hello of both sources (more than 20) is cut at every length (the whole message: always `decode_error`; the body: refused, except the one cut that leaves a hello with no extension block, which is a hello and writes back), and every byte is changed to 11 values (0, 1, 2, 0x7f, 0x80, 0xfe, 0xff, the byte plus or minus 1 and with a bit flipped): the answer is a refusal, or a hello that **writes back to the very bytes that were read**. A test with all 256 values of every byte is ignored by default (`--ignored every_byte`). Every bit of a record flipped goes through `split`, the joiner and the reader.
- **Doubled and reordered extensions.** Each extension of each hello doubled, at the end, at the front and next to itself: always `illegal_parameter`. The list reversed and rotated to each place: the same hello, writing back to the reordered bytes, except that a `pre_shared_key` that is not last is refused. Each extension left out in turn.
- **Largest and smallest.** A hello of more than 131,000 bytes (the greatest a `ClientHello` can be: 32 bytes of session id, 32,767 cipher suites, an extension block of 65,535 bytes) goes through nine records, the joiner and the reader and writes back. Each vector at its largest length and one more, from the one-byte length to the three-byte one; the numbers `u24` and the length fields at their edges; all 65,536 values of a record's length field.
- **Random mutation.** A seeded generator (xorshift) cuts, inserts, deletes, duplicates, swaps and overwrites bytes of the same hellos (and sets length fields to 0, 1 and 255). 40,000 run in the normal test; `TLS_MUTATIONS=3000000 TLS_SEED=1 $STACK_OUT/tls-tests --ignored millions` runs as many as you ask. The same kind of mutation goes through the readers of `ServerHello`, `Certificate`, `CertificateVerify`, `Finished`, `EncryptedExtensions`, alerts, records and every extension body.
- **The HelloRetryRequest constant** is compared with SHA-256 of "HelloRetryRequest" from the `crypto` crate (the one use of it).

`stack/controls.py` plants a bug for each guard (a limit moved by one, a check removed, a type table changed, a field left out) and requires that exactly the named test fails.

## Not done

- A grammar and proofs (above), and nothing in AnTT.
- The key schedule and the protection of records (`schedule`, `record`), the state machine and the choice of a cipher suite.
- Reading `pre_shared_key`, `psk_key_exchange_modes` and `early_data` inside, and `signature_algorithms_cert`.
- A TLS 1.2 or older hello is read only as far as `offers_tls13` needs, and refused where it has a field that is out of range.
- Real hellos of browsers: only OpenSSL and curl are recorded here. Chrome's hello (GREASE, its own order, `encrypted_client_hello`, padding) is imitated in the tests by hand-made extensions of unknown types, not recorded.
- `ClientHello` extensions of the `Certificate` message of a client (client authentication is not in the plan).
