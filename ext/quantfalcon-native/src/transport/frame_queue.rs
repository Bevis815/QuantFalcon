// SPDX-License-Identifier: GPL-3.0-only
//! One FIFO per subconnection. The queue and callbacks share immutable frames.

use super::event::ReceiveContext;
use crate::quote::reassembly::FramePacket;
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

#[derive(Debug, PartialEq, Eq)]
pub struct ReceivedFrame {
    pub context: ReceiveContext,
    pub packet: FramePacket,
}

#[derive(Default)]
pub struct FrameQueue {
    frames: Mutex<VecDeque<Arc<ReceivedFrame>>>,
}

impl FrameQueue {
    pub(super) fn push(&self, frame: Arc<ReceivedFrame>) {
        self.frames.lock().unwrap().push_back(frame);
    }

    pub fn pop(&self) -> Option<Arc<ReceivedFrame>> {
        self.frames.lock().unwrap().pop_front()
    }

    pub fn len(&self) -> usize {
        self.frames.lock().unwrap().len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub(super) fn clear(&self) {
        self.frames.lock().unwrap().clear();
    }
}
