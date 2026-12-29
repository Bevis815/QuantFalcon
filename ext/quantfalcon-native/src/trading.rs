// SPDX-License-Identifier: GPL-3.0-only
//! Trading gateway boundary. Default mode is paper; fills are never forged.

use crate::error::CoreError;
use crate::log::{self, Level};
use std::sync::Mutex;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TradingMode {
    Paper,
    Live,
}

#[derive(Debug, Clone, PartialEq)]
pub struct OrderRequest {
    pub symbol: String,
    pub side: OrderSide,
    pub offset: OffsetFlag,
    pub quantity: u32,
    pub price: Option<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OrderSide {
    Buy,
    Sell,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OffsetFlag {
    Open,
    Close,
    CloseToday,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Session {
    pub mode: TradingMode,
    pub logged_in: bool,
    pub account_id: Option<String>,
}

static SESSION: Mutex<Session> = Mutex::new(Session {
    mode: TradingMode::Paper,
    logged_in: false,
    account_id: None,
});

fn lock() -> std::sync::MutexGuard<'static, Session> {
    SESSION.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn session() -> Session {
    lock().clone()
}

pub fn login_paper(account_id: &str) -> Result<Session, CoreError> {
    let account_id = account_id.trim();
    if account_id.is_empty() {
        return Err(CoreError::invalid("trading", "account id is empty"));
    }
    let mut session = lock();
    session.mode = TradingMode::Paper;
    session.logged_in = true;
    session.account_id = Some(account_id.to_owned());
    log::write(Level::Info, "trading", format!("paper login {account_id}"));
    Ok(session.clone())
}

pub fn login_live(_account_id: &str) -> Result<Session, CoreError> {
    log::write(Level::Error, "trading", "live login refused");
    Err(CoreError::LiveTradingDisabled)
}

pub fn place_order(request: &OrderRequest) -> Result<String, CoreError> {
    if request.quantity == 0 {
        return Err(CoreError::invalid("order", "quantity must be greater than 0"));
    }
    let session = session();
    if session.mode == TradingMode::Live {
        return Err(CoreError::LiveTradingDisabled);
    }
    if request.symbol.trim().is_empty() {
        return Err(CoreError::invalid("order", "合约代码为空"));
    }
    if let Some(price) = request.price {
        if !price.is_finite() || price <= 0.0 {
            return Err(CoreError::invalid("order", "委托价必须是正数"));
        }
    }
    if !session.logged_in {
        return Err(CoreError::invalid("order", "请先登记模拟账户"));
    }
    log::write(
        Level::Warn,
        "order",
        format!(
            "paper order rejected: gateway not rebuilt ({} {:?} {:?} {})",
            request.symbol, request.side, request.offset, request.quantity
        ),
    );
    Err(CoreError::not_connected(
        "order",
        "下单网关未接入。委托未发送，也没有生成成交回报。",
    ))
}

pub fn cancel_order() -> Result<(), CoreError> {
    Err(CoreError::not_connected(
        "order",
        "撤单网关未接入。当前没有可撤销的委托。",
    ))
}

pub fn funds() -> Result<String, CoreError> {
    Err(CoreError::not_connected(
        "account",
        "资金查询未接入。当前不显示模拟资金。",
    ))
}

#[cfg(test)]
pub fn reset_for_tests() {
    *lock() = Session {
        mode: TradingMode::Paper,
        logged_in: false,
        account_id: None,
    };
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    static TEST_LOCK: Mutex<()> = Mutex::new(());

    #[test]
    fn live_login_is_refused_and_orders_are_not_filled() {
        let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        reset_for_tests();
        assert!(matches!(
            login_live("demo").unwrap_err(),
            CoreError::LiveTradingDisabled
        ));
        login_paper("paper-1").unwrap();
        let err = place_order(&OrderRequest {
            symbol: "RB2505".into(),
            side: OrderSide::Buy,
            offset: OffsetFlag::Open,
            quantity: 1,
            price: Some(3500.0),
        })
        .unwrap_err();
        assert!(matches!(err, CoreError::NotConnected { .. }));
    }
}
