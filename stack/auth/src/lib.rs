//! `auth`: password hashes and bearer tokens for the Rattle back end. See
//! issue #278.
//!
//! Owns: storing and checking a password, reading the `Authorization:
//! Bearer` field, the `401` answer with its `WWW-Authenticate` challenge,
//! and signed tokens (JSON Web Tokens, HS256 only).
//! Never absorbs: the clock, the random source, the storage of keys and
//! hashes, and who a user is. The time (`now`, in seconds since 1970), the
//! salt and the keys come in as arguments, so everything here is pure and
//! can be proved. Salts and keys must come from a random source (the OS);
//! this stack has none yet.
//!
//! The properties it keeps, tested in `tests.rs`:
//!
//! - `password`: a stored hash is the text
//!   `$pbkdf2-sha256$i=ITERATIONS$SALT$HASH`, with salt and hash in
//!   unpadded base64url, and HASH is 32 bytes of PBKDF2-HMAC-SHA-256
//!   (RFC 8018). `hash` refuses fewer than `MIN_ITERATIONS`, a salt shorter
//!   than 16 bytes and a password longer than 4096 bytes. `verify` compares
//!   with `crypto::ct::eq`, refuses a stored text that is not exactly what
//!   `hash` writes (it is not a password that did not match: it is a broken
//!   store), and refuses more than the caller's `max_iterations`, so a
//!   stored text cannot make one check cost what it likes. `needs_rehash`
//!   says when a hash was made with fewer iterations than the caller now
//!   wants.
//! - `bearer`: the `Authorization` field read as RFC 6750 section 2.1 says:
//!   the scheme `Bearer` in any case, one or more spaces, then a `b64token`.
//!   No field is `Missing`; two fields, another scheme or a token with any
//!   other character is `Malformed`, never a token. `unauthorized` writes
//!   the `401` with `WWW-Authenticate: Bearer realm="..."` and the error
//!   code of section 3.1, and refuses a realm that could end the quoted
//!   string.
//! - `token`: `issue` signs a set of claims as a JWT (RFC 7519) with HS256
//!   (RFC 7515, HMAC-SHA-256) under the first key, and adds `iat` and
//!   `exp`; it refuses claims that would make a token longer than
//!   `MAX_TOKEN`, so every token it gives is one `verify` reads. `verify` takes any of the keys (rotation), checks the
//!   signature before it reads any claim, takes only `"alg":"HS256"`
//!   (never `none`, never another algorithm, never a `crit` header), reads
//!   the parts with the strict base64url of `session`, and then checks
//!   `exp` and `nbf` against `now` with the policy's leeway and `aud` when
//!   the caller names one. `Expired` is told only for a token whose
//!   signature is good; anything else wrong is `Invalid`.

pub mod bearer;
pub mod password;
pub mod token;

#[cfg(test)]
mod tests;
