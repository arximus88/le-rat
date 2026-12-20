# ws

The WebSocket protocol ([RFC 6455](https://www.rfc-editor.org/rfc/rfc6455), with its errata) for the Rattle back end, with no I/O: read the client's handshake and answer it, or write a client's and check the answer, read frames in any split, write frames, and keep the closing handshake straight. It owns no socket and no clock: `blocking::Socket` runs a connection over any stream that reads and writes. The [`server`](../server/README.md) crate hands its socket to a handler after a `101`, and the [`client`](../client/README.md) crate opens one with `websocket::connect`. Tracking: [#274](https://github.com/openrattleorg/rattle/issues/274), part of [#69](https://github.com/openrattleorg/rattle/issues/69).

| Module | What it does |
|---|---|
| `handshake` | `accept(&request, &["chat"])` checks every condition of RFC 6455 section 4.2.1 and returns a `Handshake`, or a `Refusal` whose `response()` is the answer to send (400, 405, 426 or 403). `Handshake::response()` is the `101`. A client's side: `Opening::new(nonce, &["chat"])`, `request(host, target, extra)` for the bytes to write, and `check(status, headers)` for the answer, which gives the chosen subprotocol |
| `decode` | `Decoder::new(Role::Server, Limits::new(1 << 20))`, then `feed(bytes)`: it returns how many bytes it used and the next `Event` (a whole `Message`, a `Ping`, a `Pong` or the `Close`). Fragments are put together, and the text is checked as UTF-8 as it arrives |
| `encode` | `Encoder::new()` writes a server's frames (no mask); `Encoder::client(keys)` masks every frame of a client with the next key from `keys`, which the caller takes from a source of entropy (this crate has none). `text(s, last)` and `binary(b, last)` write a whole message or its fragments; `ping`, `pong` and `close` write control frames |
| `connection` | `Connection::server(limits)` or `Connection::client(limits, keys)` joins the two and keeps the closing handshake: `receive`, `answer` (the pong or the close that an event is owed), `fail` (the close frame for a fault of the peer) |
| `close` | `CloseCode`, which can only hold a code that may be on the wire, and `Error`, which says what the peer did wrong and the close code for it |

```rust
let handshake = ws::handshake::accept(&request, &["chat"])?;      // else send `Refusal::response()`
if !handshake.origin_is_one_of(&["https://app.example.com"]) {     // see "Origin" below
    return Ok(ws::handshake::Refusal::Forbidden.response());
}
let reply = handshake.response();                                  // write it, then switch to frames
let mut conn = ws::connection::Connection::server(ws::decode::Limits::new(1 << 20));
// For each read from the socket, until `conn.state()` is `Closed`:
while !input.is_empty() {
    match conn.receive(input) {
        Ok((used, event)) => {
            input = &input[used..];
            if let Some(event) = event {
                if let Some(frame) = conn.answer(&event) { write(frame) }   // pong, or our close
                // hand `Event::Message` to the application
            }
        }
        Err(error) => { if let Some(frame) = conn.fail(error) { write(frame) } break }
    }
}
```

## Origin

A browser does not apply the same-origin policy to a WebSocket, and it sends the user's cookies with the handshake. A script on any page can open a socket to your server as the signed-in user and read what comes back (cross-site WebSocket hijacking). The `Origin` header, which the browser sets and a page cannot forge, is the only way for the server to tell. So `accept` does not decide: it hands `Handshake::origin` to the caller, and the caller must check it (`origin_is_one_of` compares whole origins, never a prefix) before it writes `response()`. No `Origin` means the client is not a browser, and `null` is the origin of sandboxed pages: both are the caller's decision, and neither is "allowed" by `origin_is_one_of`.

## What it refuses

| Handshake (4.2.1) | Answer |
|---|---|
| Not `GET` | 405, `Allow: GET` |
| HTTP/1.0, a body, no or two `Host`, no `websocket` in `Upgrade`, no `upgrade` in `Connection`, no or two `Sec-WebSocket-Key`, a key that is not the canonical base64 of 16 bytes, two `Origin`, a bad `Sec-WebSocket-Protocol` or `Sec-WebSocket-Extensions` list, no or two or a malformed `Sec-WebSocket-Version` | 400 |
| `Sec-WebSocket-Version` other than 13 | 426 with `Sec-WebSocket-Version: 13` (section 4.4), and the `Upgrade` and `Connection` fields that a 426 needs (RFC 9110 sections 15.5.22 and 7.8) |
| An origin the caller does not accept | 403 (`Refusal::Forbidden`, the caller's choice) |

Lists (`Connection`, `Upgrade`, `Sec-WebSocket-Protocol`) may be split over several lines and commas, in any case. The subprotocol is the first of the client's, in its order, that the caller supports; if none, no field and no failure. Extensions are checked for their grammar and never accepted: the answer has no `Sec-WebSocket-Extensions`.

| Frame | Close code |
|---|---|
| A reserved bit or opcode; a client frame not masked or a server frame masked; a length not in its shortest form or with its top bit set; a control frame over 125 bytes or without FIN; a continuation with nothing to continue; a new message inside an unfinished one; a close body of one byte or with a code that may not be on the wire (0 to 999, 1004 to 1006, 1015 and up to 2999, 5000 and up); any byte after a close | 1002 |
| Text, or a close reason, that is not UTF-8, found at the first byte that cannot be valid, across fragment borders | 1007 |
| A frame over `Limits::max_frame`, or a message over `Limits::max_message`, found when the header is read | 1009 |

The decoder never holds more than `max_message` bytes, one control payload (125) and a header (14), whatever the peer sends and however the bytes are split. Control frames may come between the fragments of a message. `CloseCode` holds 1000 to 1003, 1007 to 1014 (the IANA registry adds 1012 to 1014) and 3000 to 4999, so neither side of this crate can write a 1005, a 1006 or a 1015.

The errata of RFC 6455 that matter here are applied: 3150 (the key printed in section 4.1 has pad bits that are not zero; a key has to be canonical base64, so that one is refused), 3432 (the "masked Ping response" of section 5.7 is a Pong), 3433 and 11.3.2 (several `Sec-WebSocket-Extensions` lines are one list), 6997 (a quoted-string parameter value need not be a token) and 3227 (1011 may come from either side). Erratum 7262, still only reported, asks whether a close reason may be anything but UTF-8; it has to be UTF-8 here, as the Autobahn suite (7.5.1) expects.

## The closing handshake

| State | May send | May receive |
|---|---|---|
| `Open` | everything | everything |
| `CloseSent` | nothing | everything, until the peer's close |
| `CloseReceived` | data and our close, no ping or pong | nothing: any byte is an error |
| `Closed` | nothing | nothing: close the TCP connection |

A ping is answered with a pong of the same payload while the state is `Open`. A close is answered with a close that echoes its code, once, and never a second close frame is written, not even after a fault. A server closes the TCP connection as soon as the state is `Closed` (RFC 6455 section 5.5.1).

## Over a socket

```rust
use ws::{blocking::Socket, connection::Connection, decode::{Limits, Message}, handshake::accept};

// In a server handler: answer the handshake and take the socket.
match accept(call.request, &[]) {
    Ok(handshake) => handshake.response().switching(|stream, early| {
        let mut socket = Socket::new(stream, Connection::server(Limits::new(1 << 20)), early);
        while let Ok(Some(Message::Text(text))) = socket.recv() {
            let _ = socket.send_text(&text);
        }
    }),
    Err(_) => Response::text(400, "not a websocket"),
}
```

`recv` gives data messages in order and answers what is owed on the way: a pong for each ping, the close that ends the handshake. It gives `None` once the peer's close is answered. A fault of the peer sends its close frame once and is an `InvalidData` error; a stream that ends before a close is `UnexpectedEof`. `close` sends ours and reads until the peer's, dropping messages that come in between (section 7.1.2). Timeouts are the stream's own: set them on `get_ref()`.

## Not here

- No extension: no `permessage-deflate` (RSV1 is an error), no fragmentation or multiplexing extensions.
- No randomness: a client's handshake nonce and mask keys come from its caller. Keys a payload's author can predict let a hostile page poison a proxy's cache (section 10.3), so take them from a source of entropy.
- No clock: pings on a timer, a peer that never answers our close, and a handshake or read timeout are the caller's. The RFC asks for a TCP close after the closing handshake (section 7.1.1); the caller does it.
- No streaming of a message to the application: a message is held until its last fragment (up to `max_message`). A streaming API would return pieces of a message instead of the whole.
- No HTTP/2 (RFC 8441) and no `wss`: TLS is not in this stack yet. A handshake whose request target is an absolute URI (section 4.2.1 allows it) is already refused as malformed by `http`, which takes only the origin form.
- No proof: these are `.rs` files for now, like the other crates.

## Tests

The tests in `src/tests/` check each claim in the modules' docs. The RFC's own examples (sections 1.3, 4.2.2 and 5.7, with errata 3150 and 3432 applied), the events of a conversation in every split position and a byte at a time, random streams in random splits against the limits, and every code from 0 to 65535 are among them. `autobahn.rs` is the groups of the [Autobahn test suite](https://github.com/crossbario/autobahn-testsuite) that a codec with no socket can answer (1 framing, 2 ping and pong, 3 and 4 reserved bits and opcodes, 5 fragmentation, 6 UTF-8, 7 closing, 9 and 10 limits), run against an echo server made of `Connection`. Groups 8, 12 and 13 are not covered.

```sh
stack/test.sh ws
```
