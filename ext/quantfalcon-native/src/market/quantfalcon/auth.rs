// SPDX-License-Identifier: GPL-3.0-only
//! Authentication state is independent of transport connectivity.
//! Production authentication is unavailable until an authorized interface exists.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuthState {
    Disconnected,
    Connecting,
    AwaitingAuthentication,
    Authenticated,
    Rejected,
    Reconnecting,
}

impl AuthState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Disconnected => "Disconnected",
            Self::Connecting => "Connecting",
            Self::AwaitingAuthentication => "AwaitingAuthentication",
            Self::Authenticated => "Authenticated",
            Self::Rejected => "Rejected",
            Self::Reconnecting => "Reconnecting",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuthError {
    InvalidTransition,
    InvalidCredentials,
    InvalidSubscriptions,
    InterfaceUnavailable,
    InvalidData,
    CredentialStorage,
}

impl AuthError {
    pub fn message(self) -> &'static str {
        match self {
            Self::InvalidTransition => "当前状态不允许此操作。",
            Self::InvalidCredentials => "请输入账号和密码。",
            Self::InvalidSubscriptions => "合约标识无效，或订阅数量超过上限。",
            Self::InterfaceUnavailable => {
                "未确认合法授权的QuantFalcon行情接口；未发送登录请求，未建立真实QuantFalcon行情连接。"
            }
            Self::InvalidData => "行情数据格式或字段无效。",
            Self::CredentialStorage => "Windows 凭据管理器操作失败。",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Production,
    #[cfg(test)]
    Mock,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg(test)]
pub enum MockAuthResult {
    Accepted,
    WrongPassword,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SubscriptionState {
    Requested,
    Active,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Subscription {
    pub symbol: String,
    pub state: SubscriptionState,
}

pub struct AuthSession {
    pub mode: Mode,
    pub state: AuthState,
    pub transport_connected: bool,
    pub error: Option<String>,
    pub subscriptions: Vec<Subscription>,
    generation: u64,
    attempt_started_ms: Option<u64>,
    timeout_ms: u64,
}

impl AuthSession {
    pub fn new(mode: Mode) -> Self {
        Self {
            mode,
            state: AuthState::Disconnected,
            transport_connected: false,
            error: None,
            subscriptions: Vec::new(),
            generation: 0,
            attempt_started_ms: None,
            timeout_ms: 5_000,
        }
    }

    pub fn generation(&self) -> u64 {
        self.generation
    }

    pub fn connect(&mut self, now_ms: u64) -> Result<(), AuthError> {
        if !matches!(self.state, AuthState::Disconnected | AuthState::Rejected) {
            return Err(AuthError::InvalidTransition);
        }
        self.begin(AuthState::Connecting, now_ms);
        Ok(())
    }

    pub fn reconnect(&mut self, now_ms: u64) -> Result<(), AuthError> {
        if self.state == AuthState::Reconnecting {
            return Err(AuthError::InvalidTransition);
        }
        self.begin(AuthState::Reconnecting, now_ms);
        Ok(())
    }

    fn begin(&mut self, state: AuthState, now_ms: u64) {
        self.clear_session_data();
        self.generation = self.generation.wrapping_add(1);
        self.state = state;
        self.attempt_started_ms = Some(now_ms);
        self.error = None;
    }

    fn clear_session_data(&mut self) {
        self.transport_connected = false;
        self.subscriptions.clear();
    }

    pub fn disconnect(&mut self) {
        self.clear_session_data();
        self.generation = self.generation.wrapping_add(1);
        self.state = AuthState::Disconnected;
        self.attempt_started_ms = None;
        self.error = None;
    }

    pub fn network_disconnected(&mut self) {
        self.clear_session_data();
        self.generation = self.generation.wrapping_add(1);
        self.state = AuthState::Disconnected;
        self.attempt_started_ms = None;
        self.error = Some("网络已断开；行情数据和订阅已清除。".into());
    }

    pub fn check_timeout(&mut self, now_ms: u64) {
        if matches!(
            self.state,
            AuthState::Connecting | AuthState::Reconnecting | AuthState::AwaitingAuthentication
        ) && self
            .attempt_started_ms
            .is_some_and(|start| now_ms.saturating_sub(start) >= self.timeout_ms)
        {
            self.clear_session_data();
            self.generation = self.generation.wrapping_add(1);
            self.state = AuthState::Disconnected;
            self.attempt_started_ms = None;
            self.error = Some("连接或认证等待超时。".into());
        }
    }

    pub fn authenticate(&mut self, account: &str, password: &str) -> Result<(), AuthError> {
        if account.trim().is_empty() || password.is_empty() {
            self.error = Some(AuthError::InvalidCredentials.message().into());
            return Err(AuthError::InvalidCredentials);
        }
        if self.state != AuthState::AwaitingAuthentication || !self.transport_connected {
            return Err(AuthError::InvalidTransition);
        }
        Ok(())
    }

    pub fn subscribe(&mut self, symbol: &str) -> Result<(), AuthError> {
        let symbol = symbol.trim();
        if symbol.is_empty()
            || symbol.len() > 64
            || !symbol
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'_' | b'-'))
            || (self.subscriptions.len() >= 64
                && !self.subscriptions.iter().any(|s| s.symbol == symbol))
        {
            return Err(AuthError::InvalidSubscriptions);
        }
        if self.state != AuthState::Authenticated {
            return Err(AuthError::InvalidTransition);
        }
        if !self.subscriptions.iter().any(|s| s.symbol == symbol) {
            self.subscriptions.push(Subscription {
                symbol: symbol.to_owned(),
                state: SubscriptionState::Requested,
            });
        }
        Ok(())
    }

    pub fn unsubscribe(&mut self, symbol: &str) {
        self.subscriptions.retain(|s| s.symbol != symbol.trim());
    }

    #[cfg(test)]
    pub fn mock_connected(&mut self, generation: u64, now_ms: u64) -> Result<(), AuthError> {
        self.check_timeout(now_ms);
        if self.mode != Mode::Mock
            || generation != self.generation
            || !matches!(self.state, AuthState::Connecting | AuthState::Reconnecting)
        {
            return Err(AuthError::InvalidTransition);
        }
        self.transport_connected = true;
        self.state = AuthState::AwaitingAuthentication;
        self.attempt_started_ms = Some(now_ms);
        Ok(())
    }

    #[cfg(test)]
    pub fn mock_auth_result(
        &mut self,
        generation: u64,
        result: MockAuthResult,
    ) -> Result<(), AuthError> {
        if self.mode != Mode::Mock
            || generation != self.generation
            || self.state != AuthState::AwaitingAuthentication
            || !self.transport_connected
        {
            return Err(AuthError::InvalidTransition);
        }
        self.attempt_started_ms = None;
        match result {
            MockAuthResult::Accepted => self.state = AuthState::Authenticated,
            MockAuthResult::WrongPassword => {
                self.state = AuthState::Rejected;
                self.error = Some("Mock Server：账号或密码错误。".into());
                self.clear_session_data();
            }
        }
        Ok(())
    }

    #[cfg(test)]
    pub fn mock_connection_failed(&mut self, generation: u64) -> Result<(), AuthError> {
        if self.mode != Mode::Mock
            || generation != self.generation
            || !matches!(self.state, AuthState::Connecting | AuthState::Reconnecting)
        {
            return Err(AuthError::InvalidTransition);
        }
        self.network_disconnected();
        self.error = Some("Mock Server：连接失败。".into());
        Ok(())
    }
}
