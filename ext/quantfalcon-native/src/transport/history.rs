// SPDX-License-Identifier: GPL-3.0-only
//! Interface from transport receive events to the historical intraday modules.
//!
//! A frame of type `0x423e` reaches `minute_network` only when:
//! - the receive context names channel key 1 and sub-connection 1;
//! - the request number in the frame matches a registered historical request
//!   for the same market and contract.
//!
//! Frames received from the test transport carry origin `TestData` and are
//! stored as `TestData`.

use super::event::{TransportEvent, TransportOrigin};
use crate::market::minute_network::{
    DispatchResult, FrameOrigin, HISTORY_CHANNEL_KEY, HISTORY_SUB_CONNECTION, HistoricalNetworkAdapter,
    QueuedFrame,
};
use crate::market::minute_response::{RESPONSE_TYPE, parse_response};
use crate::quote::reassembly::FramePacket;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RequestAssociation {
    pub request_id: u32,
    pub market: u8,
    pub contract: u16,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RouteDecision {
    NotHistoricalType,
    ContextMismatch { channel_key: u32, subconnection_index: u32 },
    NoRequestAssociation { request_id: u32, market: u8, contract: u16 },
    Unreadable,
    Dispatched,
}

pub struct HistoricalRoute {
    adapter: HistoricalNetworkAdapter,
    associations: Vec<RequestAssociation>,
    pub decisions: Vec<RouteDecision>,
}

impl Default for HistoricalRoute {
    fn default() -> Self {
        Self::new()
    }
}

impl HistoricalRoute {
    pub fn new() -> Self {
        Self {
            adapter: HistoricalNetworkAdapter::new(),
            associations: Vec::new(),
            decisions: Vec::new(),
        }
    }

    pub fn associate(&mut self, association: RequestAssociation, started_ms: u64) {
        self.adapter.register_request(association.request_id, started_ms);
        self.associations.push(association);
    }

    pub fn adapter(&self) -> &HistoricalNetworkAdapter {
        &self.adapter
    }

    fn origin(origin: TransportOrigin) -> FrameOrigin {
        match origin {
            TransportOrigin::TestData => FrameOrigin::TestData,
        }
    }

    /// Routes one decoded frame using its receive context.
    pub fn route(&mut self, event: &TransportEvent) -> (RouteDecision, Option<DispatchResult>) {
        let TransportEvent::Frame { context, frame } = event else {
            return (RouteDecision::NotHistoricalType, None);
        };
        let decision = self.check(context.channel_key, context.subconnection_index, frame);
        if decision != RouteDecision::Dispatched {
            self.decisions.push(decision.clone());
            return (decision, None);
        }
        let result = self.adapter.dispatch(QueuedFrame {
            channel_key: context.channel_key,
            sub_connection: context.subconnection_index,
            origin: Self::origin(context.origin),
            packet: frame.clone(),
        });
        self.decisions.push(RouteDecision::Dispatched);
        (RouteDecision::Dispatched, Some(result))
    }

    fn check(&self, channel_key: u32, subconnection_index: u32, frame: &FramePacket) -> RouteDecision {
        if frame.packet_type != RESPONSE_TYPE {
            return RouteDecision::NotHistoricalType;
        }
        if channel_key != HISTORY_CHANNEL_KEY || subconnection_index != HISTORY_SUB_CONNECTION {
            return RouteDecision::ContextMismatch {
                channel_key,
                subconnection_index,
            };
        }
        let Ok(response) = parse_response(&frame.bytes) else {
            return RouteDecision::Unreadable;
        };
        let matched = self.associations.iter().any(|association| {
            association.request_id == response.request_id
                && association.market == response.market
                && association.contract == response.contract
        });
        if !matched {
            return RouteDecision::NoRequestAssociation {
                request_id: response.request_id,
                market: response.market,
                contract: response.contract,
            };
        }
        RouteDecision::Dispatched
    }
}
