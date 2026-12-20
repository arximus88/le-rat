//! A `Connection` run over any blocking stream: send a message, wait for
//! the next one, close.
//!
//! Owns: `Socket`.
//! Never absorbs: opening the stream or the handshake (the `server` and
//! `client` crates), a clock (the stream's own timeouts are the deadline),
//! or what a message means.
//! The properties it keeps, tested in `tests.rs`: `recv` gives the data
//! messages in the order they came and answers what is owed on the way (a
//! pong for each ping, the close that ends the handshake), so the peer
//! never waits for one; it gives `None` once the peer's close has come and
//! been answered, and after that and after our own close nothing more is
//! read; a fault of the peer sends the close frame for it once and is an
//! `InvalidData` error, as is a stream that ends before a close; `close`
//! sends our close and reads until the peer's, dropping messages that come
//! in between (section 7.1.2), so both ends finish the closing handshake.

use crate::close::CloseCode;
use crate::connection::{Connection, State};
use crate::decode::{Event, Message};
use crate::encode::SendError;
use std::io::{self, ErrorKind, Read, Write};

/// One end of a WebSocket over `S`, after the handshake.
pub struct Socket<S: Read + Write> {
    stream: S,
    connection: Connection,
    /// Bytes read and not yet given to the connection.
    buffer: Vec<u8>,
}

impl<S: Read + Write> Socket<S> {
    /// A socket over `stream`, whose handshake is done. `early` are bytes
    /// read past the handshake: the first of the frames.
    pub fn new(stream: S, connection: Connection, early: Vec<u8>) -> Socket<S> {
        Socket { stream, connection, buffer: early }
    }

    /// The stream, to set its timeouts, say.
    pub fn get_ref(&self) -> &S {
        &self.stream
    }

    /// The stream, given back.
    pub fn into_inner(self) -> S {
        self.stream
    }

    pub fn state(&self) -> State {
        self.connection.state()
    }

    /// Sends a whole text message.
    pub fn send_text(&mut self, text: &str) -> io::Result<()> {
        let frame = self.connection.text(text, true).map_err(refused)?;
        self.write(&frame)
    }

    /// Sends a whole binary message.
    pub fn send_binary(&mut self, data: &[u8]) -> io::Result<()> {
        let frame = self.connection.binary(data, true).map_err(refused)?;
        self.write(&frame)
    }

    /// Waits for the next data message. `None` when the peer has closed and
    /// our answer is sent, or when the connection was closed before.
    pub fn recv(&mut self) -> io::Result<Option<Message>> {
        loop {
            if matches!(self.connection.state(), State::Closed | State::CloseReceived) {
                return Ok(None);
            }
            let (used, event) = match self.connection.receive(&self.buffer) {
                Ok(found) => found,
                Err(error) => {
                    if let Some(frame) = self.connection.fail(error) {
                        let _ = self.write(&frame);
                    }
                    return Err(io::Error::new(ErrorKind::InvalidData, error.reason()));
                }
            };
            self.buffer.drain(..used);
            match event {
                Some(Event::Message(message)) => return Ok(Some(message)),
                Some(event) => {
                    if let Some(frame) = self.connection.answer(&event) {
                        self.write(&frame)?;
                    }
                }
                None => self.fill()?,
            }
        }
    }

    /// Starts the closing handshake with `code` and `reason`, and reads
    /// until the peer's close comes. Nothing more is sent or given after it.
    pub fn close(&mut self, code: CloseCode, reason: &str) -> io::Result<()> {
        if self.connection.state() == State::Open {
            let frame = self.connection.close(code, reason).map_err(refused)?;
            self.write(&frame)?;
        }
        while self.connection.state() == State::CloseSent {
            let (used, event) = match self.connection.receive(&self.buffer) {
                Ok(found) => found,
                Err(error) => return Err(io::Error::new(ErrorKind::InvalidData, error.reason())),
            };
            self.buffer.drain(..used);
            if event.is_none() {
                self.fill()?;
            }
        }
        Ok(())
    }

    /// Reads more of the stream. Its end before a close is an error.
    fn fill(&mut self) -> io::Result<()> {
        let mut chunk = [0u8; 8192];
        let n = loop {
            match self.stream.read(&mut chunk) {
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                result => break result?,
            }
        };
        if n == 0 {
            return Err(io::Error::new(ErrorKind::UnexpectedEof, "the connection ended before a close"));
        }
        self.buffer.extend_from_slice(&chunk[..n]);
        Ok(())
    }

    fn write(&mut self, frame: &[u8]) -> io::Result<()> {
        self.stream.write_all(frame)?;
        self.stream.flush()
    }
}

fn refused(error: SendError) -> io::Error {
    io::Error::new(ErrorKind::NotConnected, format!("{error:?}"))
}
