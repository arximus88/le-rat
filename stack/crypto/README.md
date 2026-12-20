# rattle-crypto

SHA-2 (256/512), HMAC-SHA-256, HKDF, PBKDF2, ChaCha20-Poly1305, X25519, ECDSA P-256
and constant-time compare for Rattle.

## Read this first

This is plain Rust, **tested and not proved**. No theorem covers any of it, and
no AnTT specification exists yet (the plan is `rfcs/0000-https.md`). It has had
**no outside review**. **Nothing about timing is checked by a machine**: the
code is written to avoid branches and indexes that depend on secrets, but no
tool has confirmed that the running time is independent of them, and it does not
wipe keys from memory. Do not rely on it to guard anything on the internet.

## What is here

| Module | Function | Notes |
|---|---|---|
| `sha2` | `sha256(bytes) -> [u8;32]`, `sha512(bytes) -> [u8;64]` | FIPS 180-4 |
| `sha2` | `Sha256::new/update/finish`, `Clone` | Streaming: TLS records and large uploads. A copy taken in the middle reads the digest so far while the original goes on (TLS transcript hash) |
| `hmac` | `HmacSha256::new/update/finish/verify`, `hmac_sha256(key, msg)` | RFC 2104: `H((K xor opad) \|\| H((K xor ipad) \|\| m))`. In pieces. `verify` uses `ct::eq` and wants all 32 bytes |
| `hkdf` | `extract`, `expand`, `expand_label` | RFC 5869 and `HKDF-Expand-Label` of TLS 1.3 (RFC 9846, 7.1). An error, not a panic, for a bad length, label or context |
| `pbkdf2` | `pbkdf2_sha256(password, salt, iterations, out)` | RFC 8018, 5.2, any output length. Checked against RFC 7914's vectors. SCRAM's `Hi` and the `auth` crate's password hashes |
| `ct` | `eq(a, b) -> bool` | Constant-time equality, the one function a crypto library gets wrong most often (timing leaks) |
| `chacha20` | `block`, `apply` | RFC 8439 sections 2.1 to 2.4; the counter never wraps |
| `poly1305` | `mac`, `Poly1305` | RFC 8439 section 2.5; limbs mod 2^130 - 5 |
| `aead` | `seal`, `open`, `seal_in_place`, `open_in_place` | RFC 8439 section 2.8; the tag is checked before anything is decrypted |
| `x25519` | `public_key(secret)`, `shared_secret(secret, peer) -> Result` | RFC 7748; limbs mod 2^255 - 19; an error if the result is all zeros (RFC 9846 section 7.4.2). The raw `x25519(k, u)` is private on purpose |
| `p256` | `SigningKey::from_bytes -> Result`, `public_key()`, `sign(message) -> Signature`; `Signature::to_bytes`, `to_der`, `from_bytes`, `from_der`; `VerifyingKey::from_bytes`, `verify` | ECDSA on P-256 with SHA-256 (FIPS 186-5), nonce by RFC 6979; strict DER and point checks when reading |
| `mont` | (private) | Montgomery arithmetic mod a 256-bit prime, four 64-bit limbs; used by `p256` for the field and the scalars |

## Status and what the tests show

The tests are in a `mod tests` at the bottom of each source file in `src/`.
Run them with `stack/test.sh crypto`. They check:

- FIPS 180-4 vectors and the digests of every message length from 0 to 200
  bytes, in pieces of many sizes (from Python's `hashlib`);
- all seven cases of RFC 4231 for HMAC-SHA-256, and keys and messages at the
  borders of the 64-byte block;
- the SHA-256 cases (1 to 3) of RFC 5869, appendix A, and the 255-block limit;
- the key schedule of RFC 8448, section 3, through `expand_label`, and the bytes
  of the `HkdfLabel` it builds.

A pass means the code is correct on these vectors, not that it is proved
correct. `stack/controls.py` plants a realistic bug for each guard (a wrong
counter byte in HKDF, the two pads swapped, a tag cut short in `verify`, a wrong
limit) and checks that the tests catch it.

Outside the committed tests, the same code was compared with Python's `hmac` and
`hashlib` on random cases and run on Wycheproof's `hmac_sha256_test.json` and
`hkdf_sha256_test.json`. Those files are not in this repository.

## ChaCha20-Poly1305 (RFC 8439)

Step 3 of [the HTTPS plan](../../rfcs/0000-https.md): the cipher that TLS 1.3
will use first. Plain Rust, `std` only, no `unsafe`.

- **Timing.** No branch and no table lookup depends on a key, a plaintext or a
  tag: the cipher is add, rotate and xor, and Poly1305 is multiplications and
  masks. The last reduction of Poly1305 selects with a mask, not an `if`. But
  nothing checks this on the compiled code. The compiler may turn a mask into a
  branch (it is allowed to), and 64-bit multiplication is constant time on
  current x86-64 and 64-bit Arm cores because of the processor, not because of
  this code. Rattle cannot state timing properties yet (the plan says so). Keys
  and the one-time Poly1305 key are not wiped from memory.
- **Nonce.** The caller must never use one nonce twice under one key; this code
  cannot see it. TLS 1.3 builds the nonce from a record counter.
- **Counter.** One key and nonce cover at most 2^32 blocks. `chacha20::apply`
  returns an error before changing anything if the data would need more; the
  counter never wraps. In the AEAD that makes the longest message 2^38 - 64
  bytes, the RFC's limit, an error for `seal` and `open`.
- **Misuse.** `open` and `open_in_place` check the tag with `ct::eq` before they
  decrypt. If it does not match, the buffer is exactly as it was: no plaintext
  of a forged message is ever visible. A Poly1305 key is made fresh for each
  message from block 0 of the cipher.
- **Poly1305.** Five limbs of 26 bits; the module doc says why no sum or
  product can reach 2^64, and `mul`, `carry` and `freeze` are small separate
  functions so that each can be proved equal to arithmetic mod 2^130 - 5 later.

### Tests

`stack/test.sh crypto` runs every vector of RFC 8439 (quarter round alone and
in a state, block function with its states, stream, Poly1305 with the edge
cases of appendix A.3, key generation, AEAD of 2.8.2 and A.5), messages of
every length from 0 to 300 sealed and opened (also in place), every single
flipped bit of the tag, ciphertext, additional data, nonce and key refused, the
length and counter limits, and 3000 random Poly1305 inputs against a plain
big-number implementation written in the test. Each test that matters has a
planted bug in `stack/controls.py`.

Another implementation, on request (not part of the normal run). With the
`openssl` command line (3.x) and the test binary that `test.sh` builds:

    python3 stack/crypto/outside.py 3000 7 > cases.txt
    RATTLE_CRYPTO_CASES=cases.txt $STACK_OUT/crypto-tests --ignored

`outside.py` makes the cases with OpenSSL's own ChaCha20 and Poly1305, joined by
the construction of RFC 8439 section 2.8, so the result does not come from this
crate. What was run for this change: 3000 valid cases (0 to 16 KiB, additional
data of 0 to 100 bytes) and 750 copies with one flipped bit; all agree. The
vectors in `src/rfc8439_vectors.rs` were compared with the text of RFC 8439,
field by field, and run through OpenSSL the same way.
Wycheproof's `chacha20_poly1305_test.json` was not run.

### Speed

`seal_in_place` of a 16 KiB record, built with `rustc -O`, on one core of an
AMD EPYC 9B45: about 630 MiB/s, 25 microseconds a record. ChaCha20 alone about
800 MiB/s and Poly1305 alone about 2250 MiB/s. It is plain scalar code, no
SIMD; that is enough for now and can be improved later.

## X25519 (RFC 7748)

Step 4 of [the HTTPS plan](../../rfcs/0000-https.md): the key exchange that TLS
1.3 will use. Plain Rust, `std` only, no `unsafe`. Tested and not proved, and no
outside review. Each side makes a fresh secret of 32 random bytes (the caller
supplies them; the plan's `random` module is step 2), sends `public_key(secret)`,
and gets the same 32 bytes from `shared_secret` with the other's public key.

- **All-zero result.** A peer key of small order makes the result 32 zero bytes
  whatever our secret is. `shared_secret` returns `Error::LowOrderPoint` then:
  RFC 7748 section 6.1 allows the check and RFC 9846 section 7.4.2 requires it
  for TLS. The raw function `x25519(k, u)` is not public, so that no caller can
  skip the check by accident.
- **Decoding.** The scalar is clamped (RFC 7748 section 5). The top bit of `u` is
  ignored. A `u` from p = 2^255 - 19 up to 2^255 - 1 is accepted and reduced, as
  the RFC says implementations MUST. The result is always the one number below p.
- **Arithmetic.** Five limbs of 51 bits, products in `u128`, each step a small
  function (`add`, `sub`, `mul`, `carry`, `reduce`, `freeze`, `invert`, `cswap`).
  The module doc gives the worst case of every sum and why nothing overflows.
- **Timing.** The ladder runs 255 steps with a swap by mask; no branch and no
  index depends on the secret. The one branch on a result, the zero check, has an
  outcome that depends on the peer's key only. **Nothing checks this by
  machine**: the compiler may turn a mask into a branch, and constant-time 64-bit
  multiplication is a property of today's processors. The secret is not wiped
  from memory.

### Tests

`stack/test.sh crypto` runs every vector of RFC 7748 section 5.2 (the two single
cases, 1 and 1,000 iterations) and section 6.1; the ladder against the same
algorithm written with big numbers in the test; each field operation against a
plain big-number implementation on random limbs and on every pair of edge limbs
(limbs of 0, 1, 19, around 2^51 and up to the bound 2^52 - 1), with the exact
bounds of the module doc checked on every output; the final reduction on all
32,768 combinations of edge limbs; `u` from p up to 2^255 - 1; all seven
encodings of the small-order points, with the top bit of `u` clear and set,
refused; two shared secrets with a zero first or last byte, which must not be
refused; the clamp and the top bit of `u`, bit by bit. The 1,000,000-iteration
case of the RFC is an ignored test (`--ignored rfc7748_one_million`, 36 seconds
built with `-O`); it passed. Every planted bug for it is in `stack/controls.py`.

Another implementation, on request, the same way as for the AEAD:

    python3 stack/crypto/outside.py x25519 3000 1 > x.txt   # seed 1; 2 for the second run
    RATTLE_X25519_CASES=x.txt $STACK_OUT/crypto-tests --ignored x25519::tests::cases_from_another

`outside.py` makes the cases with OpenSSL's own `pkey` and `pkeyutl -derive` (3.x
command line, no Python package, no network), so the result does not come from
this crate. The peer is 32 random bytes in 45 percent of the cases, otherwise a
public key made by OpenSSL, runs of 0 and 255, `p + j` (with and without the top
bit), a small-order point (with and without the top bit) or the base point.
OpenSSL refuses a result of all zeros, as `shared_secret` does. What was run for
this change: 6,000 cases in two seeds (3,000 each), 5,345 shared secrets and 655 refused; all agree. Also OpenSSL's own shared secrets for the two pairs with a zero first or last byte that the tests hold.

`python3 stack/crypto/outside.py x25519-wycheproof x25519_test.json > wp.txt`
turns Wycheproof's file (`testvectors_v1` of C2SP/wycheproof, not in this
repository) into the same lines, and the same test runs them. All 518 cases agree:
487 shared secrets and 31 with an all-zero result that `shared_secret` refuses
(Wycheproof marks them "acceptable", since a library may or may not refuse). The
other "acceptable" cases (twists, non-canonical `u`, special keys) are computed as
Wycheproof gives them.

### Speed

One `shared_secret`, built with `rustc -O`, on one core of an AMD EPYC 9B45: about
36 microseconds (27,500 a second). Plain scalar code with a general multiply for
squaring; it can be made faster later and a TLS handshake needs two.

## ECDSA on P-256 (FIPS 186-5, RFC 6979)

Step 5 of [the HTTPS plan](../../rfcs/0000-https.md): the signature of the
`CertificateVerify` message of a TLS 1.3 server (`ecdsa_secp256r1_sha256`, RFC 9846
section 4.2.3), and a verifier for what comes later (client certificates, an HTTPS
client). Plain Rust, `std` only, no `unsafe`. **Tested and not proved**, no outside
review, constant time **by construction and not checked by machine**.

- **Interface.** `SigningKey::from_bytes(&[u8; 32])` refuses 0 and every value from
  `n` up. `public_key()` is the 65 bytes `04 || x || y`; `verifying_key()` is the same
  as a `VerifyingKey`. `sign(message)` hashes with SHA-256 and gives a `Signature` with
  `to_bytes()` (`r || s`, 64 bytes) and `to_der()` (`ECDSA-Sig-Value`, what TLS wants:
  minimal integers, 8 to 72 bytes). `VerifyingKey::from_bytes(&[u8])`,
  `Signature::from_bytes(&[u8; 64])`, `Signature::from_der(&[u8])` and
  `VerifyingKey::verify(message, &signature) -> Result<(), Error>` read and check.
  Reading a key from PEM is step 8.
- **`s` is not normalized** ("low s"). FIPS 186-5 and RFC 9846 section 4.2.3 do not ask
  for it (the rule is Bitcoin's and Ethereum's, against transaction malleability), the
  first vector of RFC 6979 A.2.5 has a high `s`, and the verifier accepts `s` and `n - s`.
- **Refusals** (each has a test that names the case): a public key that is not 65 bytes
  starting with `04`, has a coordinate from `p` up, or is not on the curve; an `r` or `s`
  that is 0 or from `n` up; a signature that is not the one shortest DER form (other tag,
  wrong or long-form length, empty, negative or needlessly padded integer, more than 32
  digits, bytes after it); a signature that does not match. Every point of the curve is
  in the group (prime order, cofactor 1), so nothing else is checked on the key.
- **The verifier may branch on everything**: key, message and signature are public. It
  must not be given a secret. It reuses the multiplication of signing, so it happens to
  be constant time as well, which nothing relies on.
- **Nonce: deterministic, RFC 6979 section 3.2**, with its retry loop (a candidate of
  0 or from `n` up, or one that gives `r = 0` or `s = 0`, is dropped and the next is
  made). The hedged variant of section 3.6 (32 random bytes more in the first two
  HMACs) protects against an attacker who makes the machine sign one message
  repeatedly (fault attacks, power analysis), and falls back to the deterministic
  one when the random source is dead. A TLS 1.3 server never signs one message twice:
  the text it signs holds the transcript hash, which covers its own fresh random and
  key share. So the hedge has nothing to protect here, and the deterministic version
  has the better arguments (no random source at signing time, the RFC's vectors
  apply). **The TLS server should use this one.**
- **Arithmetic.** Montgomery form on four 64-bit limbs, one routine (`mont::Modulus`)
  for the field mod `p` and the scalars mod `n`. Why: the NIST special-form
  reductions would need a separate argument for `p` and none exists for `n`; with
  Montgomery one product routine, always fully reduced values (equal numbers have
  equal limbs) and no division anywhere. The module doc of `mont` argues every
  limb and every bound, as `x25519` does; the constants `R mod m` and `R^2 mod m`
  are computed at compile time, and `n0` is checked there.
- **Group.** Complete addition and doubling for `a = -3` (Renes, Costello, Batina,
  Eurocrypt 2016, algorithms 4 and 6): the same field operations for every pair of
  points, including `P + P`, `P + (-P)` and infinity, so no case depends on the
  secret. A scalar is used in 64 windows of 4 bits; each window does 4 doublings and
  one addition, also when the bits are 0, and chooses its table entry by reading all
  16 and keeping one with a mask.
- **Timing.** No branch and no index depends on the key, the nonce or `s`. The loop
  of the nonce branches on a candidate being out of range (probability about
  `2^-32`) and says only that. **Nothing checks this by machine**: the compiler may
  turn a mask into a branch, 64-bit multiplication is constant time on current x86-64
  and 64-bit Arm cores because of the processor, and the test only counts field
  operations. Key, nonce and intermediate values are not wiped from memory.
- **Not here.** PEM or DER private keys (a pull request of its own), compressed points,
  P-384, a low-s rule, and the AnTT proof.

### Tests

`stack/test.sh crypto` runs: appendix A.2.5 of RFC 6979 (public key, the nonces `k`,
`r` and `s` for "sample" and "test" with SHA-256, and their DER and 64-byte forms);
the nonces after a rejection and for a hash from `n` up (a second implementation of
the RFC, with Python's `hmac`, checked against OpenSSL's deterministic ECDSA);
candidates of 0, `n`, `n + 1` and 2^256 - 1 skipped and an `s` of 0 retried; keys 0,
`n`, `n + 1`, `p - 1` and 2^256 - 1 refused and `1`, `n - 1` accepted (their public
keys are `G` and `-G`); the constants of the curve against `p`'s formula and three
known multiples of `G`; the field and the scalar arithmetic (add, subtract, negate,
Montgomery product, conversions, power, inverse, one reduction, the bytes) against a
plain big-number implementation in the test on random and edge limbs (limbs of 0,
all ones, powers of two and the limbs of the modulus and its neighbors) and in
every pair of edge values, for both moduli; the group law through the complete
formulas (infinity, inverse points, doubling by addition, commutativity,
associativity, points with other coordinates, `n G` the point at infinity) against
the textbook affine rule in big numbers; the windows against a plain double and add
over scalars of every shape and a scalar from `n` up; a check that scalars of every
shape, and every pair of points, cost the same field operations; DER with leading
zero bytes, high bits, the shortest and longest forms and random numbers, against a
second encoder; signatures of 20 keys that verify, with a changed message, `r`, `s` or
key refused, and `n - s` accepted; hashes of 0, 1, `n - 1`, `n`, `n + 1` and 2^256 - 1
signed and verified under the keys `1`, `n - 1` and the RFC's (so that the two
multiples added in `verify` are one point, or a point and its inverse); public keys
that are not points (wrong length or prefix, compressed, a coordinate changed, `x` and
`y` swapped, `x` or `y` equal to `p`, `x + p` of a real point); 25 DER encodings that are
refused, one fault each; `r` and `s` of 0, `n`, `n + 1` and 2^256 - 1 in both forms.
Each guard has a planted bug in `stack/controls.py` that exactly one test catches. A bug
in the arithmetic or the formulas themselves makes many tests fail, so the controls plant
guards and edge cases. **Things no test reaches**: the check for `r = 0` (it needs a
`k` whose point has `x = 0` or `x = n`, and nobody knows one); that the table is read
in full (a lookup by index gives the same answers; only the code and the operation
count speak for it); the check that `y` is below `p` in a public key (it needs a
point of the curve with `y` below 2^224, and none is known: with `y + p` out of range
the equation fails anyway); and the explicit refusal of the point at infinity in
`verify` (the arithmetic refuses it too, because `r` is never 0).

Another implementation, on request (not part of the normal run), with the test
binary that `test.sh` builds and `pip install cryptography` (OpenSSL 3.2 or later):

    python3 stack/crypto/outside.py p256-random 12000 1 > e.txt
    RATTLE_P256_CASES=e.txt RATTLE_P256_SIGNED=signed.txt $STACK_OUT/crypto-tests --ignored p256::tests::cases
    python3 stack/crypto/outside.py p256-verify signed.txt
    python3 stack/crypto/outside.py p256-wycheproof ecdsa_secp256r1_sha256_test.json der > w.txt
    python3 stack/crypto/outside.py p256-wycheproof ecdsa_secp256r1_sha256_p1363_test.json p1363 >> w.txt
    RATTLE_P256_WYCHEPROOF=w.txt $STACK_OUT/crypto-tests --ignored wycheproof

(The two Wycheproof files are in `testvectors_v1` of C2SP/wycheproof.) The run for
this change: 48 000 random keys and messages in four seeds (the keys 1, 2, `n - 1`, `n - 2`,
2^255 and others at the edges, and keys with runs of 0 and 255 bytes; messages of 0
to 5 000 bytes): every public key and every signature is **byte for byte what OpenSSL's
deterministic ECDSA gives**, our verifier accepts OpenSSL's signature with a random nonce
of each case and refuses it with a byte added to the message, and OpenSSL verifies every one
of ours and refuses each with a bit of the message changed. Wycheproof's
`ecdsa_secp256r1_sha256_test.json` (484 cases: 174 valid, 310 invalid; bad encodings, `r`
and `s` out of range, special hashes, modular inverse and arithmetic edge cases) and
`ecdsa_secp256r1_sha256_p1363_test.json` (262 cases: 173 valid, 89 invalid) all agree
with the verifier.

### Speed

One `sign` (a 130-byte message, SHA-256 and the nonce included) built with `rustc -O -C codegen-units=1`, on one
core of an AMD EPYC 9B45 on a machine that was busy (load average about 138 on 64 cores, so these are upper
bounds): about 145 microseconds (7 000 a second); `public_key` (one multiplication by `G`) about 130; `verify`
(two multiplications and an inversion mod `n`) about 280 (3 500 a second); reading a key and a DER signature
about a quarter of a microsecond. An earlier run on a quieter machine gave 110 microseconds for `sign`. With
the default of 16 codegen units one build of the crate was 30 percent slower (about 190 microseconds): how the
functions fall into units changes what is inlined. About 5 300 Montgomery products make one signature (64
windows with 4 doublings and an addition each, the table of 15 points, and two inversions of 256 squarings).
OpenSSL does it several times faster with a comb on a precomputed table and special-form reductions; a TLS
server signs once per handshake, so this is enough for now and can be improved later (a fixed-base table for
`G`, which is no secret, would be the first step).

## Next

A specification in AnTT and a proof that this code equals it come later, as the
plan says (`rfcs/0000-https.md`, steps 1 and 10). Until then the word for this
crate is "tested".
