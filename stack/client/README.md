# client

An HTTP/1.1 client for the Rattle back end, on `std::net`: it connects, writes one request and reads the answer. Every decision lives in pure modules with no I/O (`url`, `request`, `response`), so they can be proved; what remains in `lib.rs` is a small amount of trusted I/O. Tracking: [#280](https://github.com/openrattleorg/rattle/issues/280).

**There is no TLS yet ([#271](https://github.com/openrattleorg/rattle/issues/271)).** Only `http://` URLs work, so use it for services on a private network, never across the internet. An `https://` URL is refused, not downgraded.

```rust
use client::{request::Request, send, Options};

let request = Request::new("POST", "http://10.0.0.5:8080/notes")?
    .header("Content-Type", "application/json")?
    .body(br#"{"text":"hi"}"#);
let answer = send(&request, &Options::default())?;
println!("{} {}", answer.status, String::from_utf8_lossy(&answer.body));
```

| Part | What it does |
|---|---|
| `Url::parse` | `http://` only. A host name, an IPv4 address or `[IPv6]`, and a port (default 80). `user@host` is refused, the fragment is dropped, an empty path becomes `/` |
| `Request` | `new(method, url)` takes `GET`, `HEAD`, `POST` or any other token. `header` and `body` add your own fields and body. `Host`, `Content-Length`, `Transfer-Encoding` and `Connection` are written by the client and refused if you set them; a method, name or value that could split the request is refused when you give it |
| `send` | One request for each connection, always `Connection: close`. Skips up to 8 `1xx` answers and returns the final one. A 4xx or 5xx is an answer, not an error, also when it comes before the server has read the whole body |
| `open` | Like `send`, but gives the head once it is read and a `Body` to read as it arrives (a stream of events). Connecting, writing and the head share the timeout; then each read waits at most the timeout, so a stream lasts while data keeps coming. A body with a length ends there, and a close before it is an `UnexpectedEof` error; a chunked answer is refused |
| `websocket::connect` | Opens a WebSocket to a `ws://` (or `http://`) URL; `wss://` is refused. The handshake shares the timeout; an answer that is not the server's `101` for our own key is `Malformed`. Gives a `ws::blocking::Socket` and the subprotocol chosen. The key and each frame's mask come from a `RandomState` keyed by the system, new for each connection. Messages are limited to `max_body` |
| `Error` | `BadUrl`, `BadRequest`, `Connect` (no host or no connection), `Timeout`, `Io` (the connection failed later), `Malformed` (not an answer, or cut short) and `TooLarge` |

The body ends where RFC 9112 section 6.3 says: none for HEAD, 204 and 304; chunked (decoded by `http::chunked`, the decoder the server uses: sizes checked for overflow, extensions ignored, trailers read and dropped, a bare LF refused); `Content-Length`; otherwise when the server closes. A `Content-Length` beside `Transfer-Encoding`, two different ones and any transfer coding but plain `chunked` are refused. A body that ends before its length is an error, never a short answer.

`Options` (every field can be changed): `timeout` 30 s for the whole exchange, so a server that sends a byte now and then cannot hold the caller; `max_head` 16 KiB (also the limit of a chunk size line and of the trailer section); `max_headers` 100 (also the most trailer fields); `max_body` 10 MiB. One limit is not an option: size lines may add up to at most 16 KiB beyond 16 bytes a chunk and two for each byte of data, so a body of one byte chunks in long lines is refused as too large (`http::chunked::MAX_EXCESS`). A refused body may have cost up to one read buffer (8 KiB) more than `max_body` from the socket.

Redirects are not followed: the 3xx answer is returned, because a client that follows blindly can be sent to a place (another host, an internal address) the caller never named.

Not here yet: TLS (so no `wss://`), a pool of connections, a request body that streams, `Expect: 100-continue`, proxies. Looking up a host name has no deadline (`std` cannot bound it); an address needs none.

```sh
stack/test.sh client
```
