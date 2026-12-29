// SPDX-License-Identifier: GPL-3.0-only
//! One quote channel: asynchronous TCP connection, send, receive, and state.

use crate::log::{self, Level};
use crate::quote::reassembly::{FramePacket, PacketReassembler};
use crate::quote::response::{
    ResponseClass, classify_response, is_login_response_accepted, is_quote_frame,
};
use crate::quote::state::{ChannelState, ConnectionState, DataOrigin, StateEvent};
use std::io::{self, ErrorKind, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::thread;
use std::time::Duration;

pub const LOG_MODULE: &str = "quote.transport";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChannelError {
    InvalidChannel,
    InvalidState(String),
    Io(String),
    Disconnected,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReceiveOutcome {
    WouldBlock,
    Frames(Vec<FramePacket>),
    Closed,
}

pub struct Channel {
    index: u16,
    state: ChannelState,
    stream: Option<TcpStream>,
    pending_connect: Option<Receiver<io::Result<TcpStream>>>,
    reassembler: PacketReassembler,
    endpoint: Option<SocketAddr>,
    delivered: Vec<FramePacket>,
}

impl Channel {
    pub fn new(index: u16, origin: DataOrigin) -> Result<Self, ChannelError> {
        if index > 1 {
            return Err(ChannelError::InvalidChannel);
        }
        Ok(Self {
            index,
            state: ChannelState::new(origin),
            stream: None,
            pending_connect: None,
            reassembler: PacketReassembler::new(),
            endpoint: None,
            delivered: Vec::new(),
        })
    }

    pub fn index(&self) -> u16 {
        self.index
    }

    pub fn state(&self) -> ConnectionState {
        self.state.state()
    }

    pub fn quotes_ready(&self) -> bool {
        self.state.quotes_ready()
    }

    pub fn origin(&self) -> DataOrigin {
        self.state.origin()
    }

    pub fn endpoint(&self) -> Option<SocketAddr> {
        self.endpoint
    }

    pub fn take_delivered(&mut self) -> Vec<FramePacket> {
        std::mem::take(&mut self.delivered)
    }

    fn log(&self, level: Level, message: impl AsRef<str>) {
        log::write(
            level,
            LOG_MODULE,
            format!("channel[{}] state={} {}", self.index, self.state(), message.as_ref()),
        );
    }

    fn transition(&mut self, event: StateEvent) -> Result<(), ChannelError> {
        let before = self.state();
        match self.state.apply(event) {
            Ok(after) => {
                if before != after {
                    self.log(Level::Info, format!("transition {before} -> {after}"));
                }
                Ok(())
            }
            Err(error) => {
                self.log(
                    Level::Warn,
                    format!("rejected event {:?}: {}", error.event, error.reason),
                );
                Err(ChannelError::InvalidState(error.reason.to_owned()))
            }
        }
    }

    pub fn begin_connect(&mut self, endpoint: SocketAddr) -> Result<(), ChannelError> {
        self.transition(StateEvent::BeginConnect)?;
        self.endpoint = Some(endpoint);
        self.stream = None;
        self.reassembler.clear();
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            let result = TcpStream::connect_timeout(&endpoint, Duration::from_secs(10)).and_then(
                |stream| {
                    stream.set_nonblocking(true)?;
                    Ok(stream)
                },
            );
            let _ = tx.send(result);
        });
        self.pending_connect = Some(rx);
        self.log(Level::Info, format!("connect started to {endpoint}"));
        Ok(())
    }

    /// Check whether the asynchronous connection attempt has completed.
    pub fn poll_connect(&mut self) -> Result<ConnectionState, ChannelError> {
        let Some(rx) = self.pending_connect.as_ref() else {
            return Ok(self.state());
        };
        match rx.try_recv() {
            Ok(Ok(stream)) => {
                self.pending_connect = None;
                self.stream = Some(stream);
                self.transition(StateEvent::TcpConnected)?;
                self.log(Level::Info, "tcp connection completed");
                Ok(self.state())
            }
            Ok(Err(error)) => {
                self.pending_connect = None;
                self.log(Level::Error, format!("connect failed: {error}"));
                let _ = self.transition(StateEvent::ConnectionLost);
                Err(ChannelError::Io(error.to_string()))
            }
            Err(TryRecvError::Empty) => Ok(self.state()),
            Err(TryRecvError::Disconnected) => {
                self.pending_connect = None;
                self.log(Level::Error, "connect worker ended without a result");
                let _ = self.transition(StateEvent::ConnectionLost);
                Err(ChannelError::Io("connect worker ended".to_owned()))
            }
        }
    }

    /// Sends a 518-byte login request built by [`crate::quote::request::build_login_request`].
    pub fn send_login_request(&mut self, request: &[u8]) -> Result<(), ChannelError> {
        if self.state() != ConnectionState::TcpConnected {
            return Err(ChannelError::InvalidState(
                "login request requires TcpConnected".to_owned(),
            ));
        }
        if request.is_empty() {
            return Err(ChannelError::InvalidState(
                "login request is empty".to_owned(),
            ));
        }
        self.send_bytes(request)
            .and_then(|_| self.transition(StateEvent::RequestSent))
    }

    fn send_bytes(&mut self, bytes: &[u8]) -> Result<(), ChannelError> {
        let Some(stream) = self.stream.as_mut() else {
            return Err(ChannelError::Disconnected);
        };
        let mut written = 0;
        while written < bytes.len() {
            match stream.write(&bytes[written..]) {
                Ok(0) => return Err(ChannelError::Disconnected),
                Ok(n) => written += n,
                Err(error) if error.kind() == ErrorKind::WouldBlock => {
                    thread::yield_now();
                }
                Err(error) if error.kind() == ErrorKind::Interrupted => {}
                Err(error) => {
                    self.log(Level::Error, format!("send failed: {error}"));
                    return Err(ChannelError::Io(error.to_string()));
                }
            }
        }
        self.log(Level::Info, format!("sent {written} bytes"));
        Ok(())
    }

    /// Read whatever is currently available and reassemble complete frames.
    pub fn poll_receive(&mut self) -> Result<ReceiveOutcome, ChannelError> {
        let Some(stream) = self.stream.as_mut() else {
            return Err(ChannelError::Disconnected);
        };
        let mut buffer = [0u8; 8192];
        let mut received = Vec::new();
        let mut closed = false;
        loop {
            match stream.read(&mut buffer) {
                Ok(0) => {
                    closed = true;
                    break;
                }
                Ok(n) => received.extend_from_slice(&buffer[..n]),
                Err(error) if error.kind() == ErrorKind::WouldBlock => break,
                Err(error) if error.kind() == ErrorKind::Interrupted => {}
                Err(error) => {
                    self.log(Level::Error, format!("receive failed: {error}"));
                    let _ = self.transition(StateEvent::ReceiveError);
                    return Err(ChannelError::Io(error.to_string()));
                }
            }
        }
        let frames = if received.is_empty() {
            Vec::new()
        } else {
            self.log(Level::Info, format!("received {} bytes", received.len()));
            self.ingest(&received)
        };
        if closed {
            self.log(Level::Warn, "peer closed the connection");
            self.stream = None;
            let _ = self.transition(StateEvent::ConnectionLost);
            return Ok(ReceiveOutcome::Closed);
        }
        if frames.is_empty() && received.is_empty() {
            Ok(ReceiveOutcome::WouldBlock)
        } else {
            Ok(ReceiveOutcome::Frames(frames))
        }
    }

    /// Feed bytes that were received on this channel into reassembly and state.
    pub fn ingest(&mut self, bytes: &[u8]) -> Vec<FramePacket> {
        let frames = self.reassembler.push(bytes);
        for frame in &frames {
            self.handle_frame(frame);
        }
        self.delivered.extend(frames.iter().cloned());
        frames
    }

    fn handle_frame(&mut self, frame: &FramePacket) {
        match self.state() {
            ConnectionState::RequestSent => match classify_response(&frame.bytes) {
                _ if is_login_response_accepted(frame) => {
                    let _ = self.transition(StateEvent::ResponseAccepted);
                    self.log(Level::Info, format!("login response accepted, length {}", frame.len()));
                }
                ResponseClass::ForwardToFrameCallback => {
                    self.log(
                        Level::Info,
                        format!("frame length {} forwarded before login response", frame.len()),
                    );
                }
                ResponseClass::LoginAccepted => {}
                ResponseClass::Rejected { code } => {
                    self.log(Level::Warn, format!("login response rejected, code {code}"));
                    let _ = self.transition(StateEvent::ResponseRejected);
                }
                ResponseClass::Truncated => {
                    self.log(Level::Warn, "login response truncated");
                }
            },
            ConnectionState::ResponseAccepted | ConnectionState::Ready | ConnectionState::Degraded => {
                if is_quote_frame(frame) {
                    let origin = self.origin();
                    let _ = self.transition(StateEvent::QuoteFrameReceived { origin });
                    self.log(Level::Info, format!("quote frame length {}", frame.len()));
                }
            }
            _ => {
                self.log(
                    Level::Info,
                    format!("frame length {} ignored before request was sent", frame.len()),
                );
            }
        }
    }

    /// Attach an already connected stream. Used by local tests.
    #[cfg(test)]
    pub fn attach_stream_for_test(&mut self, stream: TcpStream) -> Result<(), ChannelError> {
        stream
            .set_nonblocking(true)
            .map_err(|e| ChannelError::Io(e.to_string()))?;
        self.stream = Some(stream);
        self.transition(StateEvent::TcpConnected)
    }

    #[cfg(test)]
    pub fn mark_request_sent_for_test(&mut self) -> Result<(), ChannelError> {
        self.transition(StateEvent::RequestSent)
    }

    #[cfg(test)]
    pub fn begin_for_test(&mut self) -> Result<(), ChannelError> {
        self.transition(StateEvent::BeginConnect)
    }

    pub fn disconnect(&mut self) {
        if let Some(stream) = self.stream.take() {
            let _ = stream.shutdown(std::net::Shutdown::Both);
        }
        self.pending_connect = None;
        self.reassembler.clear();
        let _ = self.transition(StateEvent::Disconnect);
        self.log(Level::Info, "disconnected");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;
    use std::net::TcpListener;

    fn login_frame() -> Vec<u8> {
        let mut bytes = vec![0u8; 3846];
        bytes[..6].copy_from_slice(&[0x3a, 0xe6, 0x02, 0x0f, 0x08, 0x41]);
        bytes
    }

    #[test]
    fn only_two_channel_indexes_exist() {
        assert!(Channel::new(0, DataOrigin::Live).is_ok());
        assert!(Channel::new(1, DataOrigin::Live).is_ok());
        assert!(matches!(
            Channel::new(2, DataOrigin::Live),
            Err(ChannelError::InvalidChannel)
        ));
    }

    #[test]
    fn loopback_connection_reaches_tcp_connected_only() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let mut channel = Channel::new(0, DataOrigin::Live).unwrap();
        channel.begin_connect(address).unwrap();
        assert_eq!(channel.state(), ConnectionState::Connecting);
        let _accepted = listener.accept().unwrap();
        for _ in 0..200 {
            if channel.poll_connect().unwrap() == ConnectionState::TcpConnected {
                break;
            }
            thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(channel.state(), ConnectionState::TcpConnected);
        assert!(!channel.quotes_ready());
    }

    #[test]
    fn empty_login_request_is_rejected_and_keeps_state() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let (client, _server) = {
            let client = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
            let server = listener.accept().unwrap().0;
            (client, server)
        };
        let mut channel = Channel::new(0, DataOrigin::Live).unwrap();
        channel.begin_for_test().unwrap();
        channel.attach_stream_for_test(client).unwrap();
        assert!(matches!(
            channel.send_login_request(&[]),
            Err(ChannelError::InvalidState(_))
        ));
        assert_eq!(channel.state(), ConnectionState::TcpConnected);
    }

    #[test]
    fn login_request_bytes_are_sent_and_state_moves_to_request_sent() {
        use std::io::Read;
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let mut server = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        let client = listener.accept().unwrap().0;
        let mut channel = Channel::new(0, DataOrigin::Live).unwrap();
        channel.begin_for_test().unwrap();
        channel.attach_stream_for_test(client).unwrap();
        let request = vec![0x3a, 0xe6, 0x02, 0x02, 0x08, 0x01];
        channel.send_login_request(&request).unwrap();
        assert_eq!(channel.state(), ConnectionState::RequestSent);
        server.set_read_timeout(Some(Duration::from_secs(1))).unwrap();
        let mut received = vec![0u8; request.len()];
        server.read_exact(&mut received).unwrap();
        assert_eq!(received, request);
    }

    #[test]
    fn response_before_request_does_not_accept_login() {
        let mut channel = Channel::new(1, DataOrigin::Live).unwrap();
        channel.begin_for_test().unwrap();
        channel.ingest(&login_frame());
        assert_eq!(channel.state(), ConnectionState::Connecting);
        assert!(!channel.quotes_ready());
    }

    #[test]
    fn peer_close_before_login_fails_channel() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let client = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        let server = listener.accept().unwrap().0;
        let mut channel = Channel::new(0, DataOrigin::Live).unwrap();
        channel.begin_for_test().unwrap();
        channel.attach_stream_for_test(client).unwrap();
        drop(server);
        let mut outcome = ReceiveOutcome::WouldBlock;
        for _ in 0..100 {
            outcome = channel.poll_receive().unwrap();
            if outcome == ReceiveOutcome::Closed {
                break;
            }
            thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(outcome, ReceiveOutcome::Closed);
        assert_eq!(channel.state(), ConnectionState::Failed);
    }
}
