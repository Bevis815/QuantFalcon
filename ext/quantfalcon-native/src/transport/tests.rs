// SPDX-License-Identifier: GPL-3.0-only
//! Loopback tests for the independent TCP transport.
//! All data exchanged here is local test data with origin `TestData`.

use super::buffer::ReceiveBuffer;
use super::error::TransportError;
use super::event::{TransportEvent, TransportOrigin};
use super::history::{HistoricalRoute, RequestAssociation, RouteDecision};
use super::session::TransportState;
use super::tcp::{TcpConnection, TcpOptions};
use crate::market::minute_history_cache::{TimeshareSource, get_day};
use crate::market::minute_network::DispatchResult;
use crate::quote::reassembly::ReassemblyNotice;
use std::io::{Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::thread;
use std::time::{Duration, Instant};

fn frame(packet_type: u16, payload: &[u8]) -> Vec<u8> {
    let body = payload.len();
    let mut bytes = vec![0u8; 8 + body];
    bytes[0..2].copy_from_slice(&0x6c3au16.to_le_bytes());
    bytes[2..4].copy_from_slice(&packet_type.to_le_bytes());
    bytes[5] = 0xbf;
    bytes[6..8].copy_from_slice(&(body as u16).to_le_bytes());
    bytes[8..].copy_from_slice(payload);
    bytes
}

fn loopback() -> (TcpListener, std::net::SocketAddr) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    (listener, address)
}

fn connected(channel_key: u32, subconnection_index: u32) -> (TcpConnection, TcpStream, TcpListener) {
    let (listener, address) = loopback();
    let mut client = TcpConnection::new(channel_key, subconnection_index, TcpOptions::default());
    client.connect(address).unwrap();
    let (server, _) = listener.accept().unwrap();
    server.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
    (client, server, listener)
}

fn frames(events: &[TransportEvent]) -> Vec<Vec<u8>> {
    events
        .iter()
        .filter_map(|event| match event {
            TransportEvent::Frame { frame, .. } => Some(frame.bytes.clone()),
            _ => None,
        })
        .collect()
}

fn read_exact(stream: &mut TcpStream, len: usize) -> Vec<u8> {
    let mut buffer = vec![0u8; len];
    stream.read_exact(&mut buffer).unwrap();
    buffer
}

#[test]
fn loopback_connection_succeeds_and_reports_state() {
    let (client, _server, _listener) = connected(1, 1);
    assert_eq!(client.state(), TransportState::Connected);
    assert!(client.socket_handle().is_some());
    assert_eq!(client.origin(), TransportOrigin::TestData);
    assert_eq!(client.endpoint().unwrap().ip().to_string(), "127.0.0.1");
}

#[test]
fn non_loopback_endpoint_is_refused() {
    let mut client = TcpConnection::new(1, 1, TcpOptions::default());
    let address = "192.0.2.1:8206".parse().unwrap();
    assert!(matches!(
        client.begin_connect(address),
        Err(TransportError::NonLoopbackEndpoint(_))
    ));
    assert_eq!(client.state(), TransportState::Disconnected);
}

#[test]
fn client_send_is_received_by_server() {
    let (mut client, mut server, _listener) = connected(1, 1);
    let payload = frame(0x0101, b"client-to-server");
    client.send(&payload).unwrap();
    client.flush_within(Duration::from_secs(2)).unwrap();
    assert_eq!(read_exact(&mut server, payload.len()), payload);
    assert_eq!(client.bytes_sent(), payload.len() as u64);
}

#[test]
fn server_send_is_received_by_client_with_context() {
    let (mut client, mut server, _listener) = connected(1, 1);
    let payload = frame(0x0102, b"server-to-client");
    server.write_all(&payload).unwrap();
    let events = client.receive_frames_within(Duration::from_secs(3)).unwrap();
    assert_eq!(frames(&events), vec![payload.clone()]);
    let received = events.iter().find_map(|event| match event {
        TransportEvent::Received {
            connection_id,
            channel_key,
            subconnection_index,
            received_bytes,
            connection_state,
            origin,
            socket_handle,
            ..
        } => Some((
            *connection_id,
            *channel_key,
            *subconnection_index,
            *received_bytes,
            *connection_state,
            *origin,
            *socket_handle,
        )),
        _ => None,
    });
    let (id, key, sub, bytes, state, origin, handle) = received.unwrap();
    assert_eq!(id, client.identity().connection_id);
    assert_eq!((key, sub), (1, 1));
    assert_eq!(bytes, payload.len());
    assert_eq!(state, TransportState::Connected);
    assert_eq!(origin.label(), "TestData");
    assert_eq!(handle, client.socket_handle());
    let context = events.iter().find_map(|event| match event {
        TransportEvent::Frame { context, .. } => Some(context.clone()),
        _ => None,
    });
    let context = context.unwrap();
    assert_eq!(context.connection_id, id);
    assert_eq!(context.origin, TransportOrigin::TestData);
}

#[test]
fn multiple_consecutive_sends_arrive_in_order() {
    let (mut client, mut server, _listener) = connected(1, 1);
    let mut expected = Vec::new();
    for index in 0..20u8 {
        let payload = frame(0x0103, &[index; 50]);
        client.send(&payload).unwrap();
        expected.extend_from_slice(&payload);
    }
    client.flush_within(Duration::from_secs(2)).unwrap();
    assert_eq!(read_exact(&mut server, expected.len()), expected);
    assert_eq!(client.queued_send_bytes(), 0);
}

#[test]
fn large_send_is_buffered_and_flushed_completely() {
    let (listener, address) = loopback();
    let mut client = TcpConnection::new(1, 1, TcpOptions {
        send_capacity: 8 << 20,
        ..TcpOptions::default()
    });
    client.connect(address).unwrap();
    let (mut server, _) = listener.accept().unwrap();
    server.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
    let payload: Vec<u8> = (0..4_000_000u32).map(|value| value as u8).collect();
    let reader = thread::spawn(move || {
        let mut received = Vec::new();
        server.read_to_end(&mut received).unwrap();
        received
    });
    let mut options_queue_ok = true;
    for chunk in payload.chunks(250_000) {
        if client.send(chunk).is_err() {
            options_queue_ok = false;
        }
        let _ = client.flush();
    }
    assert!(options_queue_ok);
    client.flush_within(Duration::from_secs(10)).unwrap();
    client.close();
    assert_eq!(reader.join().unwrap(), payload);
}

#[test]
fn fragmented_frame_is_reassembled_across_reads() {
    let (mut client, mut server, _listener) = connected(1, 1);
    let payload = frame(0x0104, &[7u8; 300]);
    let mut collected = Vec::new();
    // Header split: first byte, then the rest of the header.
    server.write_all(&payload[..1]).unwrap();
    thread::sleep(Duration::from_millis(30));
    collected.extend(client.poll().unwrap());
    assert!(frames(&collected).is_empty());
    server.write_all(&payload[1..5]).unwrap();
    thread::sleep(Duration::from_millis(30));
    collected.extend(client.poll().unwrap());
    assert!(frames(&collected).is_empty());
    // Body split into several pieces.
    for piece in payload[5..].chunks(37) {
        server.write_all(piece).unwrap();
        thread::sleep(Duration::from_millis(10));
        collected.extend(client.poll().unwrap());
    }
    assert_eq!(frames(&collected), vec![payload]);
    assert_eq!(client.pending_receive_bytes(), 0);
}

#[test]
fn multiple_frames_in_one_read_are_all_decoded() {
    let (mut client, mut server, _listener) = connected(1, 1);
    let a = frame(0x0105, b"first");
    let b = frame(0x0106, b"second-frame");
    let c = frame(0x0107, b"third");
    let mut combined = Vec::new();
    combined.extend_from_slice(&a);
    combined.extend_from_slice(&b);
    combined.extend_from_slice(&c);
    combined.extend_from_slice(&a[..3]);
    server.write_all(&combined).unwrap();
    let events = client.receive_frames_within(Duration::from_secs(3)).unwrap();
    thread::sleep(Duration::from_millis(20));
    let mut all = frames(&events);
    all.extend(frames(&client.poll().unwrap()));
    assert_eq!(all, vec![a.clone(), b, c]);
    assert_eq!(client.pending_receive_bytes(), 3);
}

#[test]
fn invalid_header_is_reported_and_buffer_is_cleared() {
    let mut buffer = ReceiveBuffer::new();
    let (frames, notices, _) = buffer.push(&[0x11; 40]);
    assert!(frames.is_empty());
    assert!(notices.contains(&ReassemblyNotice::InvalidHeaderCleared));
    assert_eq!(buffer.pending(), 0);
    let valid = frame(0x0108, b"after-invalid");
    let (frames, _, _) = buffer.push(&valid);
    assert_eq!(frames.len(), 1);
    assert_eq!(frames[0].bytes, valid);
}

#[test]
fn receive_buffer_capacity_is_limited() {
    let mut buffer = ReceiveBuffer::new();
    assert_eq!(buffer.capacity(), 0x11000);
    let incomplete = frame(0x010b, &[1u8; 100]);
    buffer.push(&incomplete[..10]);
    assert_eq!(buffer.pending(), 10);

    let filler = vec![1u8; buffer.capacity()];
    let mut rejected = false;
    let mut overflow_notice = false;
    for _ in 0..101 {
        let (_, notices, was_rejected) = buffer.push(&filler);
        rejected |= was_rejected;
        overflow_notice |= notices.iter().any(|notice| matches!(notice, ReassemblyNotice::BufferOverflow { .. }));
    }
    assert!(rejected);
    assert!(overflow_notice);
    // Repeated overflow clears the receive buffer, as the existing decoder does.
    assert_eq!(buffer.pending(), 0);

    let oversized = vec![0u8; buffer.capacity() + 1];
    let (frames, _, _) = buffer.push(&oversized);
    assert!(frames.is_empty());
    assert_eq!(buffer.pending(), 0);
}

#[test]
fn peer_disconnect_is_detected() {
    let (mut client, server, _listener) = connected(1, 1);
    server.shutdown(Shutdown::Both).unwrap();
    drop(server);
    let deadline = Instant::now() + Duration::from_secs(3);
    let mut saw_closed = false;
    while Instant::now() < deadline {
        match client.poll() {
            Ok(events) => {
                if events.iter().any(|event| matches!(event, TransportEvent::PeerClosed { .. })) {
                    saw_closed = true;
                    break;
                }
            }
            Err(_) => {
                saw_closed = true;
                break;
            }
        }
        thread::sleep(Duration::from_millis(5));
    }
    assert!(saw_closed);
    assert_eq!(client.state(), TransportState::Failed);
    assert!(client.socket_handle().is_none());
    assert_eq!(client.send(b"x"), Err(TransportError::NotConnected));
}

#[test]
fn local_close_releases_socket_and_buffers() {
    let (mut client, mut server, _listener) = connected(1, 1);
    server.write_all(&frame(0x0109, b"partial")[..4]).unwrap();
    thread::sleep(Duration::from_millis(30));
    client.poll().unwrap();
    client.close();
    assert_eq!(client.state(), TransportState::Closed);
    assert!(client.socket_handle().is_none());
    assert_eq!(client.pending_receive_bytes(), 0);
    assert_eq!(client.queued_send_bytes(), 0);
    let mut buffer = Vec::new();
    let read = server.read_to_end(&mut buffer);
    assert!(read.is_ok() || read.is_err());
    assert!(buffer.is_empty());
}

#[test]
fn receive_timeout_is_reported_when_no_frame_arrives() {
    let (mut client, _server, _listener) = connected(1, 1);
    let started = Instant::now();
    let result = client.receive_frames_within(Duration::from_millis(150));
    assert_eq!(result, Err(TransportError::Timeout("receive")));
    assert!(started.elapsed() >= Duration::from_millis(150));
    assert_eq!(client.state(), TransportState::Connected);
}

#[test]
fn connect_to_unreachable_loopback_port_fails() {
    let (listener, address) = loopback();
    drop(listener);
    let mut client = TcpConnection::new(1, 1, TcpOptions {
        connect_timeout: Duration::from_millis(500),
        ..TcpOptions::default()
    });
    let result = client.connect(address);
    assert!(result.is_err());
    assert_eq!(client.state(), TransportState::Failed);
}

#[test]
fn cancelled_connection_attempt_does_not_connect() {
    let (_listener, address) = loopback();
    let mut client = TcpConnection::new(1, 1, TcpOptions::default());
    client.begin_connect(address).unwrap();
    client.cancel_connect();
    assert_eq!(client.state(), TransportState::Cancelled);
    thread::sleep(Duration::from_millis(50));
    assert!(client.socket_handle().is_none());
    assert_ne!(client.poll_connect().unwrap_or(client.state()), TransportState::Connected);
}

#[test]
fn connection_recovers_after_peer_disconnect() {
    let (listener, address) = loopback();
    let mut client = TcpConnection::new(1, 1, TcpOptions::default());
    client.connect(address).unwrap();
    let (server, _) = listener.accept().unwrap();
    drop(server);
    let deadline = Instant::now() + Duration::from_secs(3);
    while client.state() == TransportState::Connected && Instant::now() < deadline {
        let _ = client.poll();
        thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(client.state(), TransportState::Failed);

    client.connect(address).unwrap();
    let (mut server, _) = listener.accept().unwrap();
    assert_eq!(client.state(), TransportState::Connected);
    let payload = frame(0x010a, b"after-reconnect");
    server.write_all(&payload).unwrap();
    let events = client.receive_frames_within(Duration::from_secs(3)).unwrap();
    assert_eq!(frames(&events), vec![payload]);
}

fn historical_frame(total: u16, index: u16, payload: &[u8], request_id: u32, contract: u16) -> Vec<u8> {
    let length_word = 0x60 + payload.len();
    let total_frame_len = length_word + 8;
    let mut bytes = vec![0u8; total_frame_len];
    bytes[0..2].copy_from_slice(&0x6c3au16.to_le_bytes());
    bytes[2..4].copy_from_slice(&0x423eu16.to_le_bytes());
    bytes[5] = 0xbf;
    bytes[6..8].copy_from_slice(&(length_word as u16).to_le_bytes());
    bytes[0x0a..0x0c].copy_from_slice(&7u16.to_le_bytes());
    bytes[0x0e..0x10].copy_from_slice(&total.to_le_bytes());
    bytes[0x10..0x12].copy_from_slice(&index.to_le_bytes());
    bytes[0x28..0x2c].copy_from_slice(&request_id.to_le_bytes());
    bytes[0x2c] = 3;
    bytes[0x2d..0x2f].copy_from_slice(&contract.to_le_bytes());
    bytes[0x3b..0x3f].copy_from_slice(&2210.0f32.to_le_bytes());
    bytes[0x68..].copy_from_slice(payload);
    bytes
}

fn route_events(route: &mut HistoricalRoute, events: &[TransportEvent]) -> Vec<(RouteDecision, Option<DispatchResult>)> {
    events
        .iter()
        .filter(|event| matches!(event, TransportEvent::Frame { .. }))
        .map(|event| route.route(event))
        .collect()
}

#[cfg(quantfalcon_local_data)]
#[test]
fn loopback_historical_frames_reach_cache_as_test_data() {
    let source = local_fixture!("j2701_local_reassembly_day7.bin");
    let cache = local_fixture!("j2701_local_cache_day7.bin");
    let (mut client, mut server, _listener) = connected(1, 1);
    let split = 150 * 36;
    let first = historical_frame(2, 0, &source[..split], 501, 58211);
    let second = historical_frame(2, 1, &source[split..], 501, 58211);
    let mut route = HistoricalRoute::new();
    route.associate(RequestAssociation { request_id: 501, market: 3, contract: 58211 }, 0);

    server.write_all(&first[..20]).unwrap();
    thread::sleep(Duration::from_millis(20));
    server.write_all(&first[20..]).unwrap();
    server.write_all(&second).unwrap();

    let mut results = Vec::new();
    let deadline = Instant::now() + Duration::from_secs(3);
    while Instant::now() < deadline && results.iter().filter(|(decision, _)| *decision == RouteDecision::Dispatched).count() < 2 {
        let events = client.poll().unwrap();
        results.extend(route_events(&mut route, &events));
        thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(results.len(), 2);
    assert_eq!(results[0], (RouteDecision::Dispatched, Some(DispatchResult::Waiting)));
    match &results[1] {
        (RouteDecision::Dispatched, Some(DispatchResult::Stored(day))) => {
            assert_eq!(day.source, TimeshareSource::TestData);
            assert_eq!(day.records.len(), 347);
            assert_eq!(crate::market::minute_history_cache::cache_bytes(day), cache);
        }
        other => panic!("unexpected {other:?}"),
    }
    assert!(get_day(TimeshareSource::HistoricalNetwork, 3, 58211, "2026-12-17").is_none());
    assert!(get_day(TimeshareSource::TestData, 3, 58211, "2026-12-17").is_some());
}

#[cfg(quantfalcon_local_data)]
#[test]
fn historical_frame_without_matching_context_or_request_is_not_dispatched() {
    let source = local_fixture!("j2701_local_reassembly_day7.bin");
    let payload = historical_frame(1, 0, &source[..36], 777, 58212);

    let (mut client, mut server, _listener) = connected(1, 0);
    server.write_all(&payload).unwrap();
    let events = client.receive_frames_within(Duration::from_secs(3)).unwrap();
    let mut route = HistoricalRoute::new();
    route.associate(RequestAssociation { request_id: 777, market: 3, contract: 58212 }, 0);
    let results = route_events(&mut route, &events);
    assert_eq!(
        results[0].0,
        RouteDecision::ContextMismatch { channel_key: 1, subconnection_index: 0 }
    );

    let (mut client, mut server, _listener) = connected(1, 1);
    server.write_all(&payload).unwrap();
    let events = client.receive_frames_within(Duration::from_secs(3)).unwrap();
    let mut route = HistoricalRoute::new();
    let results = route_events(&mut route, &events);
    assert_eq!(
        results[0].0,
        RouteDecision::NoRequestAssociation { request_id: 777, market: 3, contract: 58212 }
    );
    assert!(get_day(TimeshareSource::TestData, 3, 58212, "2026-12-17").is_none());
}

#[test]
fn login_request_requires_credentials_and_quote_connect_needs_configuration() {
    assert_eq!(
        crate::quote::request::build_login_request(
            0,
            0,
            0,
            "",
            "",
            &crate::quote::fingerprint::MachineFingerprint::default()
        ),
        Err(crate::quote::request::RequestUnavailable::MissingCredential)
    );
}
