# postgres

A blocking PostgreSQL client for the Rattle back end, on `std::net`. It connects, signs in with SCRAM-SHA-256, runs statements through the extended query protocol and ends the session in order. Every decision lives in pure modules with no I/O (`message`, `frontend`, `scram`, `login`, `exchange`, `row`, `param`), so they can be proved; what remains in `lib.rs` is a small amount of trusted I/O (the socket, the deadlines, `/dev/urandom`). Tracking: [#282](https://github.com/openrattleorg/rattle/issues/282).

**There is no TLS yet ([#271](https://github.com/openrattleorg/rattle/issues/271)).** Everything, the password proof included, crosses the network readable, so use it on a private network, never across the internet. Because of that, a server that asks for a clear-text or an MD5 password is refused with an error that says why, and the password is never sent.

```rust
use postgres::{Config, Connection, Options};

let config = Config::new("10.0.0.7", 5432, "app").password(&secret).database("shop");
let mut db = Connection::connect(&config, &Options::default())?;

// Values go beside the SQL, never into it.
let rows = db.query("SELECT id, name FROM users WHERE name = $1 AND age > $2::int", &[&name, &18])?;
for row in &rows {
    println!("{:?} {:?}", row.get_i64(0)?, row.get_text(1)?);   // None is SQL NULL
}

let mut tx = db.transaction()?;          // dropped without commit: ROLLBACK
tx.execute("UPDATE accounts SET balance = balance - $1 WHERE id = $2", &[&50, &1])?;
tx.execute("UPDATE accounts SET balance = balance + $1 WHERE id = $2", &[&50, &2])?;
tx.commit()?;
db.close()?;
```

| Part | What it does |
|---|---|
| `Connection::connect` | Start-up (protocol 3.0, `client_encoding=UTF8`), then sign in. One deadline, `connect_timeout`, covers connecting and signing in |
| `query`, `execute` | `Parse`, `Bind`, `Describe`, `Execute`, `Sync` in one write. The SQL is one statement with `$1`, `$2`, ...; the values are sent in `Bind`, each with its own length, in text format. There is no function that builds SQL from values, and a NUL byte in the SQL is refused. `execute` returns the count from the command tag |
| `ToParam` | Strings, `bool`, the integer types, `&T` and `Option<T>` (`None` is NULL). A bare NULL has no type for the server to guess: write `$1::int` |
| `Rows`, `Row` | Columns (name and type OID), rows, the command tag. `Row::get` gives `Option<&[u8]>` (`None` is NULL), `get_text`, `get_i32`, `get_i64` and `get_bool` read it and say `BadValue` when it does not fit |
| `transaction` | `BEGIN`, and a guard that `ROLLBACK`s when dropped. `commit` says `RolledBack` when the transaction had failed and the server rolled it back instead. One inside another is refused |
| `close` | `Terminate`; a dropped connection sends it too |
| `Error` | `Connect`, `Timeout`, `Io`, `Protocol`, `TooLarge`, `Unsupported`, `Auth`, `Server` (with the SQLSTATE, message, detail, hint and position), `BadRequest`, `NoColumn`, `BadValue`, `RolledBack`, `Unusable` |

## Signing in

SCRAM-SHA-256 as in RFC 5802 with the details of RFC 7677 and the PostgreSQL docs ("SCRAM-SHA-256 Authentication"). The nonce comes from `Options::nonce`, which is `/dev/urandom` by default (so Unix only) and which a test can replace. PBKDF2 is built on `crypto::hmac_sha256`. The client checks that:

- the server's nonce begins with ours and adds to it;
- the iteration count is at most `Options::max_iterations` (default 600,000; PostgreSQL uses 4,096), before any hashing is done, so a server cannot keep us busy;
- the server's signature is right, compared in constant time. After SCRAM has started, `AuthenticationOk` counts only once that has happened: a server that says "ok" without proving it knows the password is an error.

Not done: SASLprep (RFC 4013/7613). The password is used as its UTF-8 bytes. For an ASCII password that is identical. For one with characters that SASLprep would change (such as a no-break space or a compatibility form), the proof differs from the server's and sign-in fails with `28P01`; it never succeeds wrongly. The user name is sent empty in the SCRAM message, as libpq does: PostgreSQL takes it from the start-up message. Channel binding (`SCRAM-SHA-256-PLUS`) needs TLS.

## After an error

- A server error (`Error::Server`) is read on to `ReadyForQuery`, so the connection is in a known state and can carry on. A failed transaction stays failed (`tx_status()` says `Failed`) until it is rolled back.
- A fatal server error (`FATAL`, `PANIC`: for example the administrator ended the session), a broken or cut-off read, a timeout, a message that is not the protocol, a result over its limit and a COPY all make the connection **unusable**: every later call says `Error::Unusable` and sends nothing, and the socket is shut down. A late answer to a statement that timed out can never be taken for the answer to the next.
- A call that our own checks refuse (`BadRequest`, a NUL in the SQL) sends nothing and changes nothing.

## Limits and deadlines

`Options`: `connect_timeout` 10 s; `timeout` 30 s for one statement (writing it and reading the whole answer, one deadline, so a server that sends a byte now and then cannot hold the caller); `max_message` 16 MiB, checked as soon as the five header bytes of a message are in, before anything is buffered; `max_rows` 1,000,000; `max_result_bytes` 64 MiB; `max_iterations` 600,000. Every count and length inside a message is checked against the bytes that are left before anything is allocated, and the decoder never panics, whatever a server sends. It takes bytes in any split.

Looking up a host name has no deadline (`std` cannot bound it); an address needs none.

## Not here yet

TLS, a pool of connections, COPY (refused, and the connection becomes unusable), notifications (`LISTEN`/`NOTIFY` messages are ignored safely, never delivered), binary formats, cancelling a statement, prepared statements that live beyond one call, `Parse` with parameter types, sending several statements in one call, float, bytea, date and array conversions, the other authentication methods (Kerberos, GSS, SSPI, clear-text, MD5).

```sh
stack/test.sh postgres
```

The tests run a scripted fake server over loopback for the order of messages and for servers that misbehave. They also use the example of RFC 7677. Real runs against an official `postgres` image are done by hand for now (see the PR).
