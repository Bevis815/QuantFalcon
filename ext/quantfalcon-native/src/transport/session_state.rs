// SPDX-License-Identifier: GPL-3.0-only
//! Rust transport states.

use super::error::TransportError;
use super::event::TransportOrigin;
use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransportState {
    Disconnected,
    Connecting,
    Connected,
    /// The local side closed the connection.
    Closed,
    /// The peer closed the connection or an I/O error ended it.
    Failed,
    Cancelled,
}

impl TransportState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Disconnected => "Disconnected",
            Self::Connecting => "Connecting",
            Self::Connected => "Connected",
            Self::Closed => "Closed",
            Self::Failed => "Failed",
            Self::Cancelled => "Cancelled",
        }
    }

    pub fn is_open(self) -> bool {
        self == Self::Connected
    }
}

impl fmt::Display for TransportState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// One connection attempt. Channel and subconnection are stable across retries;
/// `connection_id` distinguishes frames and notifications from older attempts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SessionIdentity {
    pub connection_id: u64,
    pub channel_key: u32,
    pub subconnection_index: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionUpdate {
    pub identity: SessionIdentity,
    pub previous: TransportState,
    pub state: TransportState,
    pub error: Option<TransportError>,
    pub origin: TransportOrigin,
}
