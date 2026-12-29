// SPDX-License-Identifier: GPL-3.0-only
//! Independent QuantFalcon market-data access state and interface.

pub mod adapter;
mod auth;
pub mod bridge;
mod credentials;
mod data;

#[cfg(test)]
mod mock;
#[cfg(test)]
mod tests;
