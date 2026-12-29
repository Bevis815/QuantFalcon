// SPDX-License-Identifier: GPL-3.0-only
//! Loopback-only test transport. Its JSON messages are not the QuantFalcon protocol.

use super::{
    adapter::Adapter,
    auth::{AuthError, AuthState, MockAuthResult, SubscriptionState},
    data::parse_mock_output,
};
use serde_json::{Value, json};
use std::{
    io::{Read, Write},
    net::{SocketAddr, TcpStream},
    time::{Duration, Instant},
};

const MAX_MESSAGE: usize = 65_536;

pub(super) struct MockConnection {
    address: SocketAddr,
    stream: Option<TcpStream>,
}

impl MockConnection {
    pub(super) fn new(address: SocketAddr) -> Self {
        Self {
            address,
            stream: None,
        }
    }

    pub(super) fn close(&mut self) {
        if let Some(stream) = self.stream.take() {
            let _ = stream.shutdown(std::net::Shutdown::Both);
        }
    }

    fn exchange(&mut self, request: &Value) -> Result<(Value, u64), AuthError> {
        let stream = self.stream.as_mut().ok_or(AuthError::InvalidTransition)?;
        let started = Instant::now();
        let result = (|| {
            let bytes = serde_json::to_vec(request).map_err(|_| AuthError::InvalidData)?;
            if bytes.len() > MAX_MESSAGE {
                return Err(AuthError::InvalidData);
            }
            stream
                .write_all(&(bytes.len() as u32).to_le_bytes())
                .and_then(|_| stream.write_all(&bytes))
                .map_err(|_| AuthError::InvalidTransition)?;
            read_message(stream)
        })();
        if let Ok(Value::Object(ref value)) = result {
            if value.get("source").and_then(Value::as_str) != Some("TestData") {
                return Err(AuthError::InvalidData);
            }
        }
        result.map(|value| (value, started.elapsed().as_millis() as u64))
    }
}

fn read_message(stream: &mut TcpStream) -> Result<Value, AuthError> {
    let mut prefix = [0; 4];
    stream
        .read_exact(&mut prefix)
        .map_err(|_| AuthError::InvalidTransition)?;
    let length = u32::from_le_bytes(prefix) as usize;
    if length == 0 || length > MAX_MESSAGE {
        return Err(AuthError::InvalidData);
    }
    let mut bytes = vec![0; length];
    stream
        .read_exact(&mut bytes)
        .map_err(|_| AuthError::InvalidTransition)?;
    serde_json::from_slice(&bytes).map_err(|_| AuthError::InvalidData)
}

impl Adapter {
    pub(super) fn mock_connect(&mut self) -> Result<(), AuthError> {
        let mock = self.mock.as_mut().ok_or(AuthError::InterfaceUnavailable)?;
        mock.close();
        let started = Instant::now();
        match TcpStream::connect_timeout(&mock.address, Duration::from_secs(2)) {
            Ok(stream) => {
                if stream
                    .set_read_timeout(Some(Duration::from_secs(2)))
                    .and_then(|_| stream.set_write_timeout(Some(Duration::from_secs(2))))
                    .is_err()
                {
                    self.session.network_disconnected();
                    return Err(AuthError::InvalidTransition);
                }
                mock.stream = Some(stream);
                self.latency_ms = Some(started.elapsed().as_millis() as u64);
                let generation = self.session.generation();
                self.session.mock_connected(generation, self.now_ms())
            }
            Err(error) => {
                self.session
                    .mock_connection_failed(self.session.generation())?;
                self.session.error = Some(if error.kind() == std::io::ErrorKind::TimedOut {
                    "Mock Server：连接超时。".into()
                } else {
                    "Mock Server：连接失败。".into()
                });
                Err(AuthError::InvalidTransition)
            }
        }
    }

    pub(super) fn mock_authenticate(
        &mut self,
        account: &str,
        password: &str,
    ) -> Result<(), AuthError> {
        let mock = self.mock.as_mut().ok_or(AuthError::InterfaceUnavailable)?;
        let response = mock.exchange(&json!({
            "source": "TestData",
            "op": "authenticate",
            "account": account,
            "password": password
        }));
        match response {
            Ok((value, latency)) => {
                self.latency_ms = Some(latency);
                let result = match value["result"].as_str() {
                    Some("accepted") => MockAuthResult::Accepted,
                    Some("wrong_password") => MockAuthResult::WrongPassword,
                    _ => {
                        self.session.network_disconnected();
                        self.session.error = Some("Mock Server：认证响应无效。".into());
                        return Err(AuthError::InvalidData);
                    }
                };
                let generation = self.session.generation();
                self.session.mock_auth_result(generation, result)?;
                if result == MockAuthResult::WrongPassword {
                    mock.close();
                    return Err(AuthError::InvalidCredentials);
                }
                Ok(())
            }
            Err(error) => {
                self.session.network_disconnected();
                self.session.error = Some("Mock Server：认证响应中断、超时或格式无效。".into());
                mock.close();
                Err(error)
            }
        }
    }

    pub(super) fn mock_subscription(
        &mut self,
        symbol: &str,
        subscribe: bool,
    ) -> Result<(), AuthError> {
        let mock = self.mock.as_mut().ok_or(AuthError::InterfaceUnavailable)?;
        let response = mock.exchange(&json!({
            "source": "TestData",
            "op": if subscribe { "subscribe" } else { "unsubscribe" },
            "symbol": symbol.trim()
        }));
        match response {
            Ok((value, latency))
                if value["result"].as_str() == Some("ok")
                    && value["symbol"].as_str() == Some(symbol.trim()) =>
            {
                self.latency_ms = Some(latency);
                if let Some(subscription) = self
                    .session
                    .subscriptions
                    .iter_mut()
                    .find(|subscription| subscription.symbol == symbol.trim())
                {
                    subscription.state = SubscriptionState::Active;
                }
                Ok(())
            }
            _ => {
                self.session
                    .subscriptions
                    .retain(|subscription| subscription.symbol != symbol.trim());
                self.session.error = Some("Mock Server：订阅未获确认。".into());
                Err(AuthError::InvalidData)
            }
        }
    }

    pub(super) fn mock_check_connection(&mut self) {
        let Some(mock) = self.mock.as_mut() else {
            return;
        };
        let Some(stream) = mock.stream.as_mut() else {
            return;
        };
        if stream.set_nonblocking(true).is_err() {
            self.session.network_disconnected();
            self.outputs.clear();
            mock.close();
            return;
        }
        let mut byte = [0];
        let closed = match stream.peek(&mut byte) {
            Ok(0) => true,
            Ok(_) => false,
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => false,
            Err(_) => true,
        };
        let _ = stream.set_nonblocking(false);
        if closed {
            self.session.network_disconnected();
            self.outputs.clear();
            self.latency_ms = None;
            mock.close();
        }
    }

    pub(super) fn mock_receive(&mut self) -> Result<(), AuthError> {
        self.mock_check_connection();
        if self.session.state != AuthState::Authenticated {
            return Err(AuthError::InvalidTransition);
        }
        let response = self
            .mock
            .as_mut()
            .ok_or(AuthError::InterfaceUnavailable)?
            .exchange(&json!({"source": "TestData", "op": "receive"}));
        match response {
            Ok((value, latency)) => {
                let bytes = serde_json::to_vec(&value).map_err(|_| AuthError::InvalidData)?;
                let output = match parse_mock_output(&bytes) {
                    Ok(output) => output,
                    Err(error) => {
                        self.session.error = Some(error.message().into());
                        return Err(error);
                    }
                };
                let symbol = output.data.instrument().symbol.as_str();
                if !self.session.subscriptions.iter().any(|subscription| {
                    subscription.symbol == symbol && subscription.state == SubscriptionState::Active
                }) {
                    self.session.error = Some("Mock Server：收到未订阅合约的数据，已拒绝。".into());
                    return Err(AuthError::InvalidData);
                }
                self.latency_ms = Some(latency);
                self.outputs.push(output);
                if self.outputs.len() > 1000 {
                    self.outputs.remove(0);
                }
                Ok(())
            }
            Err(error) => {
                self.session.network_disconnected();
                self.session.error = Some("Mock Server：行情接收中断、超时或格式无效。".into());
                self.outputs.clear();
                if let Some(mock) = &mut self.mock {
                    mock.close();
                }
                Err(error)
            }
        }
    }
}
