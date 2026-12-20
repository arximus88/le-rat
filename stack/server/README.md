# server

The I/O half of the Rattle back end: a `std::net` server that reads requests from a connection, routes each one with [`http`](../http/README.md), calls your handler and writes the answer. Every decision lives in the pure `http` crate. What remains here is a small amount of trusted I/O. Tracking: [#69](https://github.com/openrattleorg/rattle/issues/69).

```rust
use http::{response::Response, router::Router};
use server::{serve, Call, Handler};

let router = Router::new().route("GET", "/hello/:name", Box::new(|call: &Call| {
    Response::text(200, &format!("hello, {}", call.param("name").unwrap()))
}) as Handler);
serve(std::net::TcpListener::bind("127.0.0.1:8080")?, router)?;
```

A handler gets a `Call`: the parsed `request`, the route's decoded `params`, the whole `body`, and `peer`, the client's address (`None` through `handle` on a stream that is not a socket). Behind a proxy `peer` is the proxy; read the client from a header the proxy sets only when you trust it.

| Case | Answer |
|---|---|
| Malformed head (this includes an HTTP/1.1 request with no `Host`, with two, or with an invalid one) / head over 16 KiB / a coding other than `chunked` / HTTP 2+ | 400 / 431 / 501 / 505, and the handler never runs |
| Malformed chunked body / chunk lines or trailers too long / `Content-Length` and `Transfer-Encoding` together | 400 / 431 / 400 |
| Body over 1 MiB | 413, sent before the body is read (a chunked body, as soon as its sizes pass the limit) |
| Unknown path / known path, other method | 404 / 405 with `Allow` |
| Handler panics | 500, and the server keeps serving |
| More than 256 connections open that are not switched (see "Switching protocols") | 503 straight away |
| Client that takes over 10 s to send one request (from its first byte), or to take one response (or one piece of a streamed one), however slowly it keeps going; or idle for 10 s between requests | Connection closed |
| `Expect: 100-continue` (HTTP/1.1) with a body | `100 Continue` before the body is read, unless the request gets its final answer at once (413, 404, 405) or some of the body has come already (RFC 9110 section 10.1.1) |
| `HEAD` | Answered as `GET`, without the body |
| Handler returns `Response::streaming(..)` | Pieces written as they come: chunked for HTTP/1.1, until the connection closes for HTTP/1.0, nothing for `HEAD`, 204 and 304. If a piece fails, no end is written and the connection closes |
| Handler returns `Response::streaming_sized(.., length, ..)` | Pieces written as they are, with `Content-Length`. Pieces that end short of `length`, or would pass it, cut the body and close the connection, so the client sees a short body, never a wrong one that looks whole |

An HTTP/1.1 connection is kept for up to 100 requests, and pipelined requests are answered in order. It is closed, with `Connection: close` in the last answer, after `Connection: close` (in any case, in any field, among other items), after any HTTP/1.0 request, after a streamed answer whose body ends with the connection (`Response::until_close`, which rpc's downloads and event streams use), after a refused request, after a 404 or 405 for a request that has a body, after a panic, and after the 100th request. A body (chunked ones too, decoded, trailers dropped) is always read in full before the handler runs, so none of it can be taken for the next request. The next request is read only after a streamed answer is written.

## Switching protocols

A handler that answers `101` with `Response::switching(then)` (a WebSocket handshake, say) gets the socket: the server writes the head, then calls `then(stream, early)` on the connection's thread, where `early` are the bytes the client sent after its request. The connection is closed when `then` returns, and a panic in it is caught. The read timeout is taken off (the new protocol keeps its own), the write timeout stays. A switch is refused, with `Connection: close`, when it cannot be served: `501` from `handle` (no socket to give), `503` when the connection is closing anyway (`Connection: close`, HTTP/1.0, the 100th request, a stop) or for `HEAD`. A switched connection does not count in the 256 of `MAX_CONNECTIONS`, which are for requests: it counts in `MAX_UPGRADED` (256), and past that a switch is refused with a `503`. A stop cuts switched connections at its deadline, like any other.

## Stopping cleanly

```rust
let server = server::Server::new(listener)?;
let stopper = server.stopper();          // Clone, Send, Sync: hand it to any thread
std::thread::spawn(move || {
    // when your program decides to stop:
    let report = stopper.stop(std::time::Duration::from_secs(10));
    eprintln!("{} connection(s) cut off", report.cut_off);
});
server.serve(router)?;                   // returns once the stop is done
```

`serve(listener, router)` is the same server that nobody can stop.

| At the stop | What happens |
|---|---|
| New connection | Refused: the listener is closed, the system turns it away |
| Connection waiting for a request | Closed within 50 ms (it checks the flag; waking a blocked read from another thread does not work on Windows) |
| Request being read or answered | Finished; the answer says `Connection: close`. Requests pipelined behind it are not started |
| Still open at the deadline | Cut off, and counted in `Report::cut_off`. A handler may keep running; exit the program after `serve` returns |

`accept` is woken by a connection to the listener's own address, so there is no busy waiting. For a listener on `0.0.0.0` or `::` that is loopback; if nothing can connect there, `Report::woken` is false and the loop ends at the next connection from anyone. A full connection limit does not block it. A request still in transit at the very moment of the stop may be dropped.

SIGTERM doesn't stop it yet: std can't catch a signal, and `stack/` allows neither `unsafe` nor crates. So your program decides when to call `stop`, and one that can catch signals calls it from there.

## HTTPS

There is no TLS here yet ([the plan](../../rfcs/0000-https.md), [#271](https://github.com/openrattleorg/rattle/issues/271)). Until there is, put a reverse proxy in front that ends TLS: Caddy, nginx, or the load balancer of your cloud provider.

- **Bind to an address that only the proxy can reach**: `127.0.0.1`, or a private network. Never a public address. Whoever reaches this server directly sends passwords and cookies in the clear.
- **Let the proxy redirect `http://` to `https://`, and turn on HSTS there** (`Strict-Transport-Security`), so that a browser doesn't try plain HTTP again.
- **The peer's address is the proxy's.** A client can send `X-Forwarded-For` too, so believe such a header only if your proxy overwrites it.
- **Don't write TLS, key exchange or signatures in an app.**

With [Caddy](https://github.com/caddyserver/caddy), which gets and renews the certificate by itself, the whole configuration is:

```
app.example.com {
	header Strict-Transport-Security "max-age=31536000"
	reverse_proxy 127.0.0.1:8080
}
```

## Tests

Each case in the table above has a test, run over an in-memory pipe (a byte at a time and all at once) and over a real loopback socket.

```sh
stack/test.sh server
```
