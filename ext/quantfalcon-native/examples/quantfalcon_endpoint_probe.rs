// SPDX-License-Identifier: GPL-3.0-only
//! One explicit TCP endpoint, one attempt, and no application writes.

use std::fmt;
use std::io::{self, ErrorKind, Write};
use std::net::SocketAddr;
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};
use std::thread;
use std::time::{Duration, Instant, SystemTime};
use quantfalcon_native::transport::callback::ChannelEvent;
use quantfalcon_native::transport::channel::{ChannelKey, SubConnection};
use quantfalcon_native::transport::channel_manager::ChannelManager;
use quantfalcon_native::transport::endpoint::EndpointPolicy;
use quantfalcon_native::transport::error::TransportError;
use quantfalcon_native::transport::session_state::TransportState;
use quantfalcon_native::transport::tcp::TcpOptions;

const USAGE: &str = "quantfalcon_endpoint_probe --endpoint IP:PORT [--timeout-ms 5000] [--hold-ms 3000]\nPress Enter to cancel and close the connection.";
const SUB: SubConnection = SubConnection(0);
const TICK: Duration = Duration::from_millis(20);
const STATUS_GRACE: Duration = Duration::from_secs(2);

#[derive(Debug)]
struct Config {
    endpoint: SocketAddr,
    timeout: Duration,
    hold: Duration,
}

fn parse(args: &[String]) -> Result<Config, String> {
    let mut endpoint = None;
    let mut timeout_ms = None;
    let mut hold_ms = None;
    for pair in args.chunks(2) {
        let [flag, value] = pair else {
            return Err(format!("missing value for {}", pair[0]));
        };
        match flag.as_str() {
            "--endpoint" if endpoint.is_none() => {
                endpoint = Some(
                    value
                        .parse::<SocketAddr>()
                        .map_err(|_| "expected IP:PORT (no hostname)")?,
                );
            }
            "--timeout-ms" if timeout_ms.is_none() => {
                let value = value.parse::<u64>().map_err(|_| "invalid --timeout-ms")?;
                if value == 0 {
                    return Err("--timeout-ms must be positive".into());
                }
                timeout_ms = Some(value);
            }
            "--hold-ms" if hold_ms.is_none() => {
                hold_ms = Some(value.parse::<u64>().map_err(|_| "invalid --hold-ms")?);
            }
            _ => return Err(format!("unknown or duplicate argument: {flag}")),
        }
    }
    let endpoint = endpoint.ok_or("--endpoint is required")?;
    if endpoint.port() == 0 {
        return Err("target port must be positive".into());
    }
    Ok(Config {
        endpoint,
        timeout: Duration::from_millis(timeout_ms.unwrap_or(5000)),
        hold: Duration::from_millis(hold_ms.unwrap_or(3000)),
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Outcome {
    Passed,
    TimedOut,
    Refused,
    RemoteClosed,
    Cancelled,
    Failed,
}

impl Outcome {
    fn label(self) -> &'static str {
        match self {
            Self::Passed => "PASSED",
            Self::TimedOut => "CONNECT_TIMEOUT",
            Self::Refused => "CONNECTION_REFUSED",
            Self::RemoteClosed => "REMOTE_CLOSED",
            Self::Cancelled => "CANCELLED",
            Self::Failed => "FAILED",
        }
    }

    fn from_failure(previous: TransportState, error: Option<&TransportError>) -> Self {
        match (previous, error) {
            (TransportState::Connecting, Some(TransportError::Timeout("connect"))) => {
                Self::TimedOut
            }
            (
                TransportState::Connecting,
                Some(TransportError::Io {
                    kind: ErrorKind::ConnectionRefused,
                    ..
                }),
            ) => Self::Refused,
            (
                TransportState::Connected,
                Some(
                    TransportError::PeerClosed
                    | TransportError::Io {
                        kind: ErrorKind::ConnectionReset,
                        ..
                    },
                ),
            ) => Self::RemoteClosed,
            _ => Self::Failed,
        }
    }
}

struct Log<'a, W> {
    out: &'a mut W,
    endpoint: SocketAddr,
    id: Option<u64>,
    started: Instant,
    connected: Option<Instant>,
}

impl<W: Write> Log<'_, W> {
    fn event(&mut self, at: Instant, name: &str, detail: fmt::Arguments<'_>) -> io::Result<()> {
        let id = self.id.map_or_else(|| "-".into(), |id| id.to_string());
        write!(
            self.out,
            "{name} endpoint={} connection_id={id} elapsed_ms={}",
            self.endpoint,
            at.saturating_duration_since(self.started).as_millis(),
        )?;
        if let Some(connected) = self.connected {
            write!(
                self.out,
                " connect_ms={} held_ms={}",
                connected.duration_since(self.started).as_millis(),
                at.saturating_duration_since(connected).as_millis()
            )?;
        }
        writeln!(self.out, " {detail}")?;
        self.out.flush()
    }
}

#[derive(Clone, Copy)]
enum LocalStop {
    HoldElapsed,
    Cancel,
    MissingConnectEvent,
}

impl LocalStop {
    fn reason(self) -> &'static str {
        match self {
            Self::HoldElapsed => "HOLD_ELAPSED",
            Self::Cancel => "OPERATOR_CANCEL",
            Self::MissingConnectEvent => "CONNECT_STATUS_DEADLINE",
        }
    }
}

fn probe(config: &Config, cancel: &AtomicBool, out: &mut impl Write) -> io::Result<Outcome> {
    let mut log = Log {
        out,
        endpoint: config.endpoint,
        id: None,
        started: Instant::now(),
        connected: None,
    };
    let unix_ms = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    log.event(
        log.started,
        "PROBE_START",
        format_args!(
            "unix_ms={unix_ms} timeout_ms={} hold_ms={} scope=TCP_ONLY",
            config.timeout.as_millis(),
            config.hold.as_millis()
        ),
    )?;
    let outcome = run_session(config, cancel, &mut log)?;
    let connected = log.connected.is_some();
    log.event(
        Instant::now(),
        "PROBE_COMPLETE",
        format_args!(
            "outcome={} tcp_connected={connected} application_bytes_sent=0 login_tested=false",
            outcome.label()
        ),
    )?;
    Ok(outcome)
}

fn run_session(
    config: &Config,
    cancel: &AtomicBool,
    log: &mut Log<'_, impl Write>,
) -> io::Result<Outcome> {
    if cancel.load(Ordering::Acquire) {
        return Ok(Outcome::Cancelled);
    }
    let (tx, rx) = mpsc::channel();
    let manager = ChannelManager::new(Arc::new(move |event| {
        if let ChannelEvent::State(update) = event {
            let _ = tx.send((Instant::now(), update));
        }
    }));
    let channel = manager
        .create(
            ChannelKey(1),
            1,
            TcpOptions {
                endpoint_policy: EndpointPolicy::Configured(vec![config.endpoint]),
                connect_timeout: config.timeout,
                send_capacity: 0,
                ..TcpOptions::default()
            },
        )
        .map_err(io::Error::other)?;
    let frames = channel.frame_queue(SUB).map_err(io::Error::other)?;
    log.started = Instant::now();
    let id = match channel.connect(SUB, config.endpoint) {
        Ok(id) => id,
        Err(error) => {
            log.event(
                Instant::now(),
                "TCP_CONNECTION_FAILED",
                format_args!("phase=start error={error:?}"),
            )?;
            return Ok(Outcome::Failed);
        }
    };
    log.id = Some(id.connection_id);
    let mut stopping = None;
    loop {
        // Discard unsolicited frames without logging payloads or invoking business routing.
        while frames.pop().is_some() {}
        let now = Instant::now();
        if stopping.is_none() {
            let stop = if cancel.load(Ordering::Acquire) {
                Some(LocalStop::Cancel)
            } else if log
                .connected
                .is_some_and(|then| then.elapsed() >= config.hold)
            {
                Some(LocalStop::HoldElapsed)
            } else if log.connected.is_none()
                && log.started.elapsed() >= config.timeout.saturating_add(STATUS_GRACE)
            {
                Some(LocalStop::MissingConnectEvent)
            } else {
                None
            };
            if let Some(stop) = stop {
                channel.disconnect(SUB).map_err(io::Error::other)?;
                stopping = Some((stop, now));
            }
        }
        let (at, update) = match rx.recv_timeout(TICK) {
            Ok(value) => value,
            Err(mpsc::RecvTimeoutError::Timeout) => {
                if stopping.is_some_and(|(_, at)| at.elapsed() >= STATUS_GRACE) {
                    log.event(
                        Instant::now(),
                        "TCP_CONNECTION_FAILED",
                        format_args!("phase=shutdown reason=MISSING_TERMINAL_EVENT"),
                    )?;
                    return Ok(Outcome::Failed);
                }
                continue;
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                return Err(io::Error::other("session observer disconnected"));
            }
        };
        debug_assert_eq!(update.identity, id);
        match update.state {
            TransportState::Connecting => {
                log.event(at, "TCP_CONNECTING", format_args!("state=Connecting"))?
            }
            TransportState::Connected => {
                log.connected = Some(at);
                log.event(
                    at,
                    "TCP_CONNECTED",
                    format_args!("state=Connected scope=TCP_ONLY"),
                )?;
            }
            TransportState::Failed => {
                let result = Outcome::from_failure(update.previous, update.error.as_ref());
                let name = if result == Outcome::RemoteClosed {
                    "TCP_REMOTE_CLOSED"
                } else {
                    "TCP_CONNECTION_FAILED"
                };
                log.event(
                    at,
                    name,
                    format_args!(
                        "state=Failed previous={} reason={} error={:?}",
                        update.previous,
                        result.label(),
                        update.error
                    ),
                )?;
                return Ok(result);
            }
            TransportState::Closed | TransportState::Cancelled => {
                let stop = stopping.map(|(stop, _)| stop).unwrap_or(LocalStop::Cancel);
                log.event(
                    at,
                    "TCP_LOCAL_CLOSED",
                    format_args!("state={} reason={}", update.state, stop.reason()),
                )?;
                return Ok(match stop {
                    LocalStop::HoldElapsed if update.state == TransportState::Closed => {
                        Outcome::Passed
                    }
                    LocalStop::Cancel => Outcome::Cancelled,
                    _ => Outcome::Failed,
                });
            }
            TransportState::Disconnected => {}
        }
    }
}

fn main() -> ExitCode {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args.as_slice() == ["--help"] || args.as_slice() == ["-h"] {
        println!("{USAGE}");
        return ExitCode::SUCCESS;
    }
    let config = match parse(&args) {
        Ok(config) => config,
        Err(error) => {
            eprintln!("{error}\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    let cancel = Arc::new(AtomicBool::new(false));
    if let Err(error) = thread::Builder::new()
        .name("probe-cancel-input".into())
        .spawn({
            let cancel = Arc::clone(&cancel);
            move || {
                // EOF from redirected input does not cancel unattended runs.
                if io::stdin()
                    .read_line(&mut String::new())
                    .is_ok_and(|n| n != 0)
                {
                    cancel.store(true, Ordering::Release);
                }
            }
        })
    {
        eprintln!("unable to start cancellation input: {error}");
        return ExitCode::FAILURE;
    }
    match probe(&config, &cancel, &mut io::stdout().lock()) {
        Ok(Outcome::Passed) => ExitCode::SUCCESS,
        Ok(Outcome::Cancelled) => ExitCode::from(130),
        Ok(_) => ExitCode::FAILURE,
        Err(error) => {
            eprintln!("probe error: {error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;
    use std::net::{Shutdown, TcpListener};

    fn fixture() -> (TcpListener, Config) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let config = Config {
            endpoint: listener.local_addr().unwrap(),
            timeout: Duration::from_secs(2),
            hold: Duration::from_millis(100),
        };
        (listener, config)
    }

    #[test]
    fn hold_then_local_close_sends_zero_application_bytes() {
        let (listener, config) = fixture();
        let peer = thread::spawn(move || {
            let (mut peer, _) = listener.accept().unwrap();
            peer.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
            let mut got = Vec::new();
            peer.read_to_end(&mut got).unwrap();
            assert!(got.is_empty());
        });
        let mut log = Vec::new();
        let started = Instant::now();
        let result = probe(&config, &AtomicBool::new(false), &mut log).unwrap();
        assert_eq!(result, Outcome::Passed);
        assert!(started.elapsed() >= config.hold);
        let log = String::from_utf8(log).unwrap();
        for event in [
            "PROBE_START",
            "TCP_CONNECTING",
            "TCP_CONNECTED",
            "TCP_LOCAL_CLOSED",
            "PROBE_COMPLETE",
        ] {
            assert!(log.lines().any(|line| line.starts_with(event)));
        }
        assert!(log.contains("application_bytes_sent=0"));
        peer.join().unwrap();
    }

    #[test]
    fn peer_close_and_local_cancellation_are_distinct() {
        for locally_cancel in [false, true] {
            let (listener, mut config) = fixture();
            config.hold = Duration::from_secs(2);
            let cancel = Arc::new(AtomicBool::new(false));
            let peer = thread::spawn({
                let cancel = Arc::clone(&cancel);
                move || {
                    let (mut peer, _) = listener.accept().unwrap();
                    peer.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
                    if locally_cancel {
                        cancel.store(true, Ordering::Release);
                    } else {
                        peer.shutdown(Shutdown::Write).unwrap();
                    }
                    let mut got = Vec::new();
                    peer.read_to_end(&mut got).unwrap();
                    assert!(got.is_empty());
                }
            });
            let mut log = Vec::new();
            let result = probe(&config, &cancel, &mut log).unwrap();
            let (expected, event) = if locally_cancel {
                (Outcome::Cancelled, "TCP_LOCAL_CLOSED")
            } else {
                (Outcome::RemoteClosed, "TCP_REMOTE_CLOSED")
            };
            assert_eq!(result, expected);
            assert!(String::from_utf8(log).unwrap().contains(event));
            peer.join().unwrap();
        }
    }

    #[test]
    fn timeout_refusal_and_argument_validation() {
        assert_eq!(
            Outcome::from_failure(
                TransportState::Connecting,
                Some(&TransportError::Timeout("connect"))
            ),
            Outcome::TimedOut
        );
        assert_eq!(
            Outcome::from_failure(
                TransportState::Connecting,
                Some(&TransportError::io(
                    "connect",
                    &ErrorKind::ConnectionRefused.into()
                ))
            ),
            Outcome::Refused
        );
        let args = ["--endpoint".into(), "127.0.0.1:9000".into()];
        let config = parse(&args).unwrap();
        assert_eq!(config.hold, Duration::from_secs(3));
        assert_eq!(config.timeout, Duration::from_secs(5));
        assert!(parse(&[args.clone(), args].concat()).is_err());
        assert!(parse(&[]).is_err());
    }
}
