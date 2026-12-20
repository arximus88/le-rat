# session

Cookies and signed sessions for the Rattle back end, with no I/O: read a `Cookie` field, write a `Set-Cookie` field, and sign a small value so that a browser can carry it. The time and the keys are arguments, so nothing here reads a clock or a random source. Tracking: [#277](https://github.com/openrattleorg/rattle/issues/277). It uses [`http`](../http/README.md) for `Request` and `Response`, [`crypto`](../crypto/README.md) for HMAC-SHA-256 and the constant-time compare, and its end-to-end test runs through [`server`](../server/README.md).

| Module | What it does |
|---|---|
| `cookie` | `Cookies::from_request(&request)` reads every `Cookie` field. `SetCookie::new(name, value).max_age(3600).build()` writes a `Set-Cookie` value, `.add_to(response)` puts it on a response, and `SetCookie::delete(name)` removes a cookie |
| `signed` | `Keys::new(&[new, old])`, then `issue(&keys, "__Host-sid", payload, now, &Policy::new(3600))` makes the cookie and `read(&keys, "__Host-sid", &cookies, now, &policy)` checks it. `sign` and `verify` are the same on a bare value |
| `base64url` | `encode` and `decode`: RFC 4648 section 5 with no padding, and a reader that takes exactly what `encode` writes |

```rust
let keys = Keys::new(&[&key_from_the_os])?;            // 32 bytes or more
let policy = Policy::new(3600);                         // one hour, 30 s of clock leeway
// log in:
let cookie = signed::issue(&keys, "__Host-sid", b"user=42", now, &policy)?;
let response = cookie.add_to(Response::text(200, "welcome"))?;
// later requests:
match signed::read(&keys, "__Host-sid", &Cookies::from_request(&request), now, &policy) {
    Ok(session) => { /* session.payload */ }
    Err(Failure::Expired) => { /* "your session ended, log in again" */ }
    Err(Failure::Absent | Failure::Invalid) => { /* not logged in */ }
}
```

## Standards

Cookies follow [RFC 6265](https://www.rfc-editor.org/rfc/rfc6265) and the server profile of its successor, [`draft-ietf-httpbis-rfc6265bis`](https://datatracker.ietf.org/doc/draft-ietf-httpbis-rfc6265bis/). The IESG approved it as a Proposed Standard in December 2025, and it is RFC-to-be 10025, in the RFC editor's final review; it was not yet published as an RFC when this crate was written (20 December 2026). It obsoletes RFC 6265, so the crate follows the draft where they differ: a quote around a value is part of the value, a name is a token, a name must not be empty, no field may repeat an attribute or a cookie name, the prefixes are matched without regard to case, the limits are 4096 bytes for name and value and 1024 for an attribute value, and a lifetime is at most 400 days. When the RFC appears, check the section numbers named in the code.

## Reading `Cookie`

| Input | Result |
|---|---|
| `a=1; b=2`, `a=1;b=2`, spaces or tabs around names and values | pairs `a`, `b` |
| More than one `Cookie` field | read as one list, in order |
| A name that occurs twice | both are kept, in the order sent: `get` is the first, `all` is each |
| `"x"` with quotes | the value is `"x"`, quotes included |
| No `=`, an empty name, a name that is not a token, a value with a space, comma, backslash, stray quote, control byte or byte over 127, a pair over 4096 bytes | that pair is ignored; the others are read |

Names are case sensitive. The head size is limited by `http` (16 KiB).

## Writing `Set-Cookie`

`SetCookie::new` starts from `Path=/; Secure; HttpOnly; SameSite=Lax` and no `Domain`, which keeps a cookie to the host that set it. Nothing is cleaned up: `build` returns an `Invalid` that says what is wrong, for each of these.

- A name that is not a token, a value that is not cookie octets, a path or a domain that holds a control byte, `;`, a space where it may not be, or anything else that could end the field or start another attribute.
- `__Secure-` without `Secure`, and `__Host-` without `Secure`, with a `Domain`, or with a `Path` other than `/`. The prefixes are matched in any case, as browsers do.
- `SameSite=None` without `Secure`.
- A lifetime is `Max-Age` in seconds, up to 400 days. There are no dates, so no clock format to get wrong.

Turn `Secure` off only for plain-HTTP development, and use a `__Host-` name for a session. A cookie is deleted with `SetCookie::delete(name)` plus the same `path` and `domain` that set it.

## Signed sessions

The value is `base64url(issued || payload) "." base64url(mac)`. `issued` is 8 bytes, big endian, in seconds. The mac is HMAC-SHA-256 over a fixed tag, the length and bytes of the cookie's name, and `issued || payload`, compared with `crypto::ct::eq` (no early exit). The name is signed, so a value copied into another cookie does not verify there.

| Rule | Why |
|---|---|
| `read` says `Absent`, `Expired` or `Invalid`, nothing finer | `Expired` is only told for a value we signed, so it gives a forger nothing; every other reason (format, signature, other name, from the future, twice) is the same answer |
| A value issued more than `leeway` seconds in the future is `Invalid` | A clock a little off is fine, a value from next year is not. Leeway does not stretch `max_age` |
| `Keys::new(&[newest, older, ...])`: the first key signs, all verify, and every key is tried every time | Replace a key without logging everybody out: put the new key first, and drop the old one once `max_age` has passed. `Verified::stale_key` tells you to send a fresh cookie |
| Every key must be 32 bytes or more, and there are at most 8 | Under 32 bytes the mac is weaker than its length (RFC 2104 section 3). `Debug` never shows a key |
| A name sent twice is `Invalid` | A site on a sibling domain can add a second cookie with the same name, perhaps its own valid session. Taking the first or the last would let it choose |
| `base64url` reads one spelling only | The mac is over bytes. A second spelling of the same bytes would be a second text that is "signed" |

### What this does not do

**The content is signed, not encrypted.** Whoever has the cookie can read the payload, and the browser's owner has it. Put an identifier in it, never a secret or anything the user may not see. (Encryption needs an AEAD cipher, which `crypto` does not have yet.)

**A signed cookie can be played back until it expires.** The value is a bearer token: if it is copied (from a stolen device, a log, an extension), the copy works as long as `max_age` allows, and signing it again changes nothing for the copy. So:

- Keep `max_age` short, and send a fresh cookie when `stale_key` says so, or when a value is half its age.
- For a real logout, signing is not enough: the server has to forget the session. Put a random session id in the payload and keep a list of live ids on the server (a table, a cache). Logout deletes the id and sends `SetCookie::delete`, and `read` is followed by a lookup of the id. Without that list, `SetCookie::delete` only asks the browser to drop its copy.
- To end every session at once (a leaked key, a password change for all), remove the key from `Keys`.
- Keep the cookie `Secure` and `HttpOnly` (the defaults), so a script and a plain-HTTP link cannot read it.

The signature stops forgery and change, not theft. A form that changes state still needs a defence against cross-site requests (`SameSite=Lax` is one layer, not all of them).

## Tests and controls

```sh
stack/test.sh session
python3 -B stack/controls.py session
```

Tests cover each rule above, including every single flipped bit of a signed value, and send a session through `server`. Each of 12 controls plants one bug (a lax base64 reader, a dropped check on the name, the leeway, the expiry edge, the rotation, the key length, the compare cut short, the duplicate name, a `;` in a path, the `__Host-` rules, the size edge and the field name) and names the one test that must fail.

Completes the row `server-cookies-sessions` of `FUNCTIONALITY-CHECKLIST.yaml`.
