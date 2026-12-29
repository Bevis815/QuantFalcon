// SPDX-License-Identifier: GPL-3.0-only
//! All socket endpoints and payloads in these tests are loopback TestData.

use super::callback::ChannelEvent;
use super::channel::{Channel, ChannelKey, SubConnection};
use super::channel_manager::ChannelManager;
use super::error::TransportError;
use super::event::TransportOrigin;
use super::session_state::{SessionIdentity, SessionUpdate, TransportState};
use super::tcp::TcpOptions;
use std::io::{Read, Write};
use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream};
use std::sync::{Arc, Barrier, Mutex, Weak, mpsc};
use std::thread;
use std::time::{Duration, Instant};

const LIMIT: Duration = Duration::from_secs(5);
const SUB0: SubConnection = SubConnection(0);
const SUB1: SubConnection = SubConnection(1);

fn observer() -> (ChannelManager, mpsc::Receiver<ChannelEvent>) {
    let (tx, rx) = mpsc::channel();
    (
        ChannelManager::new(Arc::new(move |event| {
            let _ = tx.send(event);
        })),
        rx,
    )
}

fn listener() -> (TcpListener, SocketAddr) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    (listener, addr)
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
            .unwrap();
        if let ChannelEvent::State(update) = event
            && update.identity == id
            && update.state == state
        {
            assert_eq!(update.origin, TransportOrigin::TestData);
            return update;
        }
    }
}

fn attach(
    channel: &Channel,
    sub: SubConnection,
    rx: &mpsc::Receiver<ChannelEvent>,
) -> (TcpStream, SessionIdentity) {
    let (listener, address) = listener();
    let id = channel.connect(sub, address).unwrap();
    assert_eq!(
        next_state(rx, id, TransportState::Connecting).state,
        TransportState::Connecting
    );
    assert_eq!(
        next_state(rx, id, TransportState::Connected).previous,
        TransportState::Connecting
    );
    let (peer, _) = listener.accept().unwrap();
    peer.set_read_timeout(Some(LIMIT)).unwrap();
    peer.set_write_timeout(Some(LIMIT)).unwrap();
    (peer, id)
}

fn frame(payload: &[u8]) -> Vec<u8> {
    let mut bytes = vec![0x3a, 0x6c, 1, 1, 0, 0xbf];
    bytes.extend_from_slice(&(payload.len() as u16).to_le_bytes());
    bytes.extend_from_slice(payload);
    bytes
}

#[test]
fn multiple_channels_have_independent_children_and_route_by_index() {
    let (manager, rx) = observer();
    let a = manager
        .create(ChannelKey(7), 2, TcpOptions::default())
        .unwrap();
    let b = manager
        .create(ChannelKey(8), 2, TcpOptions::default())
        .unwrap();
    assert!(Arc::ptr_eq(&a, &manager.get(ChannelKey(7)).unwrap()));
    assert!(matches!(
        manager.create(ChannelKey(7), 1, TcpOptions::default()),
        Err(TransportError::ChannelExists(7))
    ));
    assert_eq!(a.subconnection_count(), 2);
    assert_eq!(
        a.send(SubConnection(2), b"x"),
        Err(TransportError::SubConnectionNotFound(2))
    );
    assert!(matches!(
        b.connect(SUB1, "192.0.2.1:9".parse().unwrap()),
        Err(TransportError::NonLoopbackEndpoint(_))
    ));
    let (mut a0, a0_id) = attach(&a, SUB0, &rx);
    assert_eq!(a.state(SUB1).unwrap(), TransportState::Disconnected);
    let (mut a1, _) = attach(&a, SUB1, &rx);
    let (mut b0, _) = attach(&b, SUB0, &rx);
    assert_eq!(b.state(SUB1).unwrap(), TransportState::Disconnected);
    for (channel, sub, peer, data) in [
        (&a, SUB0, &mut a0, b"a0"),
        (&a, SUB1, &mut a1, b"a1"),
        (&b, SUB0, &mut b0, b"b0"),
    ] {
        channel.send(sub, data).unwrap();
        let mut actual = [0; 2];
        peer.read_exact(&mut actual).unwrap();
        assert_eq!(&actual, data);
        peer.write_all(&frame(data)).unwrap();
        let ChannelEvent::Frame(received) = rx.recv_timeout(LIMIT).unwrap() else {
            panic!("expected frame")
        };
        assert_eq!(received.context.origin, TransportOrigin::TestData);
        assert_eq!(received.context.channel_key, channel.key().0);
        assert_eq!(received.context.subconnection_index, u32::from(sub.0));
        assert_eq!(&received.packet.bytes[8..], data);
        assert!(Arc::ptr_eq(
            &received,
            &channel.frame_queue(sub).unwrap().pop().unwrap()
        ));
    }
    a.disconnect(SUB0).unwrap();
    next_state(&rx, a0_id, TransportState::Closed);
    assert_eq!(a.send(SUB0, b"x"), Err(TransportError::NotConnected));
    assert_eq!(a.state(SUB1).unwrap(), TransportState::Connected);
    assert_eq!(b.state(SUB0).unwrap(), TransportState::Connected);
}

#[test]
fn concurrent_sends_are_whole_entries_and_preserve_each_producers_order() {
    let (manager, rx) = observer();
    let channel = manager
        .create(ChannelKey(1), 1, TcpOptions::default())
        .unwrap();
    let (mut peer, _) = attach(&channel, SUB0, &rx);
    let barrier = Barrier::new(4);
    thread::scope(|scope| {
        for producer in 0..4u8 {
            let channel = &channel;
            let barrier = &barrier;
            scope.spawn(move || {
                barrier.wait();
                for sequence in 0..50u8 {
                    channel
                        .send(SUB0, &[producer, sequence, producer, sequence])
                        .unwrap();
                }
            });
        }
    });
    let mut bytes = [0; 4 * 50 * 4];
    peer.read_exact(&mut bytes).unwrap();
    let mut expected = [0; 4];
    for chunk in bytes.chunks_exact(4) {
        let producer = usize::from(chunk[0]);
        let next = expected[producer];
        assert_eq!(chunk, &[chunk[0], next, chunk[0], next]);
        expected[producer] += 1;
    }
    assert_eq!(expected, [50; 4]);
    assert_eq!(channel.queued_send_bytes(SUB0).unwrap(), 0);
}

#[test]
fn fragmented_and_coalesced_frames_are_fifo_with_shared_lifetime() {
    let (manager, rx) = observer();
    let channel = manager
        .create(ChannelKey(1), 2, TcpOptions::default())
        .unwrap();
    let (mut peer, id) = attach(&channel, SUB1, &rx);
    // Larger than READ_CHUNK, so at least one frame crosses actual reads.
    let first = frame(&vec![1; 0x2100]);
    let second = frame(b"second");
    let third = frame(b"third");
    peer.write_all(&first[..3]).unwrap();
    peer.write_all(&[&first[3..], &second, third.as_slice()].concat())
        .unwrap();
    let queue = channel.frame_queue(SUB1).unwrap();
    let mut retained = Vec::new();
    for expected in [first, second, third] {
        let ChannelEvent::Frame(callback) = rx.recv_timeout(LIMIT).unwrap() else {
            panic!("expected frame")
        };
        let queued = queue.pop().unwrap();
        assert!(Arc::ptr_eq(&queued, &callback));
        assert_eq!(callback.context.origin, TransportOrigin::TestData);
        assert_eq!(callback.context.connection_id, id.connection_id);
        assert_eq!(callback.context.subconnection_index, 1);
        assert_eq!(queued.packet.bytes, expected);
        retained.push(callback);
    }
    assert!(queue.is_empty());
    assert!(channel.frame_queue(SUB0).unwrap().is_empty());
    peer.write_all(&frame(b"retained after close")).unwrap();
    let ChannelEvent::Frame(callback) = rx.recv_timeout(LIMIT).unwrap() else {
        panic!("expected frame")
    };
    assert_eq!(queue.len(), 1);
    let weak = Arc::downgrade(&callback);
    manager.destroy(ChannelKey(1)).unwrap();
    assert!(queue.is_empty());
    assert_eq!(&callback.packet.bytes[8..], b"retained after close");
    drop(callback);
    assert!(weak.upgrade().is_none());
    assert_eq!(&retained[0].packet.bytes[8..], &[1; 0x2100]);
}

#[test]
fn closing_during_backpressured_send_clears_the_owned_suffix() {
    let (manager, rx) = observer();
    const SIZE: usize = 16 << 20;
    let channel = manager
        .create(
            ChannelKey(1),
            1,
            TcpOptions {
                send_capacity: SIZE,
                ..TcpOptions::default()
            },
        )
        .unwrap();
    let (peer, id) = attach(&channel, SUB0, &rx);
    channel.send(SUB0, &vec![0x5a; SIZE]).unwrap();
    let mut byte = [0];
    assert_eq!(peer.peek(&mut byte).unwrap(), 1);
    assert_eq!(byte, [0x5a]);
    assert!((1..SIZE).contains(&channel.queued_send_bytes(SUB0).unwrap()));
    channel.disconnect(SUB0).unwrap();
    next_state(&rx, id, TransportState::Closed);
    assert_eq!(channel.queued_send_bytes(SUB0).unwrap(), 0);
    assert_eq!(
        channel.send(SUB0, b"late"),
        Err(TransportError::NotConnected)
    );
}

#[test]
fn failed_connect_is_clean_and_allows_explicit_retry() {
    let (manager, rx) = observer();
    let channel = manager
        .create(
            ChannelKey(1),
            2,
            TcpOptions {
                connect_timeout: Duration::from_millis(500),
                ..TcpOptions::default()
            },
        )
        .unwrap();
    let (listener, address) = listener();
    drop(listener);
    let id = channel.connect(SUB0, address).unwrap();
    let failure = next_state(&rx, id, TransportState::Failed);
    assert_eq!(failure.previous, TransportState::Connecting);
    assert!(failure.error.is_some());
    assert_eq!(channel.queued_send_bytes(SUB0).unwrap(), 0);
    assert!(channel.frame_queue(SUB0).unwrap().is_empty());
    assert_eq!(
        channel.send(SUB0, b"late"),
        Err(TransportError::NotConnected)
    );
    assert_eq!(channel.state(SUB1).unwrap(), TransportState::Disconnected);
    let (_, retry) = attach(&channel, SUB0, &rx);
    assert_ne!(id.connection_id, retry.connection_id);
}

#[test]
fn concurrent_close_and_manager_shutdown_retire_all_connections() {
    let (manager, rx) = observer();
    let a = manager
        .create(ChannelKey(1), 2, TcpOptions::default())
        .unwrap();
    let b = manager
        .create(ChannelKey(2), 1, TcpOptions::default())
        .unwrap();
    let (mut a0, _) = attach(&a, SUB0, &rx);
    let (mut a1, _) = attach(&a, SUB1, &rx);
    let (mut b0, _) = attach(&b, SUB0, &rx);
    thread::scope(|scope| {
        scope.spawn(|| manager.close(ChannelKey(1)).unwrap());
        scope.spawn(|| manager.close(ChannelKey(2)).unwrap());
        scope.spawn(|| a.close());
    });
    for peer in [&mut a0, &mut a1, &mut b0] {
        assert_eq!(peer.read(&mut [0]).unwrap(), 0);
    }
    for (channel, sub) in [(&a, SUB0), (&a, SUB1), (&b, SUB0)] {
        assert_eq!(channel.state(sub).unwrap(), TransportState::Closed);
        assert_eq!(channel.send(sub, b"x"), Err(TransportError::NotConnected));
        assert!(matches!(
            channel.connect(sub, "127.0.0.1:9".parse().unwrap()),
            Err(TransportError::InvalidState(_))
        ));
    }
    manager.destroy(ChannelKey(1)).unwrap();
    let replacement = manager
        .create(ChannelKey(1), 1, TcpOptions::default())
        .unwrap();
    let (mut new_peer, _) = attach(&replacement, SUB0, &rx);
    manager.shutdown();
    assert!(manager.get(ChannelKey(1)).is_none());
    assert!(manager.get(ChannelKey(2)).is_none());
    assert_eq!(new_peer.read(&mut [0]).unwrap(), 0);
    assert!(
        manager
            .create(ChannelKey(3), 1, TcpOptions::default())
            .is_err()
    );
}

#[test]
fn manual_reconnect_starts_a_new_decoder_and_does_not_replay_old_sends() {
    let (manager, rx) = observer();
    let channel = manager
        .create(ChannelKey(1), 1, TcpOptions::default())
        .unwrap();
    let (mut peer, id) = attach(&channel, SUB0, &rx);
    let old = frame(b"incomplete");
    peer.write_all(&old[..8]).unwrap();
    peer.shutdown(Shutdown::Write).unwrap();
    let failure = next_state(&rx, id, TransportState::Failed);
    assert_eq!(failure.previous, TransportState::Connected);
    assert_eq!(failure.error, Some(TransportError::PeerClosed));
    assert!(channel.frame_queue(SUB0).unwrap().is_empty());
    assert_eq!(channel.queued_send_bytes(SUB0).unwrap(), 0);
    assert_eq!(
        channel.send(SUB0, b"do not replay"),
        Err(TransportError::NotConnected)
    );

    let (mut peer, retry) = attach(&channel, SUB0, &rx);
    assert_ne!(id.connection_id, retry.connection_id);
    let new = frame(b"new attempt");
    peer.write_all(&new).unwrap();
    let ChannelEvent::Frame(received) = rx.recv_timeout(LIMIT).unwrap() else {
        panic!("expected frame")
    };
    assert_eq!(received.context.connection_id, retry.connection_id);
    assert_eq!(received.context.origin, TransportOrigin::TestData);
    assert_eq!(received.packet.bytes, new);
    channel.send(SUB0, b"new").unwrap();
    let mut actual = [0; 3];
    peer.read_exact(&mut actual).unwrap();
    assert_eq!(&actual, b"new");
}

#[test]
fn callback_can_close_its_own_channel_without_blocking() {
    let holder = Arc::new(Mutex::new(Weak::<Channel>::new()));
    let (tx, rx) = mpsc::channel();
    let manager = ChannelManager::new(Arc::new({
        let holder = Arc::clone(&holder);
        move |event| {
            if matches!(event, ChannelEvent::Frame(_)) {
                holder.lock().unwrap().upgrade().unwrap().close();
            }
            let _ = tx.send(event);
        }
    }));
    let channel = manager
        .create(ChannelKey(1), 1, TcpOptions::default())
        .unwrap();
    *holder.lock().unwrap() = Arc::downgrade(&channel);
    let (mut peer, id) = attach(&channel, SUB0, &rx);
    peer.write_all(&frame(b"callback closes channel")).unwrap();
    let ChannelEvent::Frame(retained) = rx.recv_timeout(LIMIT).unwrap() else {
        panic!("expected frame")
    };
    next_state(&rx, id, TransportState::Closed);
    assert_eq!(retained.context.origin, TransportOrigin::TestData);
    assert!(channel.frame_queue(SUB0).unwrap().is_empty());
}

#[test]
fn callback_can_cancel_connect_before_socket_is_published() {
    let holder = Arc::new(Mutex::new(Weak::<Channel>::new()));
    let (tx, rx) = mpsc::channel();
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
    let channel = manager
        .create(ChannelKey(1), 1, TcpOptions::default())
        .unwrap();
    *holder.lock().unwrap() = Arc::downgrade(&channel);
    let (_listener, address) = listener();
    let id = channel.connect(SUB0, address).unwrap();
    next_state(&rx, id, TransportState::Connecting);
    let ChannelEvent::State(update) = rx.recv_timeout(LIMIT).unwrap() else {
        panic!("expected state")
    };
    assert_eq!(update.identity, id);
    assert_eq!(update.previous, TransportState::Connecting);
    assert_eq!(update.state, TransportState::Cancelled);
    assert_eq!(update.error, Some(TransportError::Cancelled));
    assert_eq!(update.origin, TransportOrigin::TestData);
    assert_eq!(channel.state(SUB0).unwrap(), TransportState::Cancelled);
    assert_eq!(
        channel.send(SUB0, b"late"),
        Err(TransportError::NotConnected)
    );
}
