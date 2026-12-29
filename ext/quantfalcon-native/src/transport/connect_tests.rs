// SPDX-License-Identifier: GPL-3.0-only
//! Deterministic connect-worker tests. All socket traffic here is loopback TestData.

use super::*;
use std::net::TcpListener;

const LIMIT: Duration = Duration::from_secs(5);

fn test_pair() -> (TcpStream, TcpStream, SocketAddr) {
    let server = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = server.local_addr().unwrap();
    let client = TcpStream::connect_timeout(&address, LIMIT).unwrap();
    let (peer, _) = server.accept().unwrap();
    peer.set_read_timeout(Some(LIMIT)).unwrap();
    (client, peer, address)
}

fn hold_result(
    connection: &mut TcpConnection,
    stream: TcpStream,
    address: SocketAddr,
) -> mpsc::Sender<()> {
    let (entered_tx, entered_rx) = mpsc::sync_channel(0);
    let (release_tx, release_rx) = mpsc::channel();
    connection
        .begin_connect_with(address, move |actual, _| {
            assert_eq!(actual, &address);
            entered_tx.send(()).unwrap();
            release_rx
                .recv_timeout(LIMIT)
                .map_err(std::io::Error::other)?;
            Ok(stream)
        })
        .unwrap();
    entered_rx.recv_timeout(LIMIT).unwrap();
    release_tx
}

#[test]
fn configured_connect_deadline_rejects_late_socket() {
    let (stream, mut peer, address) = test_pair();
    let mut connection = TcpConnection::new(
        1,
        0,
        TcpOptions {
            connect_timeout: Duration::from_millis(300),
            endpoint_policy: EndpointPolicy::Configured(vec![address]),
            ..TcpOptions::default()
        },
    );
    let release = hold_result(&mut connection, stream, address);
    assert_eq!(
        connection.wait_connected(LIMIT),
        Err(TransportError::Timeout("connect"))
    );
    assert_eq!(connection.state(), TransportState::Failed);
    assert!(matches!(
        connection.take_events().as_slice(),
        [TransportEvent::Failed { .. }]
    ));
    release.send(()).unwrap();
    assert_eq!(peer.read(&mut [0]).unwrap(), 0);
    assert_eq!(connection.poll_connect().unwrap(), TransportState::Failed);
    assert!(connection.socket_handle().is_none());
}

#[test]
fn caller_deadline_and_explicit_cancel_drop_results_and_keep_distinct_states() {
    for (cancel, expected_state) in [
        (true, TransportState::Cancelled),
        (false, TransportState::Failed),
    ] {
        let (stream, mut peer, address) = test_pair();
        let mut connection = TcpConnection::new(1, 0, TcpOptions::default());
        let release = hold_result(&mut connection, stream, address);
        if cancel {
            connection.cancel_connect();
        } else {
            assert_eq!(
                connection.wait_connected(Duration::ZERO),
                Err(TransportError::Timeout("connect"))
            );
        }
        release.send(()).unwrap();
        assert_eq!(peer.read(&mut [0]).unwrap(), 0);
        assert_eq!(connection.poll_connect().unwrap(), expected_state);
        assert!(connection.socket_handle().is_none());
        assert_eq!(
            connection.send(b"TestData"),
            Err(TransportError::NotConnected)
        );
    }
}

#[test]
fn socket_timeout_is_reported_as_connect_timeout() {
    let address = "127.0.0.1:9".parse().unwrap();
    let mut connection = TcpConnection::new(1, 0, TcpOptions::default());
    // The test connector returns an OS-shaped result without dialing this address.
    connection
        .begin_connect_with(address, |_, _| Err(ErrorKind::TimedOut.into()))
        .unwrap();
    assert_eq!(
        connection.wait_connected(LIMIT),
        Err(TransportError::Timeout("connect"))
    );
    assert_eq!(connection.state(), TransportState::Failed);
}
