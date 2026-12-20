//! `postgres`: a blocking PostgreSQL client for the Rattle back end. See
//! issue #282.
//!
//! Owns: `Connection`, which connects, signs in with SCRAM-SHA-256, runs
//! statements through the extended query protocol with parameters in text
//! format, and ends the session with `Terminate`. Protocol 3.0 over plain
//! TCP: there is no TLS yet (#271), so use it on a private network, never
//! across the internet. Clear-text and MD5 password requests are refused.
//!
//! Everything it decides is in the pure modules: `message` decodes what the
//! server sends, `frontend` writes what we send, `scram` and `login` sign
//! in, `exchange` reads one answer, `row` and `param` are the values. What
//! stays here is trusted I/O: the socket, the deadlines and `/dev/urandom`.
//!
//! The properties it keeps, tested in `tests.rs`: the same answer whether
//! bytes arrive whole or one at a time; every length checked before it
//! allocates; no panic on what a server sends; SQL and values travel apart;
//! the server must prove it knows the password; after a server error the
//! connection is read up to `ReadyForQuery` and is usable again, and after
//! any other failure (a broken read, a timeout, a protocol error) it is
//! marked unusable and every later call says `Error::Unusable`; a
//! transaction guard that is dropped rolls back; the connect deadline also
//! covers looking up the host.
//!
//! Like `ui`, these files are Rattle's Rust dialect (`.rs`), so rustc builds
//! them today; contracts come when a file is renamed to `.rt`.

pub mod base64;
pub mod error;
pub mod exchange;
pub mod frontend;
pub mod login;
pub mod message;
pub mod param;
pub mod row;
pub mod scram;

pub use error::{Error, ServerError};
pub use message::{Column, TxStatus};
pub use param::ToParam;
pub use row::{Row, Rows};

use exchange::{Exchange, Limits, Outcome};
use login::{Login, Step};
use message::{Backend, Decoder};
use std::io::{self, Read, Write};
use std::net::{Shutdown, SocketAddr, TcpStream, ToSocketAddrs};
use std::sync::mpsc::{channel, RecvTimeoutError};
use std::time::{Duration, Instant};

/// Fills the buffer with random bytes. The caller can replace it, so a test
/// can fix the nonce of SCRAM.
pub type NonceSource = fn(&mut [u8]) -> io::Result<()>;

/// Random bytes from `/dev/urandom` (Unix; on other systems it fails and so does sign-in).
pub fn urandom(buf: &mut [u8]) -> io::Result<()> {
    std::fs::File::open("/dev/urandom")?.read_exact(buf)
}

/// Where and who. The password is kept out of `Debug`.
#[derive(Clone)]
pub struct Config {
    pub host: String,
    pub port: u16,
    pub user: String,
    pub password: Option<String>,
    /// Defaults to the user name on the server.
    pub database: Option<String>,
}

impl Config {
    pub fn new(host: &str, port: u16, user: &str) -> Config {
        Config { host: host.to_string(), port, user: user.to_string(), password: None, database: None }
    }
    pub fn password(mut self, password: &str) -> Config {
        self.password = Some(password.to_string());
        self
    }
    pub fn database(mut self, database: &str) -> Config {
        self.database = Some(database.to_string());
        self
    }
}

impl std::fmt::Debug for Config {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Config")
            .field("host", &self.host)
            .field("port", &self.port)
            .field("user", &self.user)
            .field("password", &self.password.as_ref().map(|_| "..."))
            .field("database", &self.database)
            .finish()
    }
}

/// The limits and the clock.
#[derive(Clone, Copy, Debug)]
pub struct Options {
    /// For connecting and signing in together.
    pub connect_timeout: Duration,
    /// For one statement: writing it and reading its whole answer. One
    /// deadline, so a server that sends a byte now and then cannot hold the
    /// caller. When it passes the connection is unusable.
    pub timeout: Duration,
    /// The largest single message from the server.
    pub max_message: usize,
    /// The most rows in one answer.
    pub max_rows: usize,
    /// The most bytes of values in one answer.
    pub max_result_bytes: usize,
    /// The most PBKDF2 iterations we do for a server (PostgreSQL's default is 4096).
    pub max_iterations: u32,
    pub nonce: NonceSource,
}

impl Default for Options {
    fn default() -> Options {
        Options {
            connect_timeout: Duration::from_secs(10),
            timeout: Duration::from_secs(30),
            max_message: 16 * 1024 * 1024,
            max_rows: 1_000_000,
            max_result_bytes: 64 * 1024 * 1024,
            max_iterations: 600_000,
            nonce: urandom,
        }
    }
}

fn failure(e: io::Error) -> Error {
    match e.kind() {
        io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock => Error::Timeout,
        kind => Error::Io(kind),
    }
}

/// Runs `look`, a lookup of a host's addresses, and waits for it only until
/// `deadline`. The system's lookup cannot be given a time limit, so it runs
/// in a thread of its own; one that is too slow is left to finish alone.
fn resolve(deadline: Instant, look: impl FnOnce() -> io::Result<Vec<SocketAddr>> + Send + 'static) -> Result<Vec<SocketAddr>, Error> {
    let (done, answer) = channel();
    std::thread::Builder::new().spawn(move || drop(done.send(look()))).map_err(|e| Error::Connect(e.kind()))?;
    match answer.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
        Ok(found) => found.map_err(|e| Error::Connect(e.kind())),
        Err(RecvTimeoutError::Timeout) => Err(Error::Timeout),
        Err(RecvTimeoutError::Disconnected) => Err(Error::Connect(io::ErrorKind::Other)),
    }
}

/// The socket and the decoder: reads and writes that stop at a deadline.
struct Wire {
    stream: TcpStream,
    decoder: Decoder,
}

impl Wire {
    fn left(deadline: Instant) -> Result<Duration, Error> {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() { Err(Error::Timeout) } else { Ok(left) }
    }

    /// Writes all of `bytes`. The timeout of a socket counts for each single
    /// `write`, and a slow reader lets each one make a little progress, so
    /// `write_all` could run on far past the deadline. The timeout is set to
    /// what is left before every `write` instead. And each `write` is given
    /// at most `WRITE_SLICE` bytes: on macOS the timeout counts each wait for
    /// room in the buffer, not the whole call, so one large `write` to a slow
    /// reader would never time out.
    fn write(&mut self, mut bytes: &[u8], deadline: Instant) -> Result<(), Error> {
        const WRITE_SLICE: usize = 64 * 1024;
        while !bytes.is_empty() {
            self.stream.set_write_timeout(Some(Self::left(deadline)?)).map_err(failure)?;
            match self.stream.write(&bytes[..bytes.len().min(WRITE_SLICE)]) {
                Ok(0) => return Err(Error::Io(io::ErrorKind::WriteZero)),
                Ok(n) => bytes = &bytes[n..],
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {} // by a signal: try again
                Err(e) => return Err(failure(e)),
            }
        }
        Ok(())
    }

    fn read_message(&mut self, deadline: Instant) -> Result<Backend, Error> {
        let mut chunk = [0u8; 32 * 1024];
        loop {
            if let Some(message) = self.decoder.next_message()? {
                return Ok(message);
            }
            self.stream.set_read_timeout(Some(Self::left(deadline)?)).map_err(failure)?;
            match self.stream.read(&mut chunk) {
                Ok(0) => return Err(Error::Io(io::ErrorKind::UnexpectedEof)),
                Ok(n) => self.decoder.feed(&chunk[..n]),
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {} // by a signal: try again
                Err(e) => return Err(failure(e)),
            }
        }
    }
}

/// One session. Not for sharing between threads without a lock: one
/// statement at a time.
pub struct Connection {
    wire: Wire,
    options: Options,
    tx: TxStatus,
    unusable: bool,
    ended: bool,
    params: Vec<(String, String)>,
    key: Option<(i32, Vec<u8>)>,
}

impl Connection {
    /// Connects and signs in.
    pub fn connect(config: &Config, options: &Options) -> Result<Connection, Error> {
        let deadline = Instant::now().checked_add(options.connect_timeout).ok_or(Error::BadRequest("the timeout is too long"))?;
        let startup = {
            let mut pairs = vec![("user", config.user.as_str()), ("client_encoding", "UTF8")];
            if let Some(database) = &config.database {
                pairs.push(("database", database));
            }
            frontend::startup(&pairs)?
        };
        let (host, port) = (config.host.clone(), config.port);
        let mut addresses = resolve(deadline, move || (host.as_str(), port).to_socket_addrs().map(Iterator::collect))?.into_iter();
        let mut failed = io::ErrorKind::NotFound;
        let stream = loop {
            let Some(address) = addresses.next() else { return Err(Error::Connect(failed)) };
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err(Error::Timeout);
            }
            match TcpStream::connect_timeout(&address, left) {
                Ok(stream) => break stream,
                Err(e) if e.kind() == io::ErrorKind::TimedOut => return Err(Error::Timeout),
                Err(e) => failed = e.kind(),
            }
        };
        let _ = stream.set_nodelay(true);
        let mut wire = Wire { stream, decoder: Decoder::new(options.max_message) };
        wire.write(&startup, deadline)?;
        let mut login = Login::new(config.password.clone(), options.nonce, options.max_iterations);
        let tx = loop {
            let message = wire.read_message(deadline)?;
            match login.on_message(message)? {
                Step::Send(bytes) => wire.write(&bytes, deadline)?,
                Step::Continue => {}
                Step::Ready(status) => break status,
            }
        };
        Ok(Connection { wire, options: *options, tx, unusable: false, ended: false, params: login.params, key: login.key })
    }

    /// Runs one statement. `$1`, `$2`, ... in `sql` stand for `params`; the
    /// values are sent apart from the SQL, so nothing in them can change
    /// what the statement does. Only one statement at a time (the extended
    /// protocol refuses `a; b`).
    pub fn query(&mut self, sql: &str, params: &[&dyn ToParam]) -> Result<Rows, Error> {
        if self.unusable {
            return Err(Error::Unusable);
        }
        let values: Vec<Option<String>> = params.iter().map(|p| p.to_param()).collect();
        let bytes = frontend::query(sql, &values)?;
        let result = self.run(&bytes);
        if let Err(e) = &result
            && !e.leaves_connection_usable()
        {
            self.make_unusable();
        }
        result
    }

    /// Runs a statement and gives the count from its tag (0 if it has none).
    pub fn execute(&mut self, sql: &str, params: &[&dyn ToParam]) -> Result<u64, Error> {
        Ok(self.query(sql, params)?.rows_affected().unwrap_or(0))
    }

    fn run(&mut self, bytes: &[u8]) -> Result<Rows, Error> {
        let deadline = Instant::now().checked_add(self.options.timeout).ok_or(Error::BadRequest("the timeout is too long"))?;
        self.wire.write(bytes, deadline)?;
        let mut exchange = Exchange::new(Limits { max_rows: self.options.max_rows, max_bytes: self.options.max_result_bytes });
        loop {
            let message = self.wire.read_message(deadline)?;
            match exchange.on_message(message)? {
                Outcome::More => {}
                Outcome::Fatal(e) => return Err(Error::Server(e)),
                Outcome::Done(result, status) => {
                    self.tx = status;
                    return result.map_err(Error::Server);
                }
            }
        }
    }

    fn make_unusable(&mut self) {
        self.unusable = true;
        let _ = self.wire.stream.shutdown(Shutdown::Both);
    }

    /// Whether the connection can run another statement.
    pub fn is_usable(&self) -> bool {
        !self.unusable
    }

    /// What the server said at the last `ReadyForQuery`.
    pub fn tx_status(&self) -> TxStatus {
        self.tx
    }

    /// A run-time parameter the server reported at start-up, such as `server_version`.
    pub fn parameter(&self, name: &str) -> Option<&str> {
        self.params.iter().find(|(n, _)| n == name).map(|(_, v)| v.as_str())
    }

    /// The process ID of the server backend.
    pub fn backend_pid(&self) -> Option<i32> {
        self.key.as_ref().map(|(pid, _)| *pid)
    }

    /// Starts a transaction. The guard rolls back when it is dropped without
    /// `commit`.
    pub fn transaction(&mut self) -> Result<Transaction<'_>, Error> {
        if self.unusable {
            return Err(Error::Unusable);
        }
        if self.tx != TxStatus::Idle {
            return Err(Error::BadRequest("already in a transaction"));
        }
        self.query("BEGIN", &[])?;
        Ok(Transaction { conn: self, done: false })
    }

    /// Ends the session with `Terminate` and closes the socket.
    pub fn close(mut self) -> Result<(), Error> {
        self.terminate()
    }

    fn terminate(&mut self) -> Result<(), Error> {
        if self.ended {
            return Ok(());
        }
        self.ended = true;
        let result = if self.unusable {
            Ok(())
        } else {
            let deadline = Instant::now() + Duration::from_secs(5).min(self.options.timeout);
            self.wire.write(&frontend::terminate(), deadline)
        };
        self.make_unusable();
        result
    }
}

impl Drop for Connection {
    fn drop(&mut self) {
        let _ = self.terminate();
    }
}

/// A transaction. `commit` ends it; dropping it any other way rolls back.
pub struct Transaction<'a> {
    conn: &'a mut Connection,
    done: bool,
}

impl Transaction<'_> {
    pub fn query(&mut self, sql: &str, params: &[&dyn ToParam]) -> Result<Rows, Error> {
        self.conn.query(sql, params)
    }

    pub fn execute(&mut self, sql: &str, params: &[&dyn ToParam]) -> Result<u64, Error> {
        self.conn.execute(sql, params)
    }

    /// `COMMIT`. If the transaction had failed, the server rolls it back
    /// instead and this says `Error::RolledBack`.
    pub fn commit(mut self) -> Result<(), Error> {
        self.done = true;
        let rows = self.conn.query("COMMIT", &[])?;
        if rows.tag() == "ROLLBACK" { Err(Error::RolledBack) } else { Ok(()) }
    }

    pub fn rollback(mut self) -> Result<(), Error> {
        self.done = true;
        self.conn.query("ROLLBACK", &[]).map(|_| ())
    }
}

impl Drop for Transaction<'_> {
    fn drop(&mut self) {
        // A failure here has made the connection unusable already (see `query`).
        if !self.done && self.conn.is_usable() {
            let _ = self.conn.query("ROLLBACK", &[]);
        }
    }
}

#[cfg(test)]
mod tests;
