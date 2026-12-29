// SPDX-License-Identifier: GPL-3.0-only

use super::callback::ChannelEvent;
use super::channel::{Channel, ChannelKey, SubConnection};
use super::channel_manager::ChannelManager;
use super::endpoint::EndpointPolicy;
use super::error::TransportError;
use super::event::TransportOrigin;
use super::session_state::{SessionIdentity, SessionUpdate, TransportState};
use super::tcp::{TcpConnection, TcpOptions};
use std::io::{Read, Write};
use std::net::{IpAddr, Shutdown, SocketAddr, TcpListener, TcpStream};
use std::sync::{Arc, Mutex, Weak, mpsc};
use std::time::{Duration, Instant};

const LIMIT: Duration = Duration::from_secs(5);
const SUB0: SubConnection = SubConnection(0);
const SUB1: SubConnection = SubConnection(1);

fn options(addresses: Vec<SocketAddr>) -> TcpOptions {
    TcpOptions {
        endpoint_policy: EndpointPolicy::Configured(addresses),
        origin: TransportOrigin::TestData,
        ..TcpOptions::default()
    }
}

fn listener() -> (TcpListener, SocketAddr) {
    let ip: IpAddr = std::env::var(crate::local_values::ENV_REMOTE_TCP_TEST_BIND_IP)
        .expect("set the remote TCP test bind address to a non-loopback address assigned to this host")
        .parse()
        .unwrap();
    assert!(!ip.to_canonical().is_loopback());
    assert!(!ip.is_unspecified() && !ip.is_multicast());
    // Bind first, then use the exact bound IP and OS-assigned port as the destination.
    let listener = TcpListener::bind(SocketAddr::new(ip, 0)).unwrap();
    let address = listener.local_addr().unwrap();
    (listener, address)
}

fn observer() -> (ChannelManager, mpsc::Receiver<ChannelEvent>) {
    let (tx, rx) = mpsc::channel();
    (
        ChannelManager::new(Arc::new(move |event| {
            let _ = tx.send(event);
        })),
        rx,
    )
}

fn next_state(
    rx: &mpsc::Receiver<ChannelEvent>,
    id: SessionIdentity,
    state: TransportState,
) -> SessionUpdate {
    let deadline = Instant::now() + LIMIT;
    loop {
        let event = rx
            .recv_timeout(deadline.saturating_duration_since(Instant::now()))
            .unwrap_or_else(|error| panic!("waiting for {id:?} {state}: {error}"));
        if let ChannelEvent::State(update) = event
            && update.identity == id
        {
            assert_eq!(update.origin, TransportOrigin::TestData);
            if update.state == state {
                return update;
            }
            assert!(
                !matches!(
                    update.state,
                    TransportState::Failed | TransportState::Cancelled
                ),
                "{update:?}"
            );
        }
    }
}

fn attach(
    channel: &Channel,
    sub: SubConnection,
    listener: &TcpListener,
    rx: &mpsc::Receiver<ChannelEvent>,
) -> (TcpStream, SessionIdentity) {
    let address = listener.local_addr().unwrap();
    let id = channel.connect(sub, address).unwrap();
    assert_eq!(
        next_state(rx, id, TransportState::Connected).previous,
        TransportState::Connecting
    );
    let (peer, client_address) = listener.accept().unwrap();
    assert!(!client_address.ip().to_canonical().is_loopback());
    assert_eq!(peer.local_addr().unwrap(), address);
    peer.set_read_timeout(Some(LIMIT)).unwrap();
    peer.set_write_timeout(Some(LIMIT)).unwrap();
    eprintln!(
        "TestData TCP_CONNECTED {address} channel={} sub={} id={}",
        id.channel_key, id.subconnection_index, id.connection_id
    );
    (peer, id)
}

fn frame(payload: &[u8]) -> Vec<u8> {
    let mut bytes = vec![0x3a, 0x6c, 1, 1, 0, 0xbf];
    bytes.extend_from_slice(&(payload.len() as u16).to_le_bytes());
    bytes.extend_from_slice(payload);
    bytes
}

#[test]
fn endpoint_policy_rejects_unconfigured_destinations_before_dial() {
    let allowed = "192.0.2.1:8000".parse().unwrap();
    let mut client = TcpConnection::new(1, 0, options(vec![allowed]));
    for rejected in ["192.0.2.1:8001", "192.0.2.2:8000", "127.0.0.1:8000"] {
        let address = rejected.parse().unwrap();
        assert_eq!(
            client.begin_connect(address),
            Err(TransportError::EndpointNotConfigured(address))
        );
    }
    for invalid in [
        "0.0.0.0:8000",
        "[::]:8000",
        "255.255.255.255:8000",
        "224.1.2.3:8000",
        "[ff02::1]:8000",
        "127.0.0.1:0",
    ] {
        let address = invalid.parse().unwrap();
        let mut client = TcpConnection::new(1, 0, options(vec![address]));
        assert_eq!(
            client.begin_connect(address),
            Err(TransportError::InvalidEndpoint(address))
        );
        assert_eq!(client.state(), TransportState::Disconnected);
    }
    assert_eq!(client.endpoint(), None);
    assert!(client.take_events().is_empty());
}

#[test]
#[ignore = "requires a caller-selected local non-loopback bind address"]
fn remote_tcp_sends_and_receives_in_isolated_channel_queues() {
    let (manager, rx) = observer();
    let (l0, addr0) = listener();
    let (l1, addr1) = listener();
    let (l2, addr2) = listener();
    let a = manager
        .create(ChannelKey(10), 2, options(vec![addr0, addr1]))
        .unwrap();
    let b = manager
        .create(ChannelKey(20), 1, options(vec![addr2]))
        .unwrap();
    assert_eq!(
        a.connect(SUB1, addr2),
        Err(TransportError::EndpointNotConfigured(addr2))
    );
    assert_eq!(a.state(SUB1).unwrap(), TransportState::Disconnected);
    let (p0, id0) = attach(&a, SUB0, &l0, &rx);
    let (p1, id1) = attach(&a, SUB1, &l1, &rx);
    let (p2, id2) = attach(&b, SUB0, &l2, &rx);

    // Send and receive distinct payloads while all three sessions are open.
    for (channel, sub, peer, tag) in [
        (&a, SUB0, &p0, b"a0"),
        (&a, SUB1, &p1, b"a1"),
        (&b, SUB0, &p2, b"b0"),
    ] {
        channel.send(sub, tag).unwrap();
        let mut peer = peer;
        let mut actual = [0; 2];
        peer.read_exact(&mut actual).unwrap();
        assert_eq!(&actual, tag);
        eprintln!(
            "TestData TCP_SENT_PEER_READ channel={} sub={} bytes={}",
            channel.key().0,
            sub.0,
            actual.len()
        );

        let reply = frame(tag);
        peer.write_all(&reply[..3]).unwrap();
        peer.write_all(&reply[3..]).unwrap();
        let ChannelEvent::Frame(received) = rx.recv_timeout(LIMIT).unwrap() else {
            panic!("expected frame")
        };
        assert_eq!(received.context.origin, TransportOrigin::TestData);
        assert_eq!(received.context.channel_key, channel.key().0);
        assert_eq!(received.context.subconnection_index, u32::from(sub.0));
        assert_eq!(received.packet.bytes, reply);
        let queued = channel.frame_queue(sub).unwrap().pop().unwrap();
        assert!(Arc::ptr_eq(&queued, &received));
        eprintln!(
            "TestData TCP_RECEIVED_FRAME channel={} sub={} bytes={}",
            channel.key().0,
            sub.0,
            received.packet.bytes.len()
        );
    }
    assert_eq!(a.state(SUB0).unwrap(), TransportState::Connected);
    a.disconnect(SUB0).unwrap();
    next_state(&rx, id0, TransportState::Closed);
    assert_eq!(a.state(SUB1).unwrap(), TransportState::Connected);
    assert_eq!(b.state(SUB0).unwrap(), TransportState::Connected);
    manager.shutdown();
    let mut closed = Vec::new();
    for _ in 0..2 {
        let ChannelEvent::State(update) = rx.recv_timeout(LIMIT).unwrap() else {
            panic!("expected state")
        };
        assert_eq!(update.state, TransportState::Closed);
        assert_eq!(update.origin, TransportOrigin::TestData);
        closed.push(update.identity.connection_id);
    }
    assert!(closed.contains(&id1.connection_id) && closed.contains(&id2.connection_id));
}

#[test]
#[ignore = "requires a caller-selected local non-loopback bind address"]
fn remote_refusal_disconnect_with_pending_send_and_manual_retry() {
    const SIZE: usize = 16 << 20;
    let (manager, rx) = observer();
    let (server, address) = listener();
    let (unbound, closed_address) = listener();
    let mut config = options(vec![address, closed_address]);
    config.send_capacity = SIZE;
    let channel = manager.create(ChannelKey(30), 1, config).unwrap();

    drop(unbound);
    let refused = channel.connect(SUB0, closed_address).unwrap();
    let failure = next_state(&rx, refused, TransportState::Failed);
    assert_eq!(failure.previous, TransportState::Connecting);
    assert!(matches!(
        failure.error,
        Some(TransportError::Io {
            operation: "connect",
            kind: std::io::ErrorKind::ConnectionRefused,
            ..
        })
    ));
    assert_eq!(channel.queued_send_bytes(SUB0).unwrap(), 0);

    let (peer, id) = attach(&channel, SUB0, &server, &rx);
    assert_ne!(id.connection_id, refused.connection_id);
    assert!(matches!(
        channel.send(SUB0, &vec![0; SIZE + 1]),
        Err(TransportError::SendQueueFull { .. })
    ));
    channel.send(SUB0, &vec![0x5a; SIZE]).unwrap();
    let mut byte = [0];
    assert_eq!(peer.peek(&mut byte).unwrap(), 1);
    assert_eq!(byte, [0x5a]);
    assert!((1..SIZE).contains(&channel.queued_send_bytes(SUB0).unwrap()));
    peer.shutdown(Shutdown::Write).unwrap();
    let failure = next_state(&rx, id, TransportState::Failed);
    assert_eq!(failure.previous, TransportState::Connected);
    assert!(failure.error.unwrap().is_connection_lost());
    assert_eq!(channel.queued_send_bytes(SUB0).unwrap(), 0);
    assert_eq!(
        channel.send(SUB0, b"TestData"),
        Err(TransportError::NotConnected)
    );
    drop(peer);

    let (mut peer, retry) = attach(&channel, SUB0, &server, &rx);
    assert_ne!(id.connection_id, retry.connection_id);
    channel.send(SUB0, b"new").unwrap();
    let mut received = [0; 3];
    peer.read_exact(&mut received).unwrap();
    assert_eq!(&received, b"new");
}

#[test]
#[ignore = "requires a caller-selected local non-loopback bind address"]
fn remote_pending_attempt_can_be_cancelled_before_connected_is_published() {
    let (tx, rx) = mpsc::channel();
    let holder = Arc::new(Mutex::new(Weak::<Channel>::new()));
    let manager = ChannelManager::new(Arc::new({
        let holder = Arc::clone(&holder);
        move |event| {
            if matches!(&event, ChannelEvent::State(update) if update.state == TransportState::Connecting)
            {
                holder
                    .lock()
                    .unwrap()
                    .upgrade()
                    .unwrap()
                    .disconnect(SUB0)
                    .unwrap();
            }
            let _ = tx.send(event);
        }
    }));
    let (_server, address) = listener();
    let channel = manager
        .create(ChannelKey(40), 1, options(vec![address]))
        .unwrap();
    *holder.lock().unwrap() = Arc::downgrade(&channel);
    let id = channel.connect(SUB0, address).unwrap();
    next_state(&rx, id, TransportState::Connecting);
    let ChannelEvent::State(cancelled) = rx.recv_timeout(LIMIT).unwrap() else {
        panic!("expected cancel state")
    };
    assert_eq!(cancelled.identity, id);
    assert_eq!(cancelled.state, TransportState::Cancelled);
    assert_eq!(cancelled.error, Some(TransportError::Cancelled));
    assert_eq!(cancelled.origin, TransportOrigin::TestData);
    assert_eq!(channel.state(SUB0).unwrap(), TransportState::Cancelled);
}
