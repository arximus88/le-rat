# http

HTTP/1.1 for the Rattle back end, with no I/O: read a request head from bytes, write a response to bytes, and route a method and path to a handler. The [`server`](../server/README.md) crate owns the socket and calls this one. Tracking: [#69](https://github.com/openrattleorg/rattle/issues/69).

| Module | What it does |
|---|---|
| `request` | `parse(bytes)` returns the request and how many bytes it used, or tells you to read more. A malformed, oversized or ambiguous head is refused |
| `response` | `Response::text(200, "hi").header(..)?.to_bytes()`. A header that could split the response is refused, and `Content-Length` is always the real one |
| `chunked` | `Decoder::new(Limits::new(max_body))`, then `feed(bytes)` until `is_done`: a chunked body (RFC 9112 section 7.1) decoded, however the bytes are split. `feed` returns how many bytes it took, so what follows the body is left alone. Trailers are read and dropped |
| `router` | `Router::new().route("GET", "/users/:id", h)`. `find` returns the handler and its parameters, `NotAllowed` with the methods that path allows, or `NotFound`. `fallback(h)` takes what no route takes, so a layer around the whole router sees a 404 and a 405 (`middleware`) |

`Request::framing` says where a body ends: `Framing::Length(n)` or `Framing::Chunked`. `Transfer-Encoding` counts only as a single `chunked` in HTTP/1.1 with no `Content-Length`.

`Response::streaming(status, pieces)` is a body in pieces (an iterator of `io::Result<Vec<u8>>`), never held whole: its head has `Transfer-Encoding: chunked` and no length, or neither after `until_close` (HTTP/1.0). `chunk` and `LAST_CHUNK` write the chunks. A caller may not set `Content-Length` or `Transfer-Encoding` itself.

`Response::streaming_sized(status, length, pieces)` is the same for a body of known length, such as a file: the head has `Content-Length: length` (also for `HEAD` and HTTP/1.0), no chunks, and `server` cuts the connection if the pieces do not add up to `length`. `reason` knows 206, 412 and 416.

`Response::with_headers(headers)` replaces every header, refusing what `header` refuses, and keeps the rest: status, body or pieces, framing (chunks, a promised length, `until_close`) and a `101`'s takeover. It is for a layer that must remove a header, such as CORS dropping a handler's `Access-Control-*`.

`Request::wants_close` says whether a request ends its connection (`Connection: close`, or HTTP/1.0). `Request::expects_continue` says whether an HTTP/1.1 client waits for `100 Continue` before it sends the body (`Expect: 100-continue`, in any case and list item; ignored in HTTP/1.0, RFC 9110 section 10.1.1). 1xx, 204 and 304 answers and `to_head_bytes` (for `HEAD`) carry no body, and 204 and 304 no `Content-Length`. `Response::switching(then)` marks a `101` whose connection is taken over by `then` once the head is written (the server does it); any other status keeps no takeover, and `take_over` gives it once.

`parse` also refuses what RFC 9112 section 3.2 says a server must answer with 400: an HTTP/1.1 request with no `Host` field, any request with two, and any request whose `Host` value is not a host with an optional port. The value may be empty. A name is letters, digits and `- . _ ~`; an IP-literal is hex digits, `:` and `.` in brackets. That is stricter than RFC 3986 (no percent escapes, no sub-delimiters, no IPvFuture) and the grammar keeps to the same rule. A target in absolute form (`GET http://a/b`) or `*` is still refused whole, so `Host` is never overridden by a target.

Limits: a head up to 16 KiB and 100 headers. A chunked body: size lines up to 1 KiB each, and 16 KiB in all beyond 16 bytes a chunk and two for each byte of data; trailers up to 8 KiB and 32 fields. A `Content-Length` beside `Transfer-Encoding`, `Transfer-Encoding` in HTTP/1.0, `chunked` twice or not last, and two different `Content-Length`s are refused (400); another coding is refused (501), so a proxy in front of us can never disagree with us about where a body ends.

The parser is held to the proved grammar of a request head in [`rattle/examples/http`](../../rattle/examples/http/README.md) by one list, [`heads.txt`](heads.txt): for each head, whether the grammar reads it and whether the parser does. The tests check the parser's column, AnTT proves the grammar's (`Cases.antt`, written by `heads.py --write`). The parser may refuse more than the grammar, never less. After adding a head, run both sides:

```sh
stack/test.sh http
python3 stack/http/heads.py --write    # then: antt check examples/http/grammar/src, from rattle/
```
