# serverless

Runs a stack app as an AWS Lambda function, behind a Lambda function URL or an API Gateway HTTP API. You keep the `Router<Handler>` you pass to `server::serve` and hand it to `serverless::run`, which serves it at the runtime API that Lambda names in `AWS_LAMBDA_RUNTIME_API`. Tracking: [#287](https://github.com/openrattleorg/rattle/issues/287).

```rust
fn main() {
    let router = build_router(); // your app's Router<Handler>
    if std::env::var_os("AWS_LAMBDA_RUNTIME_API").is_some() {
        serverless::run(&router).expect("the runtime API failed");
    } else {
        server::serve(std::net::TcpListener::bind("0.0.0.0:8080").unwrap(), router).unwrap();
    }
}
```

Build the binary for Linux, name it `bootstrap`, zip it and deploy it with the `provided.al2023` runtime. There is no TLS, because Lambda talks to the function over its own local runtime API.

Each event is written as an HTTP/1.1 request, answered by `server::handle` in memory, and read back. Routing, 404 and 405, the body limit, `HEAD`, and 500 for a handler that panics all work exactly as they do behind a socket.

| What it keeps | Why |
|---|---|
| A method, path, query, header or cookie that could end its line is refused, and the app never sees it | A crafted event cannot add a header such as `X-Admin` |
| The client's `Content-Length`, `Transfer-Encoding` and `Connection` are dropped | The body's real length is the only one |
| A body that is not UTF-8 goes back base64 encoded | Lambda's answer is JSON text |
| Each `Set-Cookie` goes back on its own in `cookies` | A comma in `Expires` would split joined cookies wrongly |
| A request id that could change the runtime URL gets nothing posted | The id is part of the path we post to |
| A bad event is posted to the invocation's `error` path, and the loop goes on | One bad event never stops the function |

Cloudflare Workers run wasm, not a native binary. A stack app can run there once the wasm build in [`ui-web`](../ui-web/README.md) can host it.

```sh
stack/test.sh serverless
```
