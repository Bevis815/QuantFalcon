#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Device B: explicit, one-run LAN listener for synthetic TestData.

No package installation or QuantFalcon files are required. No socket is created unless
the program is run with all required options.
"""

import argparse
from contextlib import ExitStack
import ipaddress
import platform
import re
import socket
import struct
import time


LAN = tuple(map(ipaddress.IPv4Network, ("10.0.0.0/8", "172.16.0.0/12", "192.168.0.0/16", "169.254.0.0/16")))
ROUTES = (("a0", 10, 0), ("a1", 10, 1), ("b0", 20, 0))
TIMEOUT = 15
PRESSURE_SILENCE = 2.0
SPLIT = 0x2100


def lan_ip(value):
    ip = ipaddress.IPv4Address(value)
    if not any(ip in network for network in LAN):
        raise argparse.ArgumentTypeError("expected a private or link-local LAN IPv4 address")
    return str(ip)


def token(run, route, action):
    return f"TestData/{run}/{route}/{action}\n".encode("ascii")


def frame(run, route, action):
    body = token(run, route, action)
    if action == "split":
        body = body.ljust(SPLIT, b"Z")
    return b"\x3a\x6c\x01\x01\x00\xbf" + struct.pack("<H", len(body)) + body


def expect(stream, expected):
    data = bytearray()
    while len(data) < len(expected):
        part = stream.recv(len(expected) - len(data))
        if not part:
            raise RuntimeError("EOF before complete TestData token")
        data.extend(part)
    if data != expected:
        raise RuntimeError("unexpected TestData token")


def evidence(run, route, event, details):
    print(f"{event} origin=TestData role=server run={run} route={route} {details}", flush=True)


def accept_peer(server, a_ip, stack):
    stream, addr = server.accept()
    stack.enter_context(stream)
    if addr[0] != a_ip:
        raise RuntimeError(f"unexpected peer {addr[0]}; expected {a_ip}")
    stream.settimeout(TIMEOUT)
    stream.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
    return stream, addr


def attach(server, a_ip, stack, run, route):
    stream, (ip, port) = accept_peer(server, a_ip, stack)
    hello = token(run, route, "hello")
    expect(stream, hello)
    evidence(run, route, "TCP_CONNECTED", f"accepted_peer={ip}:{port}")
    evidence(run, route, "TCP_SENT_PEER_READ", f"hello_bytes={len(hello)} exact_match=true")
    return stream


def run_test(server, a_ip, run):
    with ExitStack() as stack:
        streams = {route: attach(server, a_ip, stack, run, route) for route, _, _ in ROUTES}
        for route, _, _ in ROUTES:
            stream = streams[route]
            stream.sendall(frame(run, route, "complete"))
            fragmented = frame(run, route, "split")
            stream.sendall(fragmented[:3])
            time.sleep(0.025)
            stream.sendall(fragmented[3:])

        for route, key, sub in ROUTES:
            for action in ("complete", "split"):
                expect(streams[route], token(run, route, action))
                evidence(run, route, "TCP_RECEIVED_FRAME", f"frame={action} bytes={len(frame(run, route, action))} client_receipt_read=true")
            evidence(run, route, "CHANNEL_ISOLATION", f"channel={key} sub={sub} two_exact_receipts_on_same_stream=true")

        first = streams["a0"]
        first.shutdown(socket.SHUT_WR)
        if first.recv(1) != b"":
            raise RuntimeError("unexpected bytes after a0 receipts")
        evidence(run, "a0", "SESSION_DISCONNECTED", "server_sent_fin=true client_eof_observed=true")
        first.close()

        retry = attach(server, a_ip, stack, run, "a0-retry")
        retry.sendall(frame(run, "a0-retry", "retry"))
        expect(retry, token(run, "a0-retry", "retry"))
        evidence(run, "a0-retry", "TCP_RECEIVED_FRAME", "frame=retry client_receipt_read=true")
        evidence(run, "a0-retry", "SESSION_RECONNECTED", "new_accept=true client_receipt_read=true")
        retry.sendall(frame(run, "a0-retry", "done"))

        pressure = attach(server, a_ip, stack, run, "pressure")
        pressure.sendall(frame(run, "pressure", "ready"))
        # Intentionally do not read payload or send another frame. Client
        # observes receive timeout and then fills its TCP send window.
        started = time.monotonic()
        time.sleep(PRESSURE_SILENCE)
        pressure.shutdown(socket.SHUT_WR)
        evidence(run, "pressure", "RECEIVE_TIMEOUT", f"server_silence_ms={int(1000 * (time.monotonic() - started))}")
        evidence(run, "pressure", "SESSION_DISCONNECTED", "server_sent_fin=true peer_bulk_not_read=true")

        server.settimeout(6)
        try:
            cancelled, addr = accept_peer(server, a_ip, stack)
        except TimeoutError:
            # Cancellation may beat the dial entirely. No application receipt
            # or completed TCP handshake is required for that outcome.
            evidence(run, "cancel", "CANCEL_OBSERVATION", "no_accept_within_6s=true")
        else:
            if cancelled.recv(1) != b"":
                raise RuntimeError("unexpected payload on cancelled attempt")
            evidence(run, "cancel", "CANCEL_OBSERVATION", f"accepted_peer={addr[0]}:{addr[1]} peer_eof_without_payload=true")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bind-ip", required=True, type=lan_ip, help="device B's assigned LAN IPv4")
    parser.add_argument("--peer-ip", required=True, type=lan_ip, help="device A's LAN IPv4")
    parser.add_argument("--port", required=True, type=int)
    parser.add_argument("--run-id", required=True)
    args = parser.parse_args()
    if args.bind_ip == args.peer_ip or not 1 <= args.port <= 65535:
        parser.error("use distinct devices and an explicit port from 1 to 65535")
    if not re.fullmatch(r"[A-Za-z0-9_-]{1,64}", args.run_id):
        parser.error("invalid run-id")

    with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as server:
        server.bind((args.bind_ip, args.port))
        server.listen(4)
        server.settimeout(90)
        evidence(args.run_id, "run", "LISTENING", f"host={platform.node()!r} endpoint={args.bind_ip}:{args.port} expected_peer={args.peer_ip}")
        run_test(server, args.peer_ip, args.run_id)
        evidence(args.run_id, "run", "COMPLETE", "all_server_wire_checks_passed=true")


if __name__ == "__main__":
    main()
