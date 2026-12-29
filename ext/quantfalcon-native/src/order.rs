// SPDX-License-Identifier: GPL-3.0-only
//! Order placement. Re-exports the trading boundary so fills stay fail-closed.

pub use crate::trading::{place_order, OffsetFlag, OrderRequest, OrderSide};
