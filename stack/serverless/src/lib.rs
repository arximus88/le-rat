//! `serverless`: runs a stack app as a serverless function. See issue #287.
//!
//! Owns: the AWS Lambda runtime loop (`run`, `serve`) and the conversion
//! between an HTTP event (a Lambda function URL or an API Gateway HTTP API,
//! payload version 2.0) and the app's own `Router<Handler>`. The same router
//! that `server::serve` puts on a socket answers here unchanged: `invoke`
//! writes the event as an HTTP/1.1 request, lets `server::handle` answer it
//! in memory, and reads the answer back with `client::receive`. So routing,
//! 404 and 405, the body limit, `HEAD` and a handler that panics (500) behave
//! exactly as they do behind a socket.
//!
//! The properties it keeps, tested in `tests.rs`: a method, path, query,
//! header or cookie that could end its line or smuggle a second field is
//! refused as a bad event, and the app never sees it; the client's own
//! `Content-Length`, `Transfer-Encoding` and `Connection` are dropped, the
//! body's real length is sent; a body that is not UTF-8 goes back base64
//! encoded; each `Set-Cookie` goes back on its own in `cookies`, never joined;
//! a request id that could change the runtime URL is refused, and nothing is
//! posted for it; a bad event is reported on the invocation's `error` path,
//! and the loop goes on with the next one.
//!
//! Cloudflare Workers run wasm, not a native binary, so they are not this
//! crate's: a stack app goes there once `ui-web`'s wasm build can host it.
//!
//! Like `ui`, these files are Rattle's Rust dialect (`.rs`), so rustc builds
//! them today; contracts come when a file is renamed to `.rt`.

mod base64;
mod event;
mod runtime;

pub use event::{invoke, BadEvent};
pub use runtime::{run, serve, Error};

#[cfg(test)]
mod tests;
