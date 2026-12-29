// SPDX-License-Identifier: GPL-3.0-only
use super::{
    adapter::{Adapter, QuantFalconMarketAdapter},
    auth::{AuthError, AuthSession, AuthState, MockAuthResult, Mode},
    bridge,
    data::{MarketOutput, parse_historical_bars, parse_mock_output},
};
use crate::market::domain::{Exchange, InstrumentKey, Symbol, admission::MarketDataSource};
use serde_json::{Value, json};
use std::{
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

fn read(stream: &mut TcpStream) -> std::io::Result<Value> {
    let mut length = [0; 4];
    stream.read_exact(&mut length)?;
    let length = u32::from_le_bytes(length) as usize;
    if length > 65_536 {
        return Err(std::io::Error::other("message too large"));
    }
    let mut bytes = vec![0; length];
    stream.read_exact(&mut bytes)?;
    serde_json::from_slice(&bytes).map_err(std::io::Error::other)
}

fn write(stream: &mut TcpStream, value: &Value) -> std::io::Result<()> {
    let bytes = serde_json::to_vec(value).unwrap();
    stream.write_all(&(bytes.len() as u32).to_le_bytes())?;
    stream.write_all(&bytes)
}

struct MockServer {
    address: std::net::SocketAddr,
    stop: Arc<AtomicBool>,
    worker: Option<thread::JoinHandle<()>>,
    requests: Arc<std::sync::Mutex<Vec<String>>>,
}

impl MockServer {
    fn start(silent_auth: bool, disconnect_after_auth: bool) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let address = listener.local_addr().unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let stopping = stop.clone();
        let requests = Arc::new(std::sync::Mutex::new(Vec::new()));
        let recorded = requests.clone();
        let worker = thread::spawn(move || {
            while !stopping.load(Ordering::Relaxed) {
                let (mut stream, _) = match listener.accept() {
                    Ok(connection) => connection,
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(2));
                        continue;
                    }
                    Err(_) => break,
                };
                stream.set_nonblocking(false).unwrap();
                stream
                    .set_read_timeout(Some(Duration::from_millis(200)))
                    .unwrap();
                let mut authenticated = false;
                let mut subscriptions = Vec::<String>::new();
                while !stopping.load(Ordering::Relaxed) {
                    let request = match read(&mut stream) {
                        Ok(request) => request,
                        Err(error)
                            if matches!(
                                error.kind(),
                                std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                            ) =>
                        {
                            continue;
                        }
                        Err(_) => break,
                    };
                    let op = request["op"].as_str().unwrap_or("");
                    recorded.lock().unwrap().push(op.into());
                    let response = match op {
                        "authenticate" => {
                            if silent_auth {
                                thread::sleep(Duration::from_millis(2300));
                                break;
                            }
                            authenticated = request["account"] == "mock-user"
                                && request["password"] == "mock-password";
                            json!({
                                "source": "TestData",
                                "result": if authenticated { "accepted" } else { "wrong_password" }
                            })
                        }
                        "subscribe" if authenticated => {
                            let symbol = request["symbol"].as_str().unwrap_or("").to_owned();
                            subscriptions.push(symbol.clone());
                            json!({"source": "TestData", "result": "ok", "symbol": symbol})
                        }
                        "unsubscribe" if authenticated => {
                            let symbol = request["symbol"].as_str().unwrap_or("");
                            subscriptions.retain(|item| item != symbol);
                            json!({"source": "TestData", "result": "ok", "symbol": symbol})
                        }
                        "receive" if authenticated && !subscriptions.is_empty() => json!({
                            "source": "TestData", "kind": "Snapshot",
                            "exchange": "SHFE", "symbol": subscriptions[0],
                            "last": "3500.1250", "volume": "12",
                            "volume_kind": "SessionCumulative",
                            "bids": [{"price": "3500.0000", "volume": "8"}],
                            "asks": [{"price": "3501.0000", "volume": "9"}]
                        }),
                        _ => json!({"source": "TestData", "result": "rejected"}),
                    };
                    if write(&mut stream, &response).is_err() {
                        break;
                    }
                    if op == "authenticate" && (!authenticated || disconnect_after_auth) {
                        break;
                    }
                }
            }
        });
        Self {
            address,
            stop,
            worker: Some(worker),
            requests,
        }
    }

    fn authenticated(adapter: &mut Adapter) {
        adapter.connect().unwrap();
        adapter.authenticate("mock-user", "mock-password").unwrap();
        assert_eq!(adapter.get_status().state, AuthState::Authenticated);
        assert_eq!(adapter.get_status().source, "TestData / Mock Server");
    }
}

impl Drop for MockServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(worker) = self.worker.take() {
            worker.join().unwrap();
        }
    }
}

#[test]
fn login_state_machine_requires_connection_and_authentication_result() {
    let mut session = AuthSession::new(Mode::Mock);
    assert_eq!(session.state, AuthState::Disconnected);
    assert_eq!(
        session.authenticate("mock-user", "mock-password"),
        Err(AuthError::InvalidTransition)
    );
    session.connect(0).unwrap();
    assert_eq!(session.state, AuthState::Connecting);
    let generation = session.generation();
    session.mock_connected(generation, 1).unwrap();
    assert_eq!(session.state, AuthState::AwaitingAuthentication);
    assert!(session.transport_connected);
    session.authenticate("mock-user", "mock-password").unwrap();
    assert_eq!(session.state, AuthState::AwaitingAuthentication);
    session
        .mock_auth_result(generation, MockAuthResult::Accepted)
        .unwrap();
    assert_eq!(session.state, AuthState::Authenticated);
    session.disconnect();
    assert_eq!(session.state, AuthState::Disconnected);
}

#[test]
fn wrong_password_is_rejected_by_mock_server() {
    let server = MockServer::start(false, false);
    let mut adapter = Adapter::mock(server.address);
    adapter.connect().unwrap();
    assert_eq!(
        adapter.authenticate("mock-user", "wrong"),
        Err(AuthError::InvalidCredentials)
    );
    let status = adapter.get_status();
    assert_eq!(status.state, AuthState::Rejected);
    assert!(!status.authenticated);
    assert!(!status.transport_connected);
    assert!(status.error.unwrap().contains("账号或密码错误"));
    assert!(adapter.subscribe("rb2701").is_err());
}

#[test]
fn mock_server_disconnect_clears_authentication_subscriptions_and_data() {
    let server = MockServer::start(false, true);
    let mut adapter = Adapter::mock(server.address);
    adapter.connect().unwrap();
    adapter.authenticate("mock-user", "mock-password").unwrap();
    let deadline = Instant::now() + Duration::from_secs(3);
    while adapter.get_status().state != AuthState::Disconnected && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(5));
    }
    let status = adapter.get_status();
    assert_eq!(status.state, AuthState::Disconnected);
    assert!(!status.transport_connected);
    assert!(status.subscriptions.is_empty());
    assert!(adapter.outputs().is_empty());
    assert!(status.error.unwrap().contains("网络已断开"));
}

#[test]
fn connection_timeout_and_authentication_timeout_return_to_disconnected() {
    for initial in [AuthState::Connecting, AuthState::Reconnecting] {
        let mut session = AuthSession::new(Mode::Mock);
        if initial == AuthState::Connecting {
            session.connect(10).unwrap();
        } else {
            session.reconnect(10).unwrap();
        }
        session.check_timeout(5_009);
        assert_eq!(session.state, initial);
        session.check_timeout(5_010);
        assert_eq!(session.state, AuthState::Disconnected);
        assert!(session.error.unwrap().contains("超时"));
    }
    let mut session = AuthSession::new(Mode::Mock);
    session.connect(0).unwrap();
    session.mock_connected(session.generation(), 10).unwrap();
    session.check_timeout(5_010);
    assert_eq!(session.state, AuthState::Disconnected);
    assert!(!session.transport_connected);
}

#[test]
fn mock_server_authentication_response_timeout_is_reported() {
    let server = MockServer::start(true, false);
    let mut adapter = Adapter::mock(server.address);
    adapter.connect().unwrap();
    assert!(adapter.authenticate("mock-user", "mock-password").is_err());
    let status = adapter.get_status();
    assert_eq!(status.state, AuthState::Disconnected);
    assert!(!status.authenticated);
    assert!(status.error.unwrap().contains("超时"));
}

#[test]
fn reconnect_requires_new_mock_authentication_and_rejects_old_generation() {
    let server = MockServer::start(false, false);
    let mut adapter = Adapter::mock(server.address);
    MockServer::authenticated(&mut adapter);
    adapter.subscribe("rb2701").unwrap();
    let old = adapter.session.generation();
    adapter.reconnect().unwrap();
    let status = adapter.get_status();
    assert_eq!(status.state, AuthState::AwaitingAuthentication);
    assert!(!status.authenticated);
    assert!(status.subscriptions.is_empty());
    assert_eq!(
        adapter
            .session
            .mock_auth_result(old, MockAuthResult::Accepted),
        Err(AuthError::InvalidTransition)
    );
    adapter.authenticate("mock-user", "mock-password").unwrap();
    assert_eq!(adapter.get_status().state, AuthState::Authenticated);
}

#[test]
fn subscriptions_require_authentication_and_server_acknowledgement() {
    let server = MockServer::start(false, false);
    let mut adapter = Adapter::mock(server.address);
    assert!(adapter.subscribe("rb2701").is_err());
    MockServer::authenticated(&mut adapter);
    assert!(adapter.subscribe("../bad").is_err());
    adapter.subscribe("rb2701").unwrap();
    adapter.subscribe("rb2701").unwrap();
    assert_eq!(
        adapter.get_status().subscriptions,
        vec![("rb2701".into(), "Active".into())]
    );
    adapter.mock_receive().unwrap();
    assert_eq!(adapter.outputs().len(), 1);
    adapter.unsubscribe("rb2701").unwrap();
    assert!(adapter.get_status().subscriptions.is_empty());
    assert!(adapter.outputs().is_empty());
    assert!(
        server
            .requests
            .lock()
            .unwrap()
            .iter()
            .any(|op| op == "unsubscribe")
    );
    adapter.disconnect();
    assert_eq!(adapter.get_status().state, AuthState::Disconnected);
}

fn snapshot() -> Value {
    json!({
        "source": "TestData", "kind": "Snapshot",
        "exchange": "SHFE", "symbol": "rb2701",
        "last": "3500.1250", "volume": "12", "volume_kind": "SessionCumulative"
    })
}

#[test]
fn parsing_preserves_snapshot_kind_and_exact_decimals() {
    let output = parse_mock_output(&serde_json::to_vec(&snapshot()).unwrap()).unwrap();
    assert_eq!(output.data.kind(), "Snapshot");
    assert_eq!(output.source, MarketDataSource::TestData);
    assert_eq!(bridge::output_dto(&output).last, "3500.1250");
    let mut live = snapshot();
    live["source"] = json!("LivePush");
    assert_eq!(
        parse_mock_output(&serde_json::to_vec(&live).unwrap()),
        Err(AuthError::InvalidData)
    );
}

#[test]
fn parsing_distinguishes_depth_tick_and_bar() {
    let depth = json!({
        "source": "TestData", "kind": "Depth", "exchange": "SHFE", "symbol": "rb2701",
        "bids": [{"price": "3500", "volume": "8"}, {"price": "3499", "volume": null}],
        "asks": [{"price": "3501", "volume": "9"}]
    });
    let output = parse_mock_output(&serde_json::to_vec(&depth).unwrap()).unwrap();
    assert_eq!(output.data.kind(), "Depth");
    assert_eq!(bridge::output_dto(&output).levels.len(), 3);

    let mut tick = snapshot();
    tick["kind"] = json!("Tick");
    assert!(parse_mock_output(&serde_json::to_vec(&tick).unwrap()).is_err());
    tick["trade_event"] = json!(true);
    assert!(parse_mock_output(&serde_json::to_vec(&tick).unwrap()).is_err());
    tick["volume_kind"] = json!("Trade");
    assert_eq!(
        parse_mock_output(&serde_json::to_vec(&tick).unwrap())
            .unwrap()
            .data
            .kind(),
        "Tick"
    );

    let bar = json!({
        "source": "TestData", "kind": "Bar", "exchange": "SHFE", "symbol": "rb2701",
        "period": "min1", "time": 1797425940000_i64,
        "open": "3500", "high": "3502", "low": "3499", "close": "3501", "volume": "12"
    });
    let output = parse_mock_output(&serde_json::to_vec(&bar).unwrap()).unwrap();
    assert!(matches!(output.data, MarketOutput::Bar(_)));
    assert_eq!(bridge::output_dto(&output).close, "3501");
    let mut invalid = bar;
    invalid["high"] = json!("3498");
    assert!(parse_mock_output(&serde_json::to_vec(&invalid).unwrap()).is_err());
}

#[test]
fn parsing_rejects_crossed_depth_truncation_and_invalid_numbers() {
    let mut value = snapshot();
    value["bids"] = json!([{"price": "3502", "volume": "1"}]);
    value["asks"] = json!([{"price": "3501", "volume": "1"}]);
    assert!(parse_mock_output(&serde_json::to_vec(&value).unwrap()).is_err());
    value = snapshot();
    value["last"] = json!(3500.125);
    assert!(parse_mock_output(&serde_json::to_vec(&value).unwrap()).is_err());
    assert!(parse_mock_output(b"{").is_err());
}

#[cfg(quantfalcon_local_data)]
#[test]
fn historical_parser_outputs_offline_minute_bars() {
    let records =
        local_fixture!("j2701_local_reassembly_day7.bin");
    let frame = crate::market::minute_response::tests::frame(1, 0, records);
    let key = InstrumentKey {
        exchange: Exchange::new("DCE").unwrap(),
        symbol: Symbol::new("j2701").unwrap(),
    };
    let bars = parse_historical_bars(&frame, key).unwrap();
    assert_eq!(bars.len(), 347);
    assert!(bars.iter().all(|bar| {
        bar.data.kind() == "Bar"
            && bar.source == MarketDataSource::LocalFile
            && bar.detail.contains("非实时K线")
    }));
    assert!(parse_historical_bars(&frame[..20], bars[0].data.instrument().clone()).is_err());
}

#[test]
fn production_requires_credentials_before_authentication_and_subscription() {
    let mut adapter = Adapter::new();
    assert_eq!(
        adapter.authenticate("", ""),
        Err(AuthError::InvalidCredentials)
    );
    assert_eq!(
        adapter.authenticate("   ", "password"),
        Err(AuthError::InvalidCredentials)
    );
    assert!(adapter.subscribe("rb2701").is_err());
    let status = adapter.get_status();
    assert!(!status.authenticated);
    assert!(!status.transport_connected);
    adapter.disconnect();
    assert!(adapter.outputs().is_empty());
}

#[test]
fn rust_to_tsx_exports_do_not_leak_password_or_mock_data() {
    crate::Core::quantfalcon_market_disconnect();
    let status = crate::Core::quantfalcon_market_authenticate("mock-user".into(), "mock-password".into());
    assert!(!status.error.contains("mock-password"));
    assert!(!status.authenticated);
    let status = crate::Core::quantfalcon_market_disconnect();
    assert_eq!(status.connection_state, "未连接");
    assert!(crate::Core::quantfalcon_market_outputs().is_empty());
}
