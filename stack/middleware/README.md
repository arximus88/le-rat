# middleware

Layers around [`server`](../server/README.md) handlers, with CORS and gzip as the first of them. Tracking: [#276](https://github.com/openrattleorg/rattle/issues/276).

## What a middleware is

A function from handler to handler. `server::Handler` is a boxed `Fn(&Call) -> Response`, so a layer takes the handler it wraps and returns a new one. Any `Fn(Handler) -> Handler` is a `Layer`, and a `Stack` is a list of them:

```rust
use middleware::{cors::Config, Stack};

let cors = Config::new().allow_origin("https://app.example.com").allow_method("GET").build()?;
let stack = Stack::new().layer(cors).layer(|inner| my_logger(inner));
let router = stack.router(router);       // the whole router, 404 and 405 too
// or, for one route only:  router.route("GET", "/x", stack.wrap(handler))
server::serve(listener, router)?;
```

**Order.** The first layer added is the outermost: `new().layer(a).layer(b)` runs `a`, then `b`, then the handler, then the rest of `b`, then the rest of `a`. A request meets the layers in the order you wrote them, and the response goes back the other way. Put the layer that must see everything (logging, metrics) first.

**A whole router.** `Stack::router(router)` returns a router with one `fallback` handler: the layers around a dispatcher that does what the server does with a router (404, 405 with `Allow`, `HEAD` as `GET`). So a layer also sees the requests that no route takes, and CORS can answer a preflight, which is an `OPTIONS` request that no route has. The answers are the bare router's, byte for byte (tested). One difference: a request with a body that no route takes now has its body read before the 404, since the layers have to run.

`http` got one new function for this, `Router::fallback(handler)`: the handler for every request that no route takes. A route pattern cannot match every method and path, so there was no other way for a layer to see a 404. `server` is not changed.

**A panic** in a handler skips the way back of every layer: the server answers 500 and closes the connection, as it does without layers. So that 500 has no CORS headers, and a logging layer that wants it must catch the panic itself, as `metrics::Instrument::wrap` does.

**Logging and metrics.** `stack/log` and `stack/metrics` fit as ordinary layers: `|inner| instrument.wrap("/users/:id", inner)` is a `Layer`. The metrics wrapper needs the route's pattern, so put it on the route (`stack.wrap(instrument.wrap(pattern, handler))`), and the layers that need no pattern on the stack.

## CORS

The server's side of the [Fetch standard's CORS protocol](https://fetch.spec.whatwg.org/#http-cors-protocol). It tells a browser which pages may read an answer. It is not access control: the request is handled whatever its origin, so use CSRF protection and authentication for what must not happen. Use the layer with `Stack::router`.

| Rule | |
|---|---|
| Nothing is allowed until it is listed | A `Config` with no origin allows none; no method and no header beyond those listed |
| An origin is compared as a whole | Byte for byte against the listed ones, never by prefix, suffix or substring. Listed origins must be in the form a browser sends (`https://app.example.com`, lowercase, no path, no default port) or `build` refuses them |
| `null` | Only when listed (`allow_origin("null")`). It is the origin of sandboxed frames and local files, which anyone can make, so list it only with a reason |
| `*` | `allow_any_origin()`: every answer gets `*`, except one to a request with two `Origin` headers, which has `Vary: Origin` so a cache never serves it to others. With `allow_credentials()` `build` refuses it, and `*` as a method or header name too |
| Listed origin | The answer names that origin, never `*`, and has `Vary: Origin`: on every answer, also when the request had no `Origin`, so a cache never serves one origin's answer to another |
| Preflight | `OPTIONS` with `Origin` and `Access-Control-Request-Method` is answered by the layer, never by the handler: 204 with `Allow-Origin`, `Allow-Methods`, `Allow-Headers`, `Max-Age`, `Allow-Credentials` when origin, method (exact case) and every requested header (any case) are listed; 403 otherwise. `Vary` names all three request headers |
| Other `OPTIONS` | Go to the handler |
| Two `Origin` headers | Allow nothing, also with `allow_any_origin()`: no `Access-Control-*` header, and a preflight gets 403 |
| A handler's own `Access-Control-*` headers | Removed: the layer is the only authority |

## A time limit for a handler: left out

A handler cannot be stopped from outside: Rust has no way to cancel a thread, and `stack/` uses no `unsafe`. What exists is in `server`: a read or write that makes no progress for `TIMEOUT` (10 s) ends the connection, 256 connections at most, 1 MiB per body. None of it limits the time a handler takes, and `TIMEOUT` is per operation, so a client that sends a byte every 9 s is not cut.

What a layer could do is run the handler on its own thread, answer 503 when it takes too long, let the thread go on, and refuse requests (503) while N such threads are still running. That is not better than nothing, for these reasons:

- The work is not stopped. A thread that loops or waits for a lock keeps its CPU and its locks for good, so the limit protects the client's patience and nothing else.
- The 503 can be a lie. A `POST` that was cut off still commits later; a client that retries after the 503 does it twice.
- N stuck requests make every request fail, which is the outage that 256 stuck connections cause now. Only the status changes.
- Every request pays for a thread and a copy of its body, and a streamed body is read after the handler returned, so it is outside the limit anyway.

So the layer would be a promise that it cannot keep. Do this instead: give each outgoing call its own deadline (`client` has one), keep handlers short, and let `Stopper::stop` end a server that is stuck. A cooperative `Deadline` that a handler checks would be honest, and belongs with the I/O that it limits.

## Tests

```sh
stack/test.sh http middleware
```

Each rule has a test, run on a layer called directly, on whole routers over an in-memory stream, and on the stack over a real loopback socket.

## gzip

`compress::Gzip` compresses whole bodies with gzip, written by [`stack/compress`](../compress/README.md):

```rust
let stack = Stack::new().layer(Gzip::new()).layer(cors);   // min_size(n) to change the 256-byte floor
```

A body is compressed when it is not streamed, has 256 bytes or more, is text, JSON, JavaScript, XML, SVG or WebAssembly, has no `Content-Encoding` or `Content-Range`, the request's `Accept-Encoding` gives `gzip` (or `x-gzip`, or `*`) a weight above 0, and the result is shorter. Those responses get `Vary: Accept-Encoding` whether compressed or not, so a cache keeps the two apart, and a strong `ETag` becomes weak when the bytes change. Streamed bodies pass as they are. Tests: `src/compress/tests.rs`.
