// SPDX-License-Identifier: GPL-3.0-only
//! Events produced by the independent TCP transport.

use super::session::TransportState;
use crate::quote::reassembly::{FramePacket, ReassemblyNotice};
use std::time::SystemTime;

/// Where the bytes of an event came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransportOrigin {
    /// Test traffic, including bytes exchanged with a controlled non-loopback server.
    TestData,
}

impl TransportOrigin {
    pub fn label(self) -> &'static str {
        match self {
            Self::TestData => "TestData",
        }
    }
}

/// Context attached to every received frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReceiveContext {
    pub connection_id: u64,
    pub channel_key: u32,
    pub subconnection_index: u32,
    /// Socket handle at the time of the event. Diagnostic information only;
    /// routing never uses this value.
    pub socket_handle: Option<u64>,
    pub received_at: SystemTime,
    pub connection_state: TransportState,
    pub origin: TransportOrigin,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TransportEvent {
    Connected {
        connection_id: u64,
        socket_handle: Option<u64>,
    },
    /// Bytes read by one receive operation, before frame splitting.
    Received {
        connection_id: u64,
        channel_key: u32,
        subconnection_index: u32,
        received_bytes: usize,
        received_at: SystemTime,
        connection_state: TransportState,
        socket_handle: Option<u64>,
        origin: TransportOrigin,
    },
    /// A complete frame produced by the generic frame decoder.
    Frame {
        context: ReceiveContext,
        frame: FramePacket,
    },
    DecoderNotice {
        connection_id: u64,
        notice: ReassemblyNotice,
    },
    Sent {
        connection_id: u64,
        bytes: usize,
    },
    PeerClosed {
        connection_id: u64,
    },
    Closed {
        connection_id: u64,
    },
    Failed {
        connection_id: u64,
        message: String,
    },
}
