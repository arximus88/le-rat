//! Shared state: set up once, read by every call, beside other routes.

use crate::{mount, mount_with, HttpTransport, State, Transport};
use http::response::Response;
use http::router::Router;
use server::Handler;
use std::net::TcpListener;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

/// What a real app would open once: here it counts its uses.
struct Pool {
    name: String,
    used: AtomicUsize,
}

static OPENED: AtomicUsize = AtomicUsize::new(0);

impl Pool {
    fn open(name: &str) -> Pool {
        OPENED.fetch_add(1, Ordering::SeqCst);
        Pool { name: name.to_string(), used: AtomicUsize::new(0) }
    }
}

crate::server_fn! {
    fn use_pool(cx: &mut Context) -> Result<(String, u64), String> {
        let pool = cx.state::<Pool>().ok_or("no pool")?;
        let n = pool.used.fetch_add(1, Ordering::SeqCst) + 1;
        Ok((pool.name.clone(), n as u64))
    }
}

crate::server_fn! {
    fn read_limit(cx: &mut Context) -> Result<u64, String> {
        cx.state::<u64>().copied().ok_or_else(|| "no limit".to_string())
    }
}

/// Serves `router` while `run` calls it.
fn serving(router: Router<Handler>, run: impl FnOnce(&HttpTransport, std::net::SocketAddr)) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let server = server::Server::new(listener).unwrap();
    let stopper = server.stopper();
    let serving = std::thread::spawn(move || server.serve(router));
    run(&HttpTransport::new(&format!("http://{address}")), address);
    stopper.stop(Duration::from_secs(5));
    serving.join().unwrap().unwrap();
}

fn health(address: std::net::SocketAddr) -> String {
    use std::io::{Read, Write};
    let mut stream = std::net::TcpStream::connect(address).unwrap();
    stream.write_all(b"GET /health HTTP/1.1\r\nHost: h\r\nConnection: close\r\n\r\n").unwrap();
    let mut out = String::new();
    stream.read_to_string(&mut out).unwrap();
    out
}

#[test]
fn a_function_beside_a_custom_route_reads_state_set_up_once() {
    let custom = Router::new().route("GET", "/health", Box::new(|_: &server::Call| Response::text(200, "fine")) as Handler);
    let state = State::new().with(Pool::open("main")).with(7u64);
    let router = mount_with(custom, vec![use_pool::route(), read_limit::route()], state);
    serving(router, |t, address| {
        let t: &dyn Transport = t;
        // Every call sees the one pool, opened once, and its uses add up.
        for n in 1..=3 {
            assert_eq!(use_pool::call(t), Ok(("main".to_string(), n)));
        }
        assert_eq!(read_limit::call(t), Ok(7));
        assert_eq!(OPENED.load(Ordering::SeqCst), 1);
        // The custom route answers beside the functions.
        let out = health(address);
        assert!(out.starts_with("HTTP/1.1 200") && out.ends_with("fine"), "{out}");
    });
    // Mounted without state, a function finds none, as its own error.
    serving(mount(Router::new(), vec![read_limit::route()]), |t, _| {
        assert_eq!(read_limit::call(t), Err(crate::Error::Failed("no limit".to_string())));
    });
}

#[test]
#[should_panic(expected = "two values of type u64")]
fn two_values_of_one_type_are_refused_at_start() {
    let _ = State::new().with(1u64).with(2u64);
}
