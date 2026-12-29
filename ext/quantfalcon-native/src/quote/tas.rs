// SPDX-License-Identifier: GPL-3.0-only

use super::fingerprint::MachineFingerprint;
use super::request::build_login_request;
use std::net::SocketAddr;

pub const TAS_LOGIN_TYPE: u16 = 0x02a7;
pub const TAS_LOGIN_REPLY_TYPE: u16 = 0x42a7;
pub const TAS_FRAME_WORD4: u16 = 0xef00;
pub const TAS_HEADER_LEN: usize = 0x28;
pub const TAS_LOGIN_LEN: usize = 0x128;
/// The common login body is 512 bytes; the TAS login carries its first 256.
pub const TAS_BODY_LEN: usize = 0x100;
pub const TAS_LOGIN_REPLY_STATUS_OFFSET: usize = 0xc87;
pub const TAS_LOGIN_REPLY_TEXT_OFFSET: usize = 0xc8b;
/// Keepalive shared by the option, TAS and news connections (`3a 56 00 00`).
pub const KEEPALIVE: [u8; 4] = [0x3a, 0x56, 0x00, 0x00];
/// Reply to the keepalive (`3a 57 00 00`).
pub const KEEPALIVE_REPLY: [u8; 4] = [0x3a, 0x57, 0x00, 0x00];

/// TAS server nodes from `TASServer.ini` `[SERVERS] CEI_Addr*`.
pub fn tas_endpoints() -> Vec<(String, SocketAddr)> {
    super::news::ini_endpoints("TASServer.ini")
}

/// Length of a `3a 6c` frame: 8-byte header plus the u16 payload length at `+6`.
pub fn tas_frame_len(header: &[u8]) -> Option<usize> {
    if header.len() < 8 || header[0] != 0x3a || header[1] != 0x6c {
        return None;
    }
    Some(usize::from(u16::from_le_bytes([header[6], header[7]])) + 8)
}

#[cfg(quantfalcon_private_login)]
include!("../../private/tas_login.rs");
#[cfg(not(quantfalcon_private_login))]
include!("public/tas_login.rs");

/// Parses a `3a 6c a7 42` login reply. Returns `(status, text)`; status 0 means accepted.
pub fn parse_tas_login_reply(frame: &[u8]) -> Option<(u32, String)> {
    if frame.len() < 4 || frame[0] != 0x3a || frame[1] != 0x6c {
        return None;
    }
    if u16::from_le_bytes([frame[2], frame[3]]) != TAS_LOGIN_REPLY_TYPE {
        return None;
    }
    if frame.len() <= TAS_LOGIN_REPLY_STATUS_OFFSET + 4 {
        return Some((u32::MAX, "登录响应长度不足".into()));
    }
    let status = u32::from_le_bytes(
        frame[TAS_LOGIN_REPLY_STATUS_OFFSET..TAS_LOGIN_REPLY_STATUS_OFFSET + 4]
            .try_into()
            .ok()?,
    );
    let tail = &frame[TAS_LOGIN_REPLY_TEXT_OFFSET.min(frame.len())..];
    let end = tail.iter().position(|&b| b == 0).unwrap_or(tail.len());
    let text = encoding_rs::GBK.decode(&tail[..end]).0.into_owned();
    Some((status, text))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::quote::fingerprint::{MachineFingerprint, encode_time_token};

    fn sample_machine() -> MachineFingerprint {
        MachineFingerprint {
            time_token: encode_time_token(2026, 12, 28, 9, 30),
            adapter_mac_lower: "aabbccddeeff".into(),
            adapter_mac_upper: "AABBCCDDEEFF".into(),
            bios_info: "BIOS-1".into(),
            disk_info: "1a2b3c4d".into(),
            hardware_id: "新硬件号:|AABBCCDDEEFF".into(),
            client_id: 996,
            org_id: 0,
            channel1_md5: String::new(),
        }
    }

    #[cfg(quantfalcon_private_login)]
    include!("../../private/tas_login_test1.rs");
    #[test]
    #[ignore = "live server"]
    fn live_tas_login() {
        use std::io::{Read, Write};
        use std::net::TcpStream;
        use std::time::{Duration, Instant};
        let dir = super::super::live::default_install_dir();
        let login = crate::quote::autologin::load_saved_login(&dir).expect("saved login");
        let machine = crate::quote::fingerprint::collect(None, &dir);
        let frame = build_tas_login_request(login.account(), login.password(), &machine).unwrap();
        assert_eq!(frame.len(), TAS_LOGIN_LEN);
        let mut ok = false;
        for (name, addr) in tas_endpoints() {
            let started = Instant::now();
            let Ok(mut stream) = TcpStream::connect_timeout(&addr, Duration::from_millis(1500)) else {
                println!("connect {name} {addr} failed");
                continue;
            };
            let _ = stream.set_nodelay(true);
            stream.set_read_timeout(Some(Duration::from_millis(1500))).unwrap();
            stream.write_all(&frame).unwrap();
            let mut buf = Vec::new();
            let mut chunk = [0u8; 8192];
            let deadline = Instant::now() + Duration::from_secs(3);
            while Instant::now() < deadline {
                match stream.read(&mut chunk) {
                    Ok(0) => break,
                    Ok(n) => {
                        buf.extend_from_slice(&chunk[..n]);
                        if let Some(len) = tas_frame_len(&buf) {
                            if buf.len() >= len {
                                break;
                            }
                        }
                    }
                    Err(_) => break,
                }
            }
            let header: Vec<String> = buf.iter().take(12).map(|b| format!("{b:02x}")).collect();
            println!("{name} {addr} {}ms got {} bytes header {}", started.elapsed().as_millis(), buf.len(), header.join(" "));
            if let Some((status, text)) = parse_tas_login_reply(&buf) {
                println!("  status={status} text={text:?}");
                // Non-zero regions of the 3872-byte payload.
                let payload = &buf[8.min(buf.len())..];
                let mut runs: Vec<(usize, usize)> = Vec::new();
                let mut run_start: Option<usize> = None;
                for (i, b) in payload.iter().enumerate() {
                    if *b != 0 {
                        if run_start.is_none() {
                            run_start = Some(i);
                        }
                    } else if let Some(start) = run_start.take() {
                        runs.push((start + 8, i + 8));
                    }
                }
                if let Some(start) = run_start {
                    runs.push((start + 8, payload.len() + 8));
                }
                println!("  nonzero runs (frame offsets): {:?}", runs.iter().take(24).collect::<Vec<_>>());
                if status == 0 {
                    ok = true;
                    stream.set_read_timeout(Some(Duration::from_millis(1500))).unwrap();
                    stream.write_all(&KEEPALIVE).unwrap();
                    let mut reply = [0u8; 16];
                    let n = stream.read(&mut reply).unwrap_or(0);
                    println!("  keepalive reply {} bytes {:02x?}", n, &reply[..n]);
                    let n2 = stream.read(&mut reply).unwrap_or(0);
                    println!("  next read {} bytes {:02x?}", n2, &reply[..n2]);
                    break;
                }
            } else {
                println!("  not a 0x42a7 reply");
            }
        }
        assert!(ok, "no TAS server accepted the login");
    }

    #[test]
    fn tas_login_reply_reads_status_and_text_at_c87_and_c8b() {
        let mut reply = vec![0u8; 3880];
        reply[..6].copy_from_slice(&[0x3a, 0x6c, 0xa7, 0x42, 0x00, 0xef]);
        reply[6..8].copy_from_slice(&3872u16.to_le_bytes());
        assert_eq!(tas_frame_len(&reply), Some(3880));
        assert_eq!(parse_tas_login_reply(&reply), Some((0, String::new())));
        reply[0xc87..0xc8b].copy_from_slice(&1u32.to_le_bytes());
        let text = encoding_rs::GBK.encode("TAS账号无权限").0;
        reply[0xc8b..0xc8b + text.len()].copy_from_slice(&text);
        assert_eq!(parse_tas_login_reply(&reply), Some((1, "TAS账号无权限".to_owned())));
        assert_eq!(parse_tas_login_reply(&[0x3a, 0xe6, 0x02, 0x09]), None);
    }
}
