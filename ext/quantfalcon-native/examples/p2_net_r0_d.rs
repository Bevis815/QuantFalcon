// SPDX-License-Identifier: GPL-3.0-only
//! Device A: exercises the production transport against the controlled device B.

use std::error::Error;
use std::io;
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4};
use std::sync::{Arc, Mutex, Weak, mpsc};
use std::thread;
use std::time::{Duration, Instant};
use quantfalcon_native::transport::callback::ChannelEvent;
use quantfalcon_native::transport::channel::{Channel, ChannelKey, SubConnection};
use quantfalcon_native::transport::channel_manager::ChannelManager;
use quantfalcon_native::transport::endpoint::EndpointPolicy;
use quantfalcon_native::transport::error::TransportError;
use quantfalcon_native::transport::event::{TransportEvent, TransportOrigin};
use quantfalcon_native::transport::session_state::{
    SessionIdentity, SessionUpdate, TransportState,
};
use quantfalcon_native::transport::tcp::{READ_CHUNK, TcpConnection, TcpOptions};

type Result<T> = std::result::Result<T, Box<dyn Error>>;
const LIMIT: Duration = Duration::from_secs(15);
const BULK: usize = 32 << 20;
const SPLIT: usize = 0x2100;
const _: () = assert!(SPLIT > READ_CHUNK);

const ROUTES: [(&str, u32, u16); 3] = [("a0", 10, 0), ("a1", 10, 1), ("b0", 20, 0)];

fn check(condition: bool, message: impl Into<String>) -> Result<()> {
    if condition {
        Ok(())
    } else {
        Err(io::Error::other(message.into()).into())
    }
}

fn token(run: &str, route: &str, action: &str) -> Vec<u8> {
    format!("TestData/{run}/{route}/{action}\n").into_bytes()
}

fn frame(run: &str, route: &str, action: &str) -> Vec<u8> {
    let mut body = token(run, route, action);
    if action == "split" {
        body.resize(SPLIT, 0x5a);
    }
    let mut bytes = vec![0x3a, 0x6c, 1, 1, 0, 0xbf];
    bytes.extend_from_slice(&(body.len() as u16).to_le_bytes());
    bytes.extend_from_slice(&body);
    bytes
}

fn evidence(run: &str, route: &str, event: &str, details: impl std::fmt::Display) {
    println!("{event} origin=TestData role=client run={run} route={route} {details}");
}

fn lan(ip: Ipv4Addr) -> bool {
    (ip.is_private() || ip.is_link_local()) && !ip.is_loopback()
}

fn parse(args: &[String]) -> Result<(Ipv4Addr, SocketAddrV4, &str)> {
    let [a_ip, endpoint, run] = args else {
        return Err(io::Error::other(
            "usage: p2_net_r0_d <device-A-IP> <device-B-IP:port> <run-id>",
        )
        .into());
    };
    let a: Ipv4Addr = a_ip.parse()?;
    let b: SocketAddrV4 = endpoint.parse()?;
    check(
        lan(a) && lan(*b.ip()) && a != *b.ip() && b.port() != 0,
        "use distinct LAN IPv4 addresses and an explicit port",
    )?;
    check(
        (1..=64).contains(&run.len())
            && run
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_'),
        "run-id must be 1–64 ASCII letters, digits, hyphens or underscores",
    )?;
    Ok((a, b, run))
}

fn options(endpoint: SocketAddr) -> TcpOptions {
    TcpOptions {
        connect_timeout: Duration::from_secs(5),
        origin: TransportOrigin::TestData,
        endpoint_policy: EndpointPolicy::Configured(vec![endpoint]),
        ..TcpOptions::default()
    }
}

fn state(
    rx: &mpsc::Receiver<ChannelEvent>,
    id: SessionIdentity,
    expected: TransportState,
) -> Result<SessionUpdate> {
    let deadline = Instant::now() + LIMIT;
    loop {
        let event = rx.recv_timeout(deadline.saturating_duration_since(Instant::now()))?;
        if let ChannelEvent::State(update) = &event
            && update.identity == id
        {
            check(
                update.origin == TransportOrigin::TestData,
                "unexpected state origin",
            )?;
            if update.state == expected {
                return Ok(update.clone());
            }
            check(
                update.state == TransportState::Connecting,
                format!("unexpected state: {update:?}"),
            )?;
        } else {
            return Err(io::Error::other(format!(
                "unexpected event while waiting for {id:?}: {event:?}"
            ))
            .into());
        }
    }
}

fn attach(
    channel: &Channel,
    sub: SubConnection,
    endpoint: SocketAddr,
    rx: &mpsc::Receiver<ChannelEvent>,
    run: &str,
    route: &str,
) -> Result<SessionIdentity> {
    let id = channel.connect(sub, endpoint)?;
    let update = state(rx, id, TransportState::Connected)?;
    check(
        update.previous == TransportState::Connecting,
        "missing Connecting transition",
    )?;
    evidence(
        run,
        route,
        "TCP_CONNECTED",
        format_args!(
            "channel={} sub={} id={}",
            id.channel_key, id.subconnection_index, id.connection_id
        ),
    );
    channel.send(sub, &token(run, route, "hello"))?;
    Ok(id)
}

fn expect_frame(
    event: ChannelEvent,
    channel: &Channel,
    id: SessionIdentity,
    run: &str,
    route: &str,
    action: &str,
) -> Result<()> {
    let ChannelEvent::Frame(received) = event else {
        return Err(
            io::Error::other(format!("expected {route}/{action} frame, got {event:?}")).into(),
        );
    };
    let context = &received.context;
    check(
        context.origin == TransportOrigin::TestData
            && context.connection_id == id.connection_id
            && context.channel_key == id.channel_key
            && context.subconnection_index == id.subconnection_index,
        format!("misrouted frame: {context:?}"),
    )?;
    check(
        received.packet.bytes == frame(run, route, action),
        format!("wrong frame bytes: {route}/{action}"),
    )?;
    let sub = SubConnection(id.subconnection_index.try_into()?);
    let queued = channel
        .frame_queue(sub)?
        .pop()
        .ok_or_else(|| io::Error::other("missing queued frame"))?;
    check(
        Arc::ptr_eq(&queued, &received),
        "callback/FIFO identity mismatch",
    )?;
    evidence(
        run,
        route,
        "TCP_RECEIVED_FRAME",
        format_args!(
            "frame={action} bytes={} id={}",
            received.packet.bytes.len(),
            id.connection_id
        ),
    );
    // The test peer only sends a response after reading our exact hello.
    if matches!(action, "complete" | "retry") {
        evidence(
            run,
            route,
            "TCP_SENT_PEER_READ",
            "basis=peer_replied_after_validating_hello",
        );
    }
    channel.send(sub, &token(run, route, action))?;
    Ok(())
}

fn channels(endpoint: SocketAddr, run: &str) -> Result<()> {
    let (tx, rx) = mpsc::channel();
    let registry = ChannelManager::new(Arc::new(move |event| {
        let _ = tx.send(event);
    }));
    let a = registry.create(ChannelKey(10), 2, options(endpoint))?;
    let b = registry.create(ChannelKey(20), 1, options(endpoint))?;
    let route_channel = |index| if index < 2 { &a } else { &b };
    let mut identities = Vec::new();
    for (index, (route, _, sub)) in ROUTES.into_iter().enumerate() {
        identities.push(attach(
            route_channel(index),
            SubConnection(sub),
            endpoint,
            &rx,
            run,
            route,
        )?);
    }
    // Events can interleave between sessions; each session must preserve FIFO.
    let mut counts = [0; 3];
    for _ in 0..6 {
        let event = rx.recv_timeout(LIMIT)?;
        let ChannelEvent::Frame(received) = &event else {
            return Err(io::Error::other(format!("expected frame, got {event:?}")).into());
        };
        let index = identities
            .iter()
            .position(|id| id.connection_id == received.context.connection_id)
            .ok_or_else(|| io::Error::other("unknown connection id"))?;
        let action = ["complete", "split"]
            .get(counts[index])
            .ok_or_else(|| io::Error::other("duplicate frame"))?;
        expect_frame(
            event,
            route_channel(index),
            identities[index],
            run,
            ROUTES[index].0,
            action,
        )?;
        counts[index] += 1;
    }
    check(
        counts == [2; 3],
        "not all three routes delivered both frames",
    )?;
    let closed = state(&rx, identities[0], TransportState::Failed)?;
    check(
        closed
            .error
            .as_ref()
            .is_some_and(TransportError::is_connection_lost),
        format!("unexpected disconnect: {closed:?}"),
    )?;
    evidence(
        run,
        "a0",
        "SESSION_DISCONNECTED",
        format_args!(
            "id={} cause={:?}",
            identities[0].connection_id, closed.error
        ),
    );
    for (index, (route, key, sub)) in ROUTES.into_iter().enumerate() {
        let channel = route_channel(index);
        let expected = if index == 0 {
            TransportState::Failed
        } else {
            TransportState::Connected
        };
        check(
            channel.state(SubConnection(sub))? == expected,
            "one session disconnected an unrelated route",
        )?;
        check(
            channel.frame_queue(SubConnection(sub))?.is_empty(),
            "unexpected queued frame after FIFO verification",
        )?;
        evidence(
            run,
            route,
            "CHANNEL_ISOLATION",
            format_args!("channel={key} sub={sub} frames=2 state={expected}"),
        );
    }
    let retry = attach(&a, SubConnection(0), endpoint, &rx, run, "a0-retry")?;
    check(
        retry.connection_id != identities[0].connection_id,
        "manual retry reused session id",
    )?;
    expect_frame(rx.recv_timeout(LIMIT)?, &a, retry, run, "a0-retry", "retry")?;
    // Wait for B to acknowledge reading the receipt before tearing down channels.
    let ChannelEvent::Frame(confirmed) = rx.recv_timeout(LIMIT)? else {
        return Err(io::Error::other("missing retry receipt confirmation").into());
    };
    check(
        confirmed.context.connection_id == retry.connection_id
            && confirmed.context.channel_key == retry.channel_key
            && confirmed.context.subconnection_index == retry.subconnection_index
            && confirmed.context.origin == TransportOrigin::TestData
            && confirmed.packet.bytes == frame(run, "a0-retry", "done"),
        "invalid retry receipt confirmation",
    )?;
    evidence(
        run,
        "a0-retry",
        "SESSION_RECONNECTED",
        format_args!(
            "old_id={} new_id={} receipt_confirmed=true",
            identities[0].connection_id, retry.connection_id
        ),
    );
    registry.shutdown();
    Ok(())
}

fn pressure(endpoint: SocketAddr, run: &str) -> Result<bool> {
    let mut config = options(endpoint);
    config.send_capacity = BULK;
    let mut tcp = TcpConnection::new(30, 0, config);
    tcp.connect(endpoint)?;
    tcp.send(&token(run, "pressure", "hello"))?;
    tcp.flush_within(LIMIT)?;
    let ready = tcp.receive_frames_within(LIMIT)?;
    check(ready.iter().any(|event| matches!(event, TransportEvent::Frame { context, frame: packet }
        if context.origin == TransportOrigin::TestData && packet.bytes == frame(run, "pressure", "ready"))), "missing pressure readiness frame")?;
    let timed_out = tcp.receive_frames_within(Duration::from_millis(150));
    check(
        timed_out == Err(TransportError::Timeout("receive"))
            && tcp.state() == TransportState::Connected,
        "expected read timeout on an established connection",
    )?;
    evidence(
        run,
        "pressure",
        "RECEIVE_TIMEOUT",
        "no_frame_150ms state=Connected",
    );

    // The direct flush is not budget-limited. If it returns a pending suffix,
    // its write loop necessarily hit WouldBlock. Peer does not read this bulk.
    let start = tcp.bytes_sent();
    let written = tcp.send(&vec![0x5a; BULK])?;
    let pending = tcp.queued_send_bytes();
    check(
        written + pending == BULK && tcp.bytes_sent() - start == written as u64,
        "send counters disagree",
    )?;
    let would_block = pending != 0;
    let short_write = would_block && written != 0;
    evidence(
        run,
        "pressure",
        "WRITE_PRESSURE",
        format_args!(
            "requested={BULK} local_written={written} queued={pending} would_block={would_block} partial_drain={short_write}"
        ),
    );
    let deadline = Instant::now() + LIMIT;
    while tcp.state() == TransportState::Connected {
        check(
            Instant::now() < deadline,
            "server did not disconnect the pressure session",
        )?;
        if let Err(error) = tcp.poll() {
            check(
                error.is_connection_lost(),
                format!("unexpected I/O error: {error}"),
            )?;
        }
        thread::sleep(Duration::from_millis(2));
    }
    check(
        tcp.state() == TransportState::Failed
            && tcp.queued_send_bytes() == 0
            && tcp.send(b"TestData") == Err(TransportError::NotConnected),
        "disconnect did not clear the send queue",
    )?;
    let discarded = u64::try_from(BULK)? - (tcp.bytes_sent() - start);
    evidence(
        run,
        "pressure",
        "SESSION_DISCONNECTED",
        format_args!("queued_initial={pending} queued_after=0 discarded_unwritten={discarded}"),
    );
    Ok(short_write && discarded != 0)
}

fn cancel(endpoint: SocketAddr, run: &str) -> Result<()> {
    let (tx, rx) = mpsc::channel();
    let holder = Arc::new(Mutex::new(Weak::<Channel>::new()));
    let registry = ChannelManager::new(Arc::new({
        let holder = Arc::clone(&holder);
        move |event| {
            if matches!(&event, ChannelEvent::State(update) if update.state == TransportState::Connecting)
                && let Some(channel) = holder.lock().unwrap().upgrade()
            {
                let _ = channel.disconnect(SubConnection(0));
            }
            let _ = tx.send(event);
        }
    }));
    let channel = registry.create(ChannelKey(40), 1, options(endpoint))?;
    *holder.lock().unwrap() = Arc::downgrade(&channel);
    let id = channel.connect(SubConnection(0), endpoint)?;
    let update = state(&rx, id, TransportState::Cancelled)?;
    check(
        update.previous == TransportState::Connecting
            && update.error == Some(TransportError::Cancelled),
        "connection was not cancelled during Connecting",
    )?;
    evidence(
        run,
        "cancel",
        "CONNECT_CANCELLED",
        format_args!("id={} connected_not_published=true", id.connection_id),
    );
    Ok(())
}

fn main() -> Result<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let (local, remote, run) = parse(&args)?;
    let host = std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .unwrap_or_else(|_| "unknown".into());
    evidence(
        run,
        "run",
        "START",
        format_args!("host={host:?} expected_client_ip={local} endpoint={remote}"),
    );
    channels(remote.into(), run)?;
    let pressure_observed = pressure(remote.into(), run)?;
    cancel(remote.into(), run)?;
    check(
        pressure_observed,
        "partial drain, WouldBlock or discarded unwritten data was not observed",
    )?;
    evidence(run, "run", "COMPLETE", "all_client_wire_checks_passed=true");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_data_frame_fixture_has_exact_length_and_forces_multiple_reads() {
        for action in ["complete", "split", "retry", "ready", "done"] {
            let bytes = frame("test", "a0", action);
            assert_eq!(
                usize::from(u16::from_le_bytes([bytes[6], bytes[7]])) + 8,
                bytes.len()
            );
            assert_eq!(
                &bytes[8..8 + token("test", "a0", action).len()],
                token("test", "a0", action)
            );
            assert_eq!(bytes.len() > READ_CHUNK, action == "split");
        }
    }

    #[test]
    fn requires_explicit_distinct_lan_addresses_and_valid_run_id() {
        let args = |a: &str, b: &str, run: &str| [a.into(), b.into(), run.into()];
        assert!(parse(&[]).is_err());
        assert!(parse(&args("192.168.10.1", "192.168.10.2:40000", "run-1")).is_ok());
        assert!(parse(&args("192.168.10.1", "192.168.10.1:40000", "run-1")).is_err());
        assert!(parse(&args("192.168.10.1", "127.0.0.1:40000", "run-1")).is_err());
        assert!(parse(&args("192.168.10.1", "192.168.10.2:0", "run-1")).is_err());
        assert!(parse(&args("192.168.10.1", "192.168.10.2:40000", "two words")).is_err());
    }
}
