// SPDX-License-Identifier: GPL-3.0-only

use std::net::IpAddr;
use std::path::Path;

pub const TIME_TOKEN_LEN: usize = 0x20;
const MAC_FALLBACK: &str = "FFFFFFFFFFFF";
const HARDWARE_ID_PREFIX: &str = "新硬件号:";

#[cfg(quantfalcon_private_login)]
include!("../../private/credentials.rs");
#[cfg(not(quantfalcon_private_login))]
include!("public/credentials.rs");

const B64_ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct MachineFingerprint {
    /// `W+0x70` → request `+0x86` (0x20 bytes).
    pub time_token: String,
    pub adapter_mac_lower: String,
    pub adapter_mac_upper: String,
    pub bios_info: String,
    /// `GetVolumeInformationA("C:\\")` serial as lowercase hex.
    pub disk_info: String,
    pub hardware_id: String,
    pub client_id: u32,
    pub org_id: u32,
    pub channel1_md5: String,
}

impl MachineFingerprint {
    pub fn machine_string(&self) -> String {
        format!(
            "{}|{}|{}",
            self.bios_info, self.disk_info, self.adapter_mac_upper
        )
    }
}

pub fn base64_encode(data: &[u8]) -> String {
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    let mut line = 0usize;
    for chunk in data.chunks(3) {
        if line == 72 {
            out.push_str("\r\n");
            line = 0;
        }
        let b0 = chunk[0] as u32;
        let b1 = chunk.get(1).copied().unwrap_or(0) as u32;
        let b2 = chunk.get(2).copied().unwrap_or(0) as u32;
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(B64_ALPHABET[(n >> 18) as usize & 63] as char);
        out.push(B64_ALPHABET[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 {
            B64_ALPHABET[(n >> 6) as usize & 63] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            B64_ALPHABET[n as usize & 63] as char
        } else {
            '='
        });
        line += 4;
    }
    out
}

pub fn base64_decode_padded(input: &str) -> Option<Vec<u8>> {
    let bytes: Vec<u8> = input
        .bytes()
        .filter(|b| !matches!(b, b'\r' | b'\n'))
        .collect();
    if bytes.is_empty() || bytes.len() % 4 != 0 {
        return None;
    }
    let mut out = Vec::with_capacity(bytes.len() / 4 * 3);
    let mut saw_padding = false;
    for (index, chunk) in bytes.chunks(4).enumerate() {
        let last = index + 1 == bytes.len() / 4;
        let value = |c: u8| B64_ALPHABET.iter().position(|&a| a == c);
        let c0 = value(chunk[0])?;
        let c1 = value(chunk[1])?;
        let pad2 = chunk[2] == b'=';
        let pad3 = chunk[3] == b'=';
        if (pad2 || pad3) && !last {
            return None;
        }
        let c2 = if pad2 { 0 } else { value(chunk[2])? };
        let c3 = if pad3 { 0 } else { value(chunk[3])? };
        if pad2 && !pad3 {
            return None;
        }
        if pad2 || pad3 {
            saw_padding = true;
        }
        let n = (c0 << 18) | (c1 << 12) | (c2 << 6) | c3;
        out.push((n >> 16) as u8);
        if !pad2 {
            out.push((n >> 8) as u8);
        }
        if !pad3 {
            out.push(n as u8);
        }
    }
    saw_padding.then_some(out)
}

fn ascii_lowercase(text: &str) -> String {
    text.chars()
        .map(|c| if c.is_ascii_uppercase() { c.to_ascii_lowercase() } else { c })
        .collect()
}


pub fn encode_time_token(year: u16, month: u8, day: u8, hour: u8, minute: u8) -> String {
    let plain = format!("{year:04}{month:02}{day:02}{hour:02}{minute:02}");
    let encoded = base64_encode(plain.as_bytes());
    let mut bytes = encoded.into_bytes();
    let len = bytes.len();
    let mut index = 1usize;
    while index < len {
        bytes.swap(index - 1, index);
        index += 2;
    }
    if len > 1 {
        bytes.swap(0, len - 1);
    }
    String::from_utf8(bytes).unwrap_or_default()
}

pub fn parse_version(text: &str) -> i32 {
    let parts: Vec<&str> = text.split('.').collect();
    if parts.len() != 3 {
        return -1;
    }
    let parsed: Option<Vec<i32>> = parts.iter().map(|p| p.parse::<i32>().ok()).collect();
    match parsed.as_deref() {
        Some([a, b, c]) => (a * 100 + b) * 10000 + c,
        _ => -1,
    }
}

/// Client id sent at request `+0x6f`. The original PC client writes it to
/// `sys/ClientId.ini`; without that file (a fresh install) the server rejects
/// the default auto-login account with "账号密码错或非PC版账号".
pub const DEFAULT_CLIENT_ID: u32 = 996;

pub fn read_client_id(install_dir: &Path) -> u32 {
    let path = install_dir.join("sys").join("ClientId.ini");
    let Ok(text) = std::fs::read(&path) else {
        return DEFAULT_CLIENT_ID;
    };
    let decoded = encoding_rs::GBK.decode(&text).0;
    let mut in_client = false;
    for line in decoded.lines() {
        let line = line.trim();
        if line.starts_with('[') && line.ends_with(']') {
            in_client = line.eq_ignore_ascii_case("[client]");
            continue;
        }
        if !in_client {
            continue;
        }
        if let Some((key, value)) = line.split_once('=') {
            if key.trim().eq_ignore_ascii_case("id") {
                return value.trim().parse::<u32>().ok().filter(|id| *id > 0).unwrap_or(DEFAULT_CLIENT_ID);
            }
        }
    }
    DEFAULT_CLIENT_ID
}

/// Collects the machine block. Network adapter fields use the socket's local IP.
pub fn collect(local_ip: Option<IpAddr>, install_dir: &Path) -> MachineFingerprint {
    let (year, month, day, hour, minute) = local_clock();
    let adapters = platform::adapters();
    let ip_text = local_ip.map(|ip| ip.to_string()).unwrap_or_default();
    let adapter_mac_lower = platform::adapter_mac_lower(&adapters, &ip_text);
    let adapter_mac_upper = platform::adapter_mac_upper(&adapters, &ip_text);
    let registered_mac = platform::registered_adapter_mac();
    let hardware_id = format!("{HARDWARE_ID_PREFIX}|{registered_mac}");
    let time_token = encode_time_token(year, month, day, hour, minute);
    let channel1_md5 =
        super::md5::channel1_md5code(install_dir, &time_token, super::request::CLIENT_KIND);
    MachineFingerprint {
        time_token,
        adapter_mac_lower,
        adapter_mac_upper,
        bios_info: platform::bios_info(install_dir),
        disk_info: platform::disk_info(),
        hardware_id,
        client_id: read_client_id(install_dir),
        org_id: 0,
        channel1_md5,
    }
}

pub(crate) fn local_clock() -> (u16, u8, u8, u8, u8) {
    #[cfg(windows)]
    {
        let mut st: windows_sys::Win32::Foundation::SYSTEMTIME =
            unsafe { std::mem::zeroed() };
        unsafe {
            windows_sys::Win32::System::SystemInformation::GetLocalTime(&mut st);
        }
        (
            st.wYear,
            st.wMonth as u8,
            st.wDay as u8,
            st.wHour as u8,
            st.wMinute as u8,
        )
    }
    #[cfg(not(windows))]
    {
        use chrono::{Datelike, Timelike};
        let now = chrono::Local::now();
        (
            now.year().clamp(0, i32::from(u16::MAX)) as u16,
            now.month() as u8,
            now.day() as u8,
            now.hour() as u8,
            now.minute() as u8,
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AdapterEntry {
    pub description: String,
    pub mac: Vec<u8>,
    pub if_type: u32,
    pub unicast_ips: Vec<String>,
    pub pnp_pci: bool,
}

fn mac_hex(mac: &[u8], uppercase: bool) -> String {
    let mut bytes = [0u8; 6];
    for (index, slot) in bytes.iter_mut().enumerate() {
        *slot = mac.get(index).copied().unwrap_or(0);
    }
    let text: Vec<String> = bytes.iter().map(|b| format!("{b:02x}")).collect();
    let joined = text.concat();
    if uppercase {
        joined.to_ascii_uppercase()
    } else {
        joined
    }
}

#[cfg(windows)]
mod platform {
    use super::{AdapterEntry, HARDWARE_ID_PREFIX, MAC_FALLBACK, mac_hex};
    use std::path::Path;
    use windows_sys::Win32::Foundation::ERROR_BUFFER_OVERFLOW;
    use windows_sys::Win32::NetworkManagement::IpHelper::{
        GetAdaptersAddresses, GetAdaptersInfo, IP_ADAPTER_ADDRESSES_LH, IP_ADAPTER_INFO,
    };
    use windows_sys::Win32::Networking::WinSock::AF_UNSPEC;
    use windows_sys::Win32::Storage::FileSystem::GetVolumeInformationA;
    use windows_sys::Win32::Foundation::FreeLibrary;
    use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryA};
    use windows_sys::Win32::System::Registry::{
        HKEY, HKEY_LOCAL_MACHINE, KEY_READ, RegCloseKey, RegOpenKeyExA, RegQueryValueExA,
    };

    fn wide_to_string(ptr: *const u16) -> String {
        if ptr.is_null() {
            return String::new();
        }
        let mut len = 0usize;
        unsafe {
            while *ptr.add(len) != 0 {
                len += 1;
                if len > 512 {
                    break;
                }
            }
            String::from_utf16_lossy(std::slice::from_raw_parts(ptr, len))
        }
    }

    fn sockaddr_to_ip(ptr: *const u8) -> Option<String> {
        if ptr.is_null() {
            return None;
        }
        let family = unsafe { *(ptr as *const u16) };
        match family {
            2 => {
                let raw = unsafe { std::slice::from_raw_parts(ptr.add(4), 4) };
                Some(std::net::Ipv4Addr::new(raw[0], raw[1], raw[2], raw[3]).to_string())
            }
            23 => {
                let raw = unsafe { std::slice::from_raw_parts(ptr.add(8), 16) };
                let mut octets = [0u8; 16];
                octets.copy_from_slice(raw);
                Some(std::net::Ipv6Addr::from(octets).to_string())
            }
            _ => None,
        }
    }

    pub fn adapters() -> Vec<AdapterEntry> {
        let mut entries = Vec::new();
        unsafe {
            let mut size: u32 = 0;
            let first = GetAdaptersAddresses(
                AF_UNSPEC as u32,
                0x10,
                std::ptr::null(),
                std::ptr::null_mut(),
                &mut size,
            );
            if first != ERROR_BUFFER_OVERFLOW || size == 0 {
                return entries;
            }
            let words = (size as usize).div_ceil(8) + 8;
            let mut buffer: Vec<u64> = vec![0; words];
            let result = GetAdaptersAddresses(
                AF_UNSPEC as u32,
                0x10,
                std::ptr::null(),
                buffer.as_mut_ptr() as *mut IP_ADAPTER_ADDRESSES_LH,
                &mut size,
            );
            if result != 0 {
                return entries;
            }
            let mut current = buffer.as_ptr() as *const IP_ADAPTER_ADDRESSES_LH;
            while !current.is_null() {
                let adapter = &*current;
                let mut unicast_ips = Vec::new();
                let mut unicast = adapter.FirstUnicastAddress;
                while !unicast.is_null() {
                    let address = (*unicast).Address;
                    if let Some(ip) = sockaddr_to_ip(address.lpSockaddr as *const u8) {
                        unicast_ips.push(ip);
                    }
                    unicast = (*unicast).Next;
                }
                let mac_len = (adapter.PhysicalAddressLength as usize).min(8);
                entries.push(AdapterEntry {
                    description: wide_to_string(adapter.Description),
                    mac: adapter.PhysicalAddress[..mac_len].to_vec(),
                    if_type: adapter.IfType,
                    unicast_ips,
                    pnp_pci: false,
                });
                current = adapter.Next;
            }
        }
        let mut info = adapters_info();
        for adapter in &mut entries {
            if let Some(found) = info.iter_mut().find(|i| i.description == adapter.description) {
                adapter.pnp_pci = found.pnp_pci;
            }
        }
        info.clear();
        entries
    }

    pub fn adapters_info() -> Vec<AdapterEntry> {
        let mut entries = Vec::new();
        let mut size: u32 = 0;
        unsafe {
            GetAdaptersInfo(std::ptr::null_mut(), &mut size);
            if size == 0 {
                return entries;
            }
            let words = (size as usize).div_ceil(8) + 8;
            let mut buffer: Vec<u64> = vec![0; words];
            let result = GetAdaptersInfo(buffer.as_mut_ptr() as *mut IP_ADAPTER_INFO, &mut size);
            if result != 0 {
                return entries;
            }
            let mut current = buffer.as_ptr() as *const IP_ADAPTER_INFO;
            while !current.is_null() {
                let info = &*current;
                let description = info
                    .Description
                    .iter()
                    .take_while(|&&c| c != 0)
                    .map(|&c| c as u8 as char)
                    .collect::<String>();
                let adapter_name = info
                    .AdapterName
                    .iter()
                    .take_while(|&&c| c != 0)
                    .map(|&c| c as u8 as char)
                    .collect::<String>();
                let mac_len = (info.AddressLength as usize).min(8);
                entries.push(AdapterEntry {
                    description,
                    mac: info.Address[..mac_len].to_vec(),
                    if_type: info.Type,
                    unicast_ips: Vec::new(),
                    pnp_pci: adapter_name_is_pci(&adapter_name),
                });
                current = info.Next;
            }
        }
        entries
    }

    fn adapter_name_is_pci(adapter_name: &str) -> bool {
        let key_path =
            format!("SYSTEM\\CurrentControlSet\\Control\\Network\\{{4D36E972-E325-11CE-BFC1-08002BE10318}}\\{adapter_name}\\Connection");
        let Ok(key_c) = CString::new(key_path) else {
            return false;
        };
        let mut key: HKEY = std::ptr::null_mut();
        let opened =
            unsafe { RegOpenKeyExA(HKEY_LOCAL_MACHINE, key_c.as_ptr() as *const u8, 0, KEY_READ, &mut key) };
        if opened != 0 {
            return false;
        }
        let name_c = CString::new("PnpInstanceID").unwrap();
        let mut buffer = [0u8; 256];
        let mut len = buffer.len() as u32;
        let mut ty = 0u32;
        let queried = unsafe {
            RegQueryValueExA(
                key,
                name_c.as_ptr() as *const u8,
                std::ptr::null(),
                &mut ty,
                buffer.as_mut_ptr(),
                &mut len,
            )
        };
        unsafe { RegCloseKey(key) };
        if queried != 0 || len as usize > buffer.len() {
            return false;
        }
        let text = String::from_utf8_lossy(&buffer[..len as usize]);
        text.trim_matches('\0').starts_with("PCI")
    }

    use std::ffi::CString;

    pub fn adapter_mac_lower(entries: &[AdapterEntry], ip_text: &str) -> String {
        if ip_text.is_empty() {
            return String::new();
        }
        for entry in entries {
            if entry.unicast_ips.iter().any(|ip| ip == ip_text) {
                return mac_hex(&entry.mac, false);
            }
        }
        String::new()
    }

    pub fn adapter_mac_upper(entries: &[AdapterEntry], ip_text: &str) -> String {
        for entry in entries {
            if entry.description.to_uppercase().contains("PCI") || entry.if_type == 0x47 {
                if !ip_text.is_empty() && entry.unicast_ips.iter().any(|ip| ip == ip_text) {
                    return mac_hex(&entry.mac, true);
                }
            }
        }
        MAC_FALLBACK.to_string()
    }

    pub fn registered_adapter_mac() -> String {
        for entry in adapters_info() {
            if entry.pnp_pci && entry.mac.len() >= 6 {
                return mac_hex(&entry.mac, true);
            }
        }
        MAC_FALLBACK.to_string()
    }

    pub fn disk_info() -> String {
        let root = b"C:\\\0";
        let mut serial: u32 = 0;
        let ok = unsafe {
            GetVolumeInformationA(
                root.as_ptr(),
                std::ptr::null_mut(),
                0,
                &mut serial,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                0,
            )
        };
        if ok == 0 {
            String::new()
        } else {
            format!("{serial:x}")
        }
    }

    pub fn bios_info(install_dir: &Path) -> String {
        let dll = install_dir.join("GlobalCom.dll");
        let Some(dll_c) = CString::new(dll.to_string_lossy().as_bytes()).ok() else {
            return String::new();
        };
        unsafe {
            let module = LoadLibraryA(dll_c.as_ptr() as *const u8);
            if module.is_null() {
                return String::new();
            }
            let proc_name = CString::new("GetBiosInfo").unwrap();
            let proc = GetProcAddress(module, proc_name.as_ptr() as *const u8);
            if proc.is_none() {
                FreeLibrary(module);
                return String::new();
            }
            let func: unsafe extern "system" fn(*mut u8, i32) -> bool =
                std::mem::transmute(proc);
            let mut buffer = [0u8; 256];
            let ok = func(buffer.as_mut_ptr(), buffer.len() as i32);
            FreeLibrary(module);
            if !ok {
                return String::new();
            }
            let end = buffer.iter().position(|&b| b == 0).unwrap_or(buffer.len());
            String::from_utf8_lossy(&buffer[..end]).into_owned()
        }
    }

    #[allow(dead_code)]
    pub fn hardware_prefix() -> &'static str {
        HARDWARE_ID_PREFIX
    }
}

#[cfg(not(windows))]
mod platform {
    use super::{AdapterEntry, MAC_FALLBACK};
    use std::path::Path;

    pub fn adapters() -> Vec<AdapterEntry> {
        Vec::new()
    }
    pub fn adapters_info() -> Vec<AdapterEntry> {
        Vec::new()
    }
    pub fn adapter_mac_lower(_entries: &[AdapterEntry], _ip: &str) -> String {
        String::new()
    }
    pub fn adapter_mac_upper(_entries: &[AdapterEntry], _ip: &str) -> String {
        MAC_FALLBACK.to_string()
    }
    pub fn registered_adapter_mac() -> String {
        MAC_FALLBACK.to_string()
    }
    pub fn disk_info() -> String {
        String::new()
    }
    pub fn bios_info(_install_dir: &Path) -> String {
        String::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn time_token_matches_pair_and_edge_swaps() {
        let token = encode_time_token(2026, 12, 23, 10, 45);
        let plain = base64_encode(b"202612231045");
        let mut expected: Vec<u8> = plain.into_bytes();
        let mut i = 1;
        while i < expected.len() {
            expected.swap(i - 1, i);
            i += 2;
        }
        let last = expected.len() - 1;
        expected.swap(0, last);
        assert_eq!(token.as_bytes(), expected.as_slice());
        assert_eq!(token.len(), 16);
    }

    #[test]
    fn padded_base64_decode_rejects_unpadded_input() {
        assert_eq!(base64_decode_padded("ZGVtbw=="), Some(b"demo".to_vec()));
        assert_eq!(base64_decode_padded("ZGVt"), None);
        assert_eq!(base64_decode_padded("MTIzNDU2Nzg="), Some(b"12345678".to_vec()));
    }

    #[cfg(quantfalcon_private_login)]
    include!("../../private/credentials_test1.rs");

    #[test]
    fn client_id_falls_back_when_file_missing_or_invalid() {
        let base = std::env::temp_dir().join(format!(
            "qf-client-id-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        assert_eq!(read_client_id(&base), DEFAULT_CLIENT_ID);
        std::fs::create_dir_all(base.join("sys")).unwrap();
        let path = base.join("sys").join("ClientId.ini");
        std::fs::write(&path, b"[client]\r\nId=0\r\n").unwrap();
        assert_eq!(read_client_id(&base), DEFAULT_CLIENT_ID);
        std::fs::write(&path, b"[client]\r\nId=12345\r\n").unwrap();
        assert_eq!(read_client_id(&base), 12345);
        std::fs::write(&path, b"[other]\r\nId=77\r\n").unwrap();
        assert_eq!(read_client_id(&base), DEFAULT_CLIENT_ID);
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn local_clock_returns_current_date() {
        let (year, month, day, hour, minute) = local_clock();
        assert!(year >= 2024, "unexpected clock year {year}");
        assert!((1..=12).contains(&month));
        assert!((1..=31).contains(&day));
        assert!(hour < 24 && minute < 60);
    }

    #[test]
    fn version_parse_matches_func_1410b7c90() {
        assert_eq!(parse_version("1.2.3"), (1 * 100 + 2) * 10000 + 3);
        assert_eq!(parse_version("6.8"), -1);
        assert_eq!(parse_version("x.y.z"), -1);
    }
}
