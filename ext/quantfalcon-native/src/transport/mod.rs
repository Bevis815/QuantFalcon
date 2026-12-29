// SPDX-License-Identifier: GPL-3.0-only
//! Independent TCP transport for loopback and explicitly configured endpoints.
//!
//! This module is separate from `quote::transport` and `quote::channel`.
//! It does not connect to a quote server, does not build login requests, and
//! does not change `quote::connect` or `build_login_request`.

pub mod buffer;
pub mod callback;
pub mod channel;
pub mod channel_manager;
#[cfg(test)]
mod channel_tests;
pub mod endpoint;
pub mod error;
pub mod event;
#[cfg(test)]
mod frame_boundary;
pub mod frame_queue;
pub mod history;
#[cfg(test)]
mod remote_tests;
pub mod send_queue;
pub mod session;
pub mod session_state;
pub mod tcp;

#[cfg(test)]
mod tests;
