// SPDX-License-Identifier: GPL-3.0-only

use std::fmt;
use std::io;
use std::net::SocketAddr;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TransportError {
    /// The default LoopbackOnly policy rejected a non-loopback address.
    NonLoopbackEndpoint(String),
    /// The exact socket address is absent from the explicit configuration.
    EndpointNotConfigured(SocketAddr),
    /// The address is not a concrete TCP destination.
    InvalidEndpoint(SocketAddr),
    /// The operation requires a connected stream.
    NotConnected,
    ChannelExists(u32),
    ChannelNotFound(u32),
    SubConnectionNotFound(u16),
    /// The operation is not valid in the current state.
    InvalidState(&'static str),
    /// The connection attempt or an I/O operation exceeded its time limit.
    Timeout(&'static str),
    /// The connection attempt was cancelled.
    Cancelled,
    /// The peer closed the connection.
    PeerClosed,
    /// The send queue reached its capacity.
    SendQueueFull {
        queued: usize,
        capacity: usize,
    },
    /// An operating system I/O error.
    Io {
        operation: &'static str,
        kind: io::ErrorKind,
        message: String,
    },
}

impl TransportError {
    pub fn io(operation: &'static str, error: &io::Error) -> Self {
        Self::Io {
            operation,
            kind: error.kind(),
            message: error.to_string(),
        }
    }

    /// Errors that mean the connection can no longer be used.
    pub fn is_connection_lost(&self) -> bool {
        matches!(
            self,
            Self::PeerClosed
                | Self::Io {
                    kind: io::ErrorKind::ConnectionReset
                        | io::ErrorKind::ConnectionAborted
                        | io::ErrorKind::BrokenPipe
                        | io::ErrorKind::NotConnected,
                    ..
                }
        )
    }
}

impl fmt::Display for TransportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NonLoopbackEndpoint(address) => write!(f, "endpoint {address} is not loopback"),
            Self::EndpointNotConfigured(address) => {
                write!(f, "endpoint {address} is not configured")
            }
            Self::InvalidEndpoint(address) => write!(f, "invalid TCP destination: {address}"),
            Self::NotConnected => write!(f, "not connected"),
            Self::ChannelExists(key) => write!(f, "channel {key} already exists"),
            Self::ChannelNotFound(key) => write!(f, "channel {key} not found"),
            Self::SubConnectionNotFound(index) => write!(f, "subconnection {index} not found"),
            Self::InvalidState(reason) => write!(f, "invalid state: {reason}"),
            Self::Timeout(operation) => write!(f, "{operation} timed out"),
            Self::Cancelled => write!(f, "connection attempt cancelled"),
            Self::PeerClosed => write!(f, "peer closed the connection"),
            Self::SendQueueFull { queued, capacity } => {
                write!(f, "send queue full: {queued} of {capacity} bytes")
            }
            Self::Io {
                operation,
                kind,
                message,
            } => write!(f, "{operation} failed ({kind:?}): {message}"),
        }
    }
}

impl std::error::Error for TransportError {}
