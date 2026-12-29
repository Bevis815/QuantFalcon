// SPDX-License-Identifier: GPL-3.0-only

use super::{
    auth::{AuthError, AuthSession, AuthState, Mode},
    data::{MarketOutput, SourcedOutput},
};
use crate::code_table;
use crate::market::domain::admission::MarketDataSource;
use crate::market::domain::*;
use crate::quote::live::{self, LivePhase, LiveSession, LiveStatus};
use crate::quote::packet47;
use std::str::FromStr;
use std::time::{Duration, Instant};

pub trait QuantFalconMarketAdapter {
    fn connect(&mut self) -> Result<(), AuthError>;
    fn disconnect(&mut self);
    fn authenticate(&mut self, account: &str, password: &str) -> Result<(), AuthError>;
    fn subscribe(&mut self, symbol: &str) -> Result<(), AuthError>;
    fn unsubscribe(&mut self, symbol: &str) -> Result<(), AuthError>;
    fn get_status(&mut self) -> AdapterStatus;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdapterStatus {
    pub state: AuthState,
    pub source: String,
    pub transport_connected: bool,
    pub authenticated: bool,
    pub error: Option<String>,
    pub latency_ms: Option<u64>,
    pub subscriptions: Vec<(String, String)>,
    pub generation: u64,
    pub last_frame: String,
}

pub struct Adapter {
    pub(super) session: AuthSession,
    started: Instant,
    pub(super) latency_ms: Option<u64>,
    pub(super) outputs: Vec<SourcedOutput>,
    live: Option<LiveSession>,
    #[cfg(test)]
    pub(super) mock: Option<super::mock::MockConnection>,
}

impl Default for Adapter {
    fn default() -> Self {
        Self::new()
    }
}

fn decimal_from_f32(value: f32) -> Option<Decimal> {
    if !value.is_finite() {
        return None;
    }
    let text = packet47::format_quote_price(f64::from(value));
    Decimal::from_str(&text).ok()
}

fn production_outputs(status: &LiveStatus) -> Vec<SourcedOutput> {
    let mut outputs = Vec::new();
    for quote in status.quotes.values() {
        if quote.last.is_none() && quote.bid.is_none() && quote.ask.is_none() {
            continue;
        }
        let Some(record) = code_table::lookup(&quote.symbol) else {
            continue;
        };
        let Ok(exchange) = Exchange::new(&record.market) else {
            continue;
        };
        let Ok(symbol) = Symbol::new(&quote.symbol) else {
            continue;
        };
        let key = InstrumentKey {
            exchange,
            symbol,
        };
        let level = |price: Option<f64>, volume: Option<f32>| -> Option<Level> {
            let price = price?;
            if !price.is_finite() || price <= 0.0 {
                return None;
            }
            let text = packet47::format_quote_price(price);
            let price = Decimal::from_str(&text).ok()?;
            Some(Level {
                price,
                volume: volume.and_then(decimal_from_f32),
            })
        };
        let volume = quote
            .volume
            .and_then(|value| decimal_from_f32(value as f32));
        let tick = Tick {
            instrument: key.clone(),
            last_price: quote
                .last
                .and_then(|value| Decimal::from_str(&packet47::format_quote_price(value)).ok()),
            volume,
            volume_kind: volume.map(|_| VolumeKind::SessionCumulative),
            open_interest: quote
                .open_interest
                .and_then(|value| decimal_from_f32(value as f32)),
            bid: level(quote.bid, quote.bid_volume.map(|v| v as f32)),
            ask: level(quote.ask, quote.ask_volume.map(|v| v as f32)),
            exchange_timestamp: None,
            receive_timestamp: Some(UtcMillis::from_unix_millis(
                quote.updated_ms.min(i64::MAX as u128) as i64,
            )),
        };
        if tick.validate().is_err() {
            continue;
        }
        let detail = if quote.dynamic.is_empty() && quote.extended.is_empty() {
            "QuantFalcon 8206 实时行情".to_owned()
        } else {
            let mut parts = Vec::new();
            if !quote.dynamic.is_empty() {
                let fields: Vec<String> = quote
                    .dynamic
                    .iter()
                    .map(|(kind, value)| format!("{kind:02x}={value}"))
                    .collect();
                parts.push(format!("0x8000 动态字段 {}", fields.join(" ")));
            }
            if !quote.extended.is_empty() {
                let fields: Vec<String> = quote
                    .extended
                    .iter()
                    .map(|(key, value)| format!("{key:04x}={value}"))
                    .collect();
                parts.push(format!("0x8000 扩展字段 {}", fields.join(" ")));
            }
            format!("QuantFalcon 8206 实时行情 · {}", parts.join(" · "))
        };
        outputs.push(SourcedOutput {
            data: MarketOutput::Snapshot(QuoteSnapshot {
                instrument: key,
                tick: Some(tick),
                depth: None,
                statistics: None,
            }),
            source: MarketDataSource::LivePush,
            detail,
        });
    }
    outputs
}

impl Adapter {
    pub fn new() -> Self {
        Self {
            session: AuthSession::new(Mode::Production),
            started: Instant::now(),
            latency_ms: None,
            outputs: Vec::new(),
            live: None,
            #[cfg(test)]
            mock: None,
        }
    }

    pub(super) fn now_ms(&self) -> u64 {
        self.started.elapsed().as_millis().min(u128::from(u64::MAX)) as u64
    }

    pub fn reconnect(&mut self) -> Result<(), AuthError> {
        self.outputs.clear();
        self.latency_ms = None;
        #[cfg(test)]
        {
            if let Some(mock) = &mut self.mock {
                mock.close();
            }
        }
        if let Some(live) = self.live.as_mut() {
            live.shutdown();
        }
        self.live = None;
        let now = self.now_ms();
        let result = self.session.reconnect(now);
        #[cfg(test)]
        if result.is_ok() {
            return self.mock_connect();
        }
        if result.is_ok() {
            self.start_live();
        }
        result
    }

    pub fn outputs(&self) -> &[SourcedOutput] {
        &self.outputs
    }

    pub fn live_quotes(&self) -> Vec<crate::quote::live::LiveQuote> {
        self.live
            .as_ref()
            .map(|live| live.status().quotes.into_values().collect())
            .unwrap_or_default()
    }

    pub fn live_handle(&self) -> Result<crate::quote::live::LiveHandle, String> {
        let Some(live) = self.live.as_ref() else {
            return Err("行情通道未连接".into());
        };
        if !live.status().authenticated {
            return Err("行情尚未登录".into());
        }
        Ok(live.handle())
    }

    pub fn request_klines(
        &mut self,
        symbol: &str,
        period: &str,
    ) -> Result<crate::quote::live::LiveStatus, String> {
        self.live_handle()?.request_klines(symbol, period)
    }

    pub fn request_older_klines(
        &mut self,
        symbol: &str,
        period: &str,
        before_unix: i32,
        loaded_count: i32,
    ) -> Result<crate::quote::live::LiveStatus, String> {
        self.live_handle()?
            .request_older_klines(symbol, period, before_unix, loaded_count)
    }

    pub fn request_timeshare(
        &mut self,
        symbol: &str,
        trade_date: &str,
    ) -> Result<crate::quote::live::LiveStatus, String> {
        self.live_handle()?.request_timeshare(symbol, trade_date)
    }

    pub fn live_quote(&self, symbol: &str) -> Option<crate::quote::live::LiveQuote> {
        self.live.as_ref().and_then(|live| live.quote(symbol))
    }

    pub(crate) fn startup_snapshot(&self) -> Option<crate::startup::QuoteSnapshot> {
        self.live.as_ref().map(|live| live.startup_snapshot())
    }

    /// Connection status of the live session, including the TAS link (8211).
    pub fn live_status(&self) -> crate::quote::live::LiveStatus {
        self.live
            .as_ref()
            .map(|live| live.status())
            .unwrap_or_default()
    }

    pub fn replace_live_board(&mut self, symbols: Vec<String>) {
        // The worker retains the board during login and sends it only after authentication.
        if let Some(live) = self.live.as_ref() {
            if let Err(error) = live.replace_board(symbols) {
                self.session.error = Some(error);
            }
        }
    }

    fn record_error(&mut self, error: AuthError) -> AuthError {
        self.session.error = Some(error.message().into());
        error
    }

    fn start_live(&mut self) {
        let endpoint = live::resolve_endpoint();
        let session = self.live.get_or_insert_with(LiveSession::new);
        session.connect(endpoint);
        self.session.state = AuthState::Connecting;
        self.session.transport_connected = false;
        self.session.error = None;
    }

    /// Opens the live channel and sends the login frame without waiting on the UI thread.
    pub fn begin_authenticate(&mut self, account: &str, password: &str) -> Result<(), AuthError> {
        if account.trim().is_empty() || password.is_empty() {
            self.session.error = Some(AuthError::InvalidCredentials.message().into());
            return Err(AuthError::InvalidCredentials);
        }
        #[cfg(test)]
        {
            if self.mock.is_some() {
                return self.authenticate(account, password);
            }
        }
        if self.live.is_none() {
            self.connect()?;
        }
        let Some(live) = self.live.as_ref() else {
            return Err(self.record_error(AuthError::InterfaceUnavailable));
        };
        if let Err(error) = live.login(account, password) {
            self.session.error = Some(error);
            return Err(AuthError::InvalidCredentials);
        }
        self.session.state = AuthState::AwaitingAuthentication;
        self.session.error = None;
        Ok(())
    }

    fn wait_for_login(&mut self, timeout: Duration) -> AuthState {
        let deadline = Instant::now() + timeout;
        loop {
            let Some(live) = self.live.as_ref() else {
                return AuthState::Disconnected;
            };
            let status = live.status();
            match status.phase {
                LivePhase::Authenticated => return AuthState::Authenticated,
                LivePhase::Rejected => return AuthState::Rejected,
                LivePhase::Failed => return AuthState::Disconnected,
                _ if Instant::now() >= deadline => return AuthState::AwaitingAuthentication,
                _ => std::thread::sleep(Duration::from_millis(30)),
            }
        }
    }

    #[cfg(test)]
    pub(super) fn mock(address: std::net::SocketAddr) -> Self {
        assert!(address.ip().is_loopback(), "Mock Server must use loopback");
        let mut adapter = Self::new();
        adapter.session = AuthSession::new(Mode::Mock);
        adapter.mock = Some(super::mock::MockConnection::new(address));
        adapter
    }
}

impl QuantFalconMarketAdapter for Adapter {
    fn connect(&mut self) -> Result<(), AuthError> {
        let now = self.now_ms();
        let result = self.session.connect(now);
        if let Err(error) = result {
            return Err(self.record_error(error));
        }
        #[cfg(test)]
        {
            if self.mock.is_some() {
                return self.mock_connect();
            }
        }
        self.start_live();
        Ok(())
    }

    fn disconnect(&mut self) {
        if let Some(live) = self.live.as_mut() {
            live.shutdown();
        }
        self.live = None;
        self.session.disconnect();
        self.outputs.clear();
        self.latency_ms = None;
        #[cfg(test)]
        {
            if let Some(mock) = &mut self.mock {
                mock.close();
            }
        }
    }

    fn authenticate(&mut self, account: &str, password: &str) -> Result<(), AuthError> {
        if account.trim().is_empty() || password.is_empty() {
            self.session.error = Some(AuthError::InvalidCredentials.message().into());
            return Err(AuthError::InvalidCredentials);
        }
        #[cfg(test)]
        {
            if self.mock.is_some() {
                if let Err(error) = self.session.authenticate(account, password) {
                    return Err(self.record_error(error));
                }
                return self.mock_authenticate(account, password);
            }
        }
        self.begin_authenticate(account, password)?;
        match self.wait_for_login(Duration::from_secs(12)) {
            AuthState::Authenticated => {
                self.session.transport_connected = true;
                self.session.state = AuthState::Authenticated;
                self.session.error = None;
                Ok(())
            }
            AuthState::Rejected => {
                let message = self
                    .live
                    .as_ref()
                    .map(|live| live.status().message)
                    .unwrap_or_default();
                self.session.state = AuthState::Rejected;
                self.session.transport_connected = false;
                self.session.error = Some(message);
                Err(AuthError::InvalidCredentials)
            }
            _ => {
                let message = self
                    .live
                    .as_ref()
                    .map(|live| live.status().message)
                    .filter(|text| !text.is_empty())
                    .unwrap_or_else(|| "等待登录响应超时或连接失败".into());
                self.session.error = Some(message);
                Err(AuthError::InvalidTransition)
            }
        }
    }

    fn subscribe(&mut self, symbol: &str) -> Result<(), AuthError> {
        if let Err(error) = self.session.subscribe(symbol) {
            return Err(self.record_error(error));
        }
        #[cfg(test)]
        if self.mock.is_some() {
            return self.mock_subscription(symbol, true);
        }
        if let Some(live) = self.live.as_ref() {
            if let Err(error) = live.subscribe(symbol) {
                self.session.error = Some(error);
                return Err(AuthError::InvalidTransition);
            }
        }
        Ok(())
    }

    fn unsubscribe(&mut self, symbol: &str) -> Result<(), AuthError> {
        #[cfg(test)]
        if self.mock.is_some() && self.session.state == AuthState::Authenticated {
            self.mock_subscription(symbol, false)?;
        }
        if let Some(live) = self.live.as_ref() {
            let _ = live.unsubscribe(symbol);
        }
        self.session.unsubscribe(symbol);
        self.outputs
            .retain(|output| output.data.instrument().symbol.as_str() != symbol.trim());
        Ok(())
    }

    fn get_status(&mut self) -> AdapterStatus {
        let now = self.now_ms();
        self.session.check_timeout(now);
        #[cfg(test)]
        self.mock_check_connection();
        if let Some(live) = self.live.as_ref() {
            let status = live.status();
            let state = match status.phase {
                LivePhase::Disconnected => AuthState::Disconnected,
                LivePhase::Connecting => AuthState::Connecting,
                LivePhase::AwaitingLogin | LivePhase::LoggingIn => AuthState::AwaitingAuthentication,
                LivePhase::Authenticated => AuthState::Authenticated,
                LivePhase::Rejected => AuthState::Rejected,
                LivePhase::Failed => AuthState::Disconnected,
            };
            self.session.state = state;
            self.session.transport_connected = status.transport_connected;
            self.session.error = if status.message.is_empty() {
                None
            } else {
                Some(status.message.clone())
            };
            self.latency_ms = status.latency_ms;
            self.outputs = production_outputs(&status);
            let subscriptions = if status.subscriptions.is_empty() {
                self.session
                    .subscriptions
                    .iter()
                    .map(|item| {
                        (
                            item.symbol.clone(),
                            match item.state {
                                super::auth::SubscriptionState::Requested => "Requested".into(),
                                super::auth::SubscriptionState::Active => "Active".into(),
                            },
                        )
                    })
                    .collect()
            } else {
                status
                    .subscriptions
                    .iter()
                    .map(|row| (row.symbol.clone(), row.state.clone()))
                    .collect()
            };
            return AdapterStatus {
                state,
                source: "QuantFalcon 实时行情 · 8206".into(),
                transport_connected: status.transport_connected,
                authenticated: status.authenticated,
                error: self.session.error.clone(),
                latency_ms: status.latency_ms,
                subscriptions,
                generation: self.session.generation(),
                last_frame: status.last_frame,
            };
        }
        if self.session.state != AuthState::Authenticated {
            self.outputs.clear();
            self.latency_ms = None;
        }
        AdapterStatus {
            state: self.session.state,
            source: match self.session.mode {
                Mode::Production => "QuantFalcon 实时行情未连接".into(),
                #[cfg(test)]
                Mode::Mock => "TestData / Mock Server".into(),
            },
            transport_connected: self.session.transport_connected,
            authenticated: self.session.state == AuthState::Authenticated,
            error: self.session.error.clone(),
            latency_ms: self.latency_ms,
            subscriptions: self
                .session
                .subscriptions
                .iter()
                .map(|item| {
                    (
                        item.symbol.clone(),
                        match item.state {
                            super::auth::SubscriptionState::Requested => "Requested".into(),
                            super::auth::SubscriptionState::Active => "Active".into(),
                        },
                    )
                })
                .collect(),
            generation: self.session.generation(),
            last_frame: String::new(),
        }
    }
}
