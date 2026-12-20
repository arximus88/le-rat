use super::SocketError;
use crate::{mount, HttpTransport, Socket, Value};
use http::response::Response;
use http::router::Router;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::Mutex;
use std::time::{Duration, Instant};

#[derive(Clone, Debug, PartialEq)]
struct Say {
    text: String,
    n: u32,
}
crate::wire_struct!(Say { text, n });

#[derive(Clone, Debug, PartialEq)]
struct Heard {
    text: String,
    n: u32,
    count: u32,
}
crate::wire_struct!(Heard { text, n, count });

/// How each run of `echo` ended, in order.
static ENDS: Mutex<Vec<String>> = Mutex::new(Vec::new());
/// Held by each test, so that two never read `ENDS` at once.
static ONE: Mutex<()> = Mutex::new(());
/// How many runs of `guarded`'s body there were.
static GUARDED: Mutex<u32> = Mutex::new(0);

crate::socket_fn! {
    /// Answers each `Say` with what it heard and how many so far; `bye`
    /// makes it close first.
    fn echo(socket: Socket<Say, Heard>) {
        let mut count = 0;
        let end = loop {
            match socket.recv() {
                Ok(Some(say)) if say.text == "bye" => break match socket.close() {
                    Ok(()) => "it closed".to_string(),
                    Err(e) => format!("its close failed: {e}"),
                },
                Ok(Some(say)) => {
                    count += 1;
                    if let Err(e) = socket.send(&Heard { text: say.text, n: say.n, count }) {
                        break format!("send failed: {e}");
                    }
                }
                Ok(None) => break "the client closed".to_string(),
                Err(SocketError::Malformed(_)) => break "malformed".to_string(),
                Err(SocketError::Binary) => break "binary".to_string(),
                Err(SocketError::Io(e)) => break format!("io: {e}"),
            }
        };
        ENDS.lock().unwrap().push(end);
    }
}

crate::socket_fn! {
    fn guarded(socket: Socket<Value, Value>) {
        let _ = &socket;
        *GUARDED.lock().unwrap() += 1;
    }
}

/// Serves both functions on a free port while `run` talks to them.
fn with_server(run: impl FnOnce(&HttpTransport, SocketAddr)) {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    ENDS.lock().unwrap().clear();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let server = server::Server::new(listener).unwrap();
    let stopper = server.stopper();
    let guarded = guarded::route().require(|_| Err::<(), _>(Response::text(401, "sign in first")));
    let router = mount(Router::new(), vec![echo::route(), guarded]);
    let serving = std::thread::spawn(move || server.serve(router));
    run(&HttpTransport::new(&format!("http://{address}")), address);
    stopper.stop(Duration::from_secs(5));
    serving.join().unwrap().unwrap();
}

/// How the body ended, once it has.
fn ended() -> String {
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(10) {
        if let Some(end) = ENDS.lock().unwrap().first() {
            return end.clone();
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("the body did not end")
}

fn open(transport: &HttpTransport) -> Socket<Heard, Say> {
    let socket = echo::connect(transport).unwrap();
    socket.stream().set_read_timeout(Some(Duration::from_secs(10))).unwrap();
    socket
}

#[test]
fn three_typed_messages_come_back_in_order() {
    with_server(|transport, _| {
        let mut socket = open(transport);
        let words = ["one", "two", "three"];
        for (n, text) in (1..).zip(words) {
            socket.send(&Say { text: text.into(), n }).unwrap();
        }
        for (n, text) in (1..).zip(words) {
            assert_eq!(socket.recv().unwrap(), Some(Heard { text: text.into(), n, count: n }));
        }
        socket.close().unwrap();
        assert_eq!(socket.recv().unwrap(), None);
        assert_eq!(ended(), "the client closed");
    });
}

#[test]
fn the_server_closing_or_the_client_dropping_closes_both_sides_cleanly() {
    with_server(|transport, _| {
        let mut socket = open(transport);
        socket.send(&Say { text: "bye".into(), n: 0 }).unwrap();
        assert_eq!(socket.recv().unwrap(), None, "the server's close ends the client's socket");
        assert_eq!(ended(), "it closed");
    });
    with_server(|transport, _| {
        let mut socket = open(transport);
        socket.send(&Say { text: "one".into(), n: 1 }).unwrap();
        assert_eq!(socket.recv().unwrap().map(|h| h.count), Some(1));
        drop(socket);
        assert_eq!(ended(), "the client closed", "a dropped socket sends its close");
    });
}

#[test]
fn a_message_of_another_type_or_binary_ends_the_socket_and_is_never_a_message() {
    with_server(|transport, _| {
        let mut socket = super::connect::<Value, Value>(transport, "echo").unwrap();
        socket.stream().set_read_timeout(Some(Duration::from_secs(10))).unwrap();
        socket.send(&Value::String("not a Say".into())).unwrap();
        assert_eq!(socket.recv().unwrap(), None);
        assert_eq!(ended(), "malformed");
    });
    with_server(|transport, address| {
        let _ = transport;
        let mut raw = client::websocket::connect(&format!("ws://{address}/rpc/echo"), &[], &client::Options::default()).unwrap();
        raw.socket.get_ref().set_read_timeout(Some(Duration::from_secs(10))).unwrap();
        raw.socket.send_binary(b"{}").unwrap();
        assert_eq!(raw.socket.recv().unwrap(), None);
        assert_eq!(ended(), "binary");
    });
}

/// Writes `request` on a new connection and reads the status code.
fn status_of(address: SocketAddr, request: &str) -> String {
    let mut stream = TcpStream::connect(address).unwrap();
    stream.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
    stream.write_all(request.as_bytes()).unwrap();
    let mut answer = Vec::new();
    let _ = stream.read_to_end(&mut answer);
    String::from_utf8_lossy(&answer).split(' ').nth(1).unwrap_or("").to_string()
}

const HANDSHAKE: &str = "Host: h\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\
    Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\nConnection: close\r\n";

#[test]
fn a_refused_socket_is_answered_before_any_handshake() {
    with_server(|transport, address| {
        let refused = guarded::connect(transport).err().unwrap();
        assert!(refused.contains("did not switch"), "{refused}");
        let get = |path: &str, extra: &str| status_of(address, &format!("GET {path} HTTP/1.1\r\n{HANDSHAKE}{extra}\r\n"));
        assert_eq!(get("/rpc/guarded", ""), "401");
        assert_eq!(*GUARDED.lock().unwrap(), 0, "the body never ran");
        assert_eq!(get("/rpc/echo", "Origin: http://evil.example\r\n"), "403");
        assert_eq!(get("/rpc/echo", "Sec-Fetch-Site: cross-site\r\n"), "403");
        let plain = status_of(address, "GET /rpc/echo HTTP/1.1\r\nHost: h\r\nConnection: close\r\n\r\n");
        assert_eq!(plain, "400");
        let post = status_of(address, "POST /rpc/echo HTTP/1.1\r\nHost: h\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
        assert_eq!(post, "405");
        assert!(ENDS.lock().unwrap().is_empty());
    });
}
