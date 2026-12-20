# auth

Password hashes and bearer tokens for the Rattle back end, with no I/O. The time, the salts and the keys are arguments, so nothing here reads a clock or a random source. Tracking: [#278](https://github.com/openrattleorg/rattle/issues/278). It uses [`crypto`](../crypto/README.md) for PBKDF2, HMAC-SHA-256 and the constant-time compare, [`session`](../session/README.md) for strict base64url, [`json`](../json/README.md) for the claims and [`http`](../http/README.md) for `Request` and `Response`.

| Module | What it does |
|---|---|
| `password` | `hash(password, salt, RECOMMENDED_ITERATIONS)` gives `$pbkdf2-sha256$i=600000$SALT$HASH`; `verify(password, &stored, max_iterations)` and `needs_rehash(&stored, iterations)` |
| `bearer` | `token(&request)` reads one `Authorization: Bearer` field (RFC 6750); `unauthorized(realm, error)` writes the `401` and its `WWW-Authenticate` challenge |
| `token` | JSON Web Tokens with HS256: `issue(&keys, &claims, now, lifetime)` and `verify(&keys, &jwt, now, &policy)`, with key rotation, `exp`, `nbf` and `aud` |

```rust
// sign up: a 16-byte salt from the OS
let stored = password::hash(form_password, &salt, password::RECOMMENDED_ITERATIONS)?;
// log in
if password::verify(form_password, &stored, 1_000_000)? {
    let keys = Keys::new(&[&key_from_the_os])?;      // 32 bytes or more, newest first
    let jwt = token::issue(&keys, &[("sub", Value::String(user_id))], now, 3600)?;
}
// later requests
match bearer::token(&request).map(|t| token::verify(&keys, t, now, &Policy::new())) {
    Ok(Ok(claims)) => { /* claims.get("sub") */ }
    Ok(Err(_)) => bearer::unauthorized("api", Some(Error::InvalidToken)),
    Err(Refused::Missing) => bearer::unauthorized("api", None),
    Err(Refused::Malformed) => bearer::unauthorized("api", Some(Error::InvalidRequest)),
}
```

## What it is not

- **Not Argon2.** Passwords use PBKDF2-HMAC-SHA-256, which needs only the hash this stack already has. Argon2id is memory-hard and better against GPUs; it needs BLAKE2b and is open work. The stored text names its algorithm, so a second one can be added beside it.
- **HS256 only.** Tokens are signed with a shared key. RS256, ES256 and EdDSA wait for the signatures of `rfcs/0000-https.md`. A token with any other `alg`, with `none`, or with a `crit` header is refused.
- **Tested, not proved.** The tests are in `src/tests.rs` (`stack/test.sh auth`), with the vectors of RFC 7515 (appendix A.1), and hashes from Python's `hashlib`. `stack/controls.py auth` plants a bug in each guard and requires that its test fails. No theorem covers any of it, and nothing checks by machine that the time it takes does not depend on secrets.
