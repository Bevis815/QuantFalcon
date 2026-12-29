// SPDX-License-Identifier: GPL-3.0-only
//! Connection destination policy, independent of the socket implementation.

use super::error::TransportError;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};

/// Applied before starting a socket task. The explicit list matches the full
/// socket address (including port), never a hostname, wildcard or address range.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum EndpointPolicy {
    #[default]
    LoopbackOnly,
    Configured(Vec<SocketAddr>),
}

impl EndpointPolicy {
    pub(super) fn check(&self, address: SocketAddr) -> Result<(), TransportError> {
        let ip = address.ip().to_canonical();
        if address.port() == 0
            || ip.is_unspecified()
            || ip.is_multicast()
            || ip == IpAddr::V4(Ipv4Addr::BROADCAST)
        {
            return Err(TransportError::InvalidEndpoint(address));
        }
        match self {
            Self::LoopbackOnly if address.ip().is_loopback() => Ok(()),
            Self::LoopbackOnly => Err(TransportError::NonLoopbackEndpoint(address.to_string())),
            Self::Configured(addresses) if addresses.contains(&address) => Ok(()),
            Self::Configured(_) => Err(TransportError::EndpointNotConfigured(address)),
        }
    }
}
