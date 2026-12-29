// SPDX-License-Identifier: GPL-3.0-only
//! Dual-channel lifecycle for the independent quote transport.
//!
//! This module does not connect to a quote server on its own and does not
//! change `quote::connect`, which remains fail-closed.

use crate::log::{self, Level};
use crate::quote::channel::{Channel, ChannelError, LOG_MODULE, ReceiveOutcome};
use crate::quote::reassembly::FramePacket;
use crate::quote::state::{ConnectionState, DataOrigin};
use std::net::SocketAddr;

pub struct QuoteTransport {
    channels: [Channel; 2],
}

impl QuoteTransport {
    pub fn new(origin: DataOrigin) -> Self {
        Self {
            channels: [
                Channel::new(0, origin).expect("channel 0"),
                Channel::new(1, origin).expect("channel 1"),
            ],
        }
    }

    pub fn channel(&self, index: usize) -> Option<&Channel> {
        self.channels.get(index)
    }

    pub fn channel_mut(&mut self, index: usize) -> Option<&mut Channel> {
        self.channels.get_mut(index)
    }

    pub fn begin_connect(&mut self, index: usize, endpoint: SocketAddr) -> Result<(), ChannelError> {
        let channel = self
            .channels
            .get_mut(index)
            .ok_or(ChannelError::InvalidChannel)?;
        channel.begin_connect(endpoint)
    }

    pub fn poll_connect(&mut self, index: usize) -> Result<ConnectionState, ChannelError> {
        let channel = self
            .channels
            .get_mut(index)
            .ok_or(ChannelError::InvalidChannel)?;
        channel.poll_connect()
    }

    pub fn send_login_request(&mut self, index: usize, request: &[u8]) -> Result<(), ChannelError> {
        let channel = self
            .channels
            .get_mut(index)
            .ok_or(ChannelError::InvalidChannel)?;
        channel.send_login_request(request)
    }

    pub fn poll_receive(&mut self, index: usize) -> Result<ReceiveOutcome, ChannelError> {
        let channel = self
            .channels
            .get_mut(index)
            .ok_or(ChannelError::InvalidChannel)?;
        channel.poll_receive()
    }

    /// Poll both channels once.
    pub fn poll_all(&mut self) -> Vec<(usize, Result<ReceiveOutcome, ChannelError>)> {
        let mut results = Vec::new();
        for index in 0..self.channels.len() {
            let _ = self.channels[index].poll_connect();
            if matches!(
                self.channels[index].state(),
                ConnectionState::TcpConnected
                    | ConnectionState::RequestSent
                    | ConnectionState::ResponseAccepted
                    | ConnectionState::Ready
                    | ConnectionState::Degraded
            ) {
                results.push((index, self.channels[index].poll_receive()));
            }
        }
        results
    }

    pub fn take_frames(&mut self, index: usize) -> Vec<FramePacket> {
        self.channels
            .get_mut(index)
            .map(Channel::take_delivered)
            .unwrap_or_default()
    }

    pub fn disconnect(&mut self, index: usize) -> Result<(), ChannelError> {
        let channel = self
            .channels
            .get_mut(index)
            .ok_or(ChannelError::InvalidChannel)?;
        channel.disconnect();
        Ok(())
    }

    pub fn disconnect_all(&mut self) {
        for channel in &mut self.channels {
            channel.disconnect();
        }
    }

    /// Combined state of the two channels.
    ///
    /// `Ready` requires both channels to have accepted their login responses
    /// and Channel[0] to have received a live quote frame.
    pub fn state(&self) -> ConnectionState {
        let a = self.channels[0].state();
        let b = self.channels[1].state();
        if self.channels[0].quotes_ready() && b == ConnectionState::Ready {
            return ConnectionState::Ready;
        }
        if self.channels[0].quotes_ready()
            && matches!(b, ConnectionState::ResponseAccepted | ConnectionState::Ready)
        {
            return ConnectionState::Ready;
        }
        if matches!(a, ConnectionState::Degraded) || matches!(b, ConnectionState::Degraded) {
            return ConnectionState::Degraded;
        }
        if a == ConnectionState::Ready && matches!(b, ConnectionState::Failed | ConnectionState::Disconnected) {
            return ConnectionState::Degraded;
        }
        if a == ConnectionState::Failed && b == ConnectionState::Failed {
            return ConnectionState::Failed;
        }
        if a == ConnectionState::Failed || b == ConnectionState::Failed {
            if a == ConnectionState::Disconnected && b == ConnectionState::Failed
                || b == ConnectionState::Disconnected && a == ConnectionState::Failed
            {
                return ConnectionState::Failed;
            }
            return ConnectionState::Degraded;
        }
        let rank = |state: ConnectionState| match state {
            ConnectionState::Disconnected => 0,
            ConnectionState::Connecting => 1,
            ConnectionState::TcpConnected => 2,
            ConnectionState::RequestSent => 3,
            ConnectionState::ResponseAccepted => 4,
            ConnectionState::Ready => 5,
            ConnectionState::Degraded => 0,
            ConnectionState::Failed => 0,
        };
        if rank(a) <= rank(b) { a } else { b }
    }

    pub fn quotes_ready(&self) -> bool {
        self.state() == ConnectionState::Ready
            && self.channels[0].origin() == DataOrigin::Live
            && self.channels[1].origin() == DataOrigin::Live
    }

    pub fn log_summary(&self) {
        log::write(
            Level::Info,
            LOG_MODULE,
            format!(
                "dual channel state={} channel[0]={} channel[1]={} quotes_ready={}",
                self.state(),
                self.channels[0].state(),
                self.channels[1].state(),
                self.quotes_ready()
            ),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn login_frame() -> Vec<u8> {
        let mut bytes = vec![0u8; 3846];
        bytes[..6].copy_from_slice(&[0x3a, 0xe6, 0x02, 0x0f, 0x08, 0x41]);
        bytes
    }

    fn quote_frame() -> Vec<u8> {
        let mut bytes = vec![0u8; 21];
        bytes[..6].copy_from_slice(&[0x3a, 0x6c, 0x00, 0x80, 0x00, 0xbf]);
        bytes[6..8].copy_from_slice(&13u16.to_le_bytes());
        bytes
    }

    fn accept_login(transport: &mut QuoteTransport, index: usize) {
        let channel = transport.channel_mut(index).unwrap();
        channel.begin_for_test().unwrap();
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let client = std::net::TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        let _server = listener.accept().unwrap();
        channel.attach_stream_for_test(client).unwrap();
        channel.mark_request_sent_for_test().unwrap();
    }

    #[test]
    fn new_transport_is_disconnected() {
        let transport = QuoteTransport::new(DataOrigin::Live);
        assert_eq!(transport.state(), ConnectionState::Disconnected);
        assert!(!transport.quotes_ready());
    }

    #[test]
    fn login_request_requires_a_connected_channel() {
        let mut transport = QuoteTransport::new(DataOrigin::Live);
        for index in 0..2 {
            let result = transport.send_login_request(index, &[0x3a, 0xe6]);
            assert!(matches!(result, Err(ChannelError::InvalidState(_))));
        }
        assert!(!transport.quotes_ready());
    }

    #[test]
    fn both_channels_accepted_and_live_quote_frame_make_ready() {
        let mut transport = QuoteTransport::new(DataOrigin::Live);
        accept_login(&mut transport, 0);
        accept_login(&mut transport, 1);
        transport.channel_mut(0).unwrap().ingest(&login_frame());
        transport.channel_mut(1).unwrap().ingest(&login_frame());
        assert_eq!(
            transport.channel(0).unwrap().state(),
            ConnectionState::ResponseAccepted
        );
        assert!(!transport.quotes_ready());

        transport.channel_mut(0).unwrap().ingest(&quote_frame());
        assert_eq!(transport.channel(0).unwrap().state(), ConnectionState::Ready);
        assert!(transport.quotes_ready());
        assert_eq!(transport.state(), ConnectionState::Ready);
    }

    #[test]
    fn local_mock_frames_do_not_make_transport_ready() {
        let mut transport = QuoteTransport::new(DataOrigin::LocalMock);
        accept_login(&mut transport, 0);
        accept_login(&mut transport, 1);
        transport.channel_mut(0).unwrap().ingest(&login_frame());
        transport.channel_mut(1).unwrap().ingest(&login_frame());
        transport.channel_mut(0).unwrap().ingest(&quote_frame());
        assert!(!transport.quotes_ready());
        assert_ne!(transport.state(), ConnectionState::Ready);
    }

    #[test]
    fn disconnecting_one_ready_channel_degrades_transport() {
        let mut transport = QuoteTransport::new(DataOrigin::Live);
        accept_login(&mut transport, 0);
        accept_login(&mut transport, 1);
        transport.channel_mut(0).unwrap().ingest(&login_frame());
        transport.channel_mut(1).unwrap().ingest(&login_frame());
        transport.channel_mut(0).unwrap().ingest(&quote_frame());
        assert!(transport.quotes_ready());
        transport.disconnect(1).unwrap();
        assert_eq!(transport.state(), ConnectionState::Degraded);
        assert!(!transport.quotes_ready());
    }

    #[test]
    fn invalid_channel_index_is_rejected() {
        let mut transport = QuoteTransport::new(DataOrigin::Live);
        assert_eq!(
            transport.disconnect(2),
            Err(ChannelError::InvalidChannel)
        );
    }

    #[test]
    fn existing_quote_connect_remains_fail_closed() {
        assert!(crate::quote::connect().is_err());
    }
}
