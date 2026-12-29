// SPDX-License-Identifier: GPL-3.0-only
//! Business notifications emitted by the Channel layer.

use super::event::ReceiveContext;
use super::frame_queue::ReceivedFrame;
use super::session_state::SessionUpdate;
use crate::quote::reassembly::ReassemblyNotice;
use std::sync::Arc;

#[derive(Debug)]
pub enum ChannelEvent {
    State(SessionUpdate),
    /// A separate reference was inserted into the matching subconnection FIFO.
    Frame(Arc<ReceivedFrame>),
    DecoderNotice {
        context: ReceiveContext,
        notice: ReassemblyNotice,
    },
}

/// Called on the session worker without any transport or channel lock held.
/// Calls for one subconnection are ordered; different subconnections can call
/// concurrently. Closing does not wait on business callbacks already dispatched.
pub trait ChannelCallback: Send + Sync + 'static {
    fn on_event(&self, event: ChannelEvent);
}

impl<F: Fn(ChannelEvent) + Send + Sync + 'static> ChannelCallback for F {
    fn on_event(&self, event: ChannelEvent) {
        self(event);
    }
}
