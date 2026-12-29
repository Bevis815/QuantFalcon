// SPDX-License-Identifier: GPL-3.0-only

use std::fmt;
use std::path::{Path, PathBuf};

pub const USERINFO_RECORD_SIZE: usize = 0x1d8;
pub const LEGACY_RECORD_SIZE: usize = 0x142;
pub const FIELD_LEN: usize = 64;
pub const ACCOUNT_OFFSET: usize = 0x00;
pub const PASSWORD_OFFSET: usize = 0x40;
pub const REMEMBER_OFFSET: usize = 0x80;
pub const KIND_OFFSET: usize = 0x84;
pub const FUTURESTYPE_OFFSET: usize = 0x88;
pub const SERVER_COUNT_OFFSET: usize = 0x10c;
pub const SERVER_IDS_OFFSET: usize = 0x110;
pub const MAX_SERVERS: usize = 50;
pub const RECORD_CREDENTIAL_MAX: usize = 0x1d;
pub const INI_CREDENTIAL_MAX: usize = 0x27;
const MAX_RECORDS: usize = 4096;

const B64_ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub struct SavedLogin {
    account: String,
    password: String,
    source: &'static str,
}

impl SavedLogin {
    pub fn account(&self) -> &str {
        &self.account
    }

    pub fn password(&self) -> &str {
        &self.password
    }

    pub fn source(&self) -> &'static str {
        self.source
    }
}

impl Drop for SavedLogin {
    fn drop(&mut self) {
        // Volatile writes keep the clearing operation from being optimized away.
        for byte in unsafe { self.password.as_bytes_mut() } {
            unsafe { std::ptr::write_volatile(byte, 0) };
        }
    }
}

impl fmt::Debug for SavedLogin {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SavedLogin")
            .field("source", &self.source)
            .field("account_len", &self.account.len())
            .field("password", &"<redacted>")
            .finish()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct SavedRecord {
    account: String,
    password: String,
    remember: u32,
    kind: u32,
    futurestype: u32,
    server_ids: Vec<u32>,
}

fn decode_text(bytes: &[u8]) -> String {
    match std::str::from_utf8(bytes) {
        Ok(text) => text.to_owned(),
        Err(_) => encoding_rs::GBK.decode(bytes).0.into_owned(),
    }
}

fn take_c_string(field: &[u8]) -> &[u8] {
    let end = field.iter().position(|&b| b == 0).unwrap_or(field.len());
    let mut slice = &field[..end];
    while let Some((&last, rest)) = slice.split_last() {
        if last.is_ascii_whitespace() {
            slice = rest;
        } else {
            break;
        }
    }
    while let Some((&first, rest)) = slice.split_first() {
        if first.is_ascii_whitespace() {
            slice = rest;
        } else {
            break;
        }
    }
    slice
}

fn base64_decode_lenient(input: &[u8]) -> Option<Vec<u8>> {
    let bytes: Vec<u8> = input
        .iter()
        .copied()
        .filter(|b| !matches!(b, b'\r' | b'\n' | b' ' | b'\t'))
        .collect();
    if bytes.is_empty() {
        return None;
    }
    let mut padded = bytes;
    while padded.len() % 4 != 0 {
        padded.push(b'=');
    }
    let mut out = Vec::with_capacity(padded.len() / 4 * 3);
    let groups = padded.len() / 4;
    for (index, chunk) in padded.chunks(4).enumerate() {
        let last = index + 1 == groups;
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
        let n = (c0 << 18) | (c1 << 12) | (c2 << 6) | c3;
        out.push((n >> 16) as u8);
        if !pad2 {
            out.push((n >> 8) as u8);
        }
        if !pad3 {
            out.push(n as u8);
        }
    }
    Some(out)
}

fn decoded_looks_like_text(raw: &[u8], decoded: &[u8]) -> bool {
    if decoded.is_empty() || decoded.contains(&0) {
        return false;
    }
    let ascii = decoded.iter().all(|&b| (0x20..=0x7e).contains(&b));
    let utf8 = std::str::from_utf8(decoded)
        .map(|text| text.chars().all(|c| !c.is_control()))
        .unwrap_or(false);
    // Padded Base64 is unambiguous, so GBK passwords still decode.
    ascii || utf8 || raw.ends_with(b"=")
}

fn decode_credential(field: &[u8], max_len: usize, allow_raw: bool) -> String {
    let raw = take_c_string(field);
    if raw.is_empty() {
        return String::new();
    }
    let decoded = base64_decode_lenient(raw).filter(|bytes| decoded_looks_like_text(raw, bytes));
    let mut bytes = match decoded {
        Some(bytes) => bytes,
        // Plaintext INI values such as `12345678` are themselves valid Base64
        // text, so only fall back to raw after rejecting a garbage decode.
        None if allow_raw && raw.iter().all(|&b| b >= 0x20) => raw.to_vec(),
        None => return String::new(),
    };
    bytes.truncate(max_len);
    decode_text(&bytes).trim().to_owned()
}

fn read_u32(bytes: &[u8], offset: usize) -> u32 {
    bytes
        .get(offset..offset + 4)
        .map(|chunk| u32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]))
        .unwrap_or(0)
}

fn parse_new_record(record: &[u8]) -> SavedRecord {
    let server_count = (read_u32(record, SERVER_COUNT_OFFSET) as usize).min(MAX_SERVERS);
    let mut server_ids = Vec::with_capacity(server_count);
    for index in 0..server_count {
        let offset = SERVER_IDS_OFFSET + index * 4;
        if offset + 4 > record.len() {
            break;
        }
        server_ids.push(read_u32(record, offset));
    }
    SavedRecord {
        account: decode_credential(
            &record[ACCOUNT_OFFSET..ACCOUNT_OFFSET + FIELD_LEN],
            RECORD_CREDENTIAL_MAX,
            false,
        ),
        password: decode_credential(
            &record[PASSWORD_OFFSET..PASSWORD_OFFSET + FIELD_LEN],
            RECORD_CREDENTIAL_MAX,
            false,
        ),
        remember: read_u32(record, REMEMBER_OFFSET),
        kind: read_u32(record, KIND_OFFSET),
        futurestype: read_u32(record, FUTURESTYPE_OFFSET),
        server_ids,
    }
}

fn parse_legacy_record(record: &[u8]) -> SavedRecord {
    let mut server_ids = Vec::new();
    for (index, &flag) in record[SERVER_IDS_OFFSET..].iter().take(MAX_SERVERS).enumerate() {
        if flag == 1 {
            server_ids.push(index as u32 + 2);
        }
    }
    SavedRecord {
        account: decode_credential(
            &record[ACCOUNT_OFFSET..ACCOUNT_OFFSET + FIELD_LEN],
            RECORD_CREDENTIAL_MAX,
            false,
        ),
        password: decode_credential(
            &record[PASSWORD_OFFSET..PASSWORD_OFFSET + FIELD_LEN],
            RECORD_CREDENTIAL_MAX,
            false,
        ),
        remember: read_u32(record, REMEMBER_OFFSET),
        kind: read_u32(record, KIND_OFFSET),
        futurestype: read_u32(record, FUTURESTYPE_OFFSET),
        server_ids,
    }
}

fn parse_records(bytes: &[u8], record_size: usize, legacy: bool) -> Vec<SavedRecord> {
    if bytes.len() < 4 {
        return Vec::new();
    }
    let declared = read_u32(bytes, 0) as usize;
    if declared == 0 {
        return Vec::new();
    }
    let available = (bytes.len() - 4) / record_size;
    let count = declared.min(available).min(MAX_RECORDS);
    let mut records = Vec::with_capacity(count);
    for index in 0..count {
        let start = 4 + index * record_size;
        let record = &bytes[start..start + record_size];
        records.push(if legacy {
            parse_legacy_record(record)
        } else {
            parse_new_record(record)
        });
    }
    records
}

fn parse_userinfo(bytes: &[u8]) -> Vec<SavedRecord> {
    parse_records(bytes, USERINFO_RECORD_SIZE, false)
}

fn parse_ustrainfo(bytes: &[u8]) -> Vec<SavedRecord> {
    parse_records(bytes, LEGACY_RECORD_SIZE, true)
}

fn select_record(records: &[SavedRecord], account_hint: &str) -> Option<SavedRecord> {
    let hint = account_hint.trim();
    let usable: Vec<&SavedRecord> = records
        .iter()
        .filter(|record| {
            !record.account.is_empty() && !record.password.is_empty() && record.remember != 0
        })
        .collect();
    usable
        .into_iter()
        .max_by_key(|record| {
            let hint_match = !hint.is_empty() && record.account.eq_ignore_ascii_case(hint);
            (hint_match, record.kind == 0)
        })
        .cloned()
}

fn parse_ini_text(text: &str) -> Vec<(String, String, String)> {
    let mut entries = Vec::new();
    let mut section = String::new();
    for raw_line in text.lines() {
        let line = raw_line.trim().trim_start_matches('\u{feff}').trim();
        if line.is_empty() || line.starts_with(';') || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') {
            if let Some(end) = line.find(']') {
                section = line[1..end].trim().to_ascii_lowercase();
            }
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let key = key.trim().to_ascii_lowercase();
        let mut value = value.trim();
        if value.len() >= 2 && value.starts_with('"') && value.ends_with('"') {
            value = &value[1..value.len() - 1];
        }
        entries.push((section.clone(), key, value.to_owned()));
    }
    entries
}

fn read_ini_entries(path: &Path) -> Vec<(String, String, String)> {
    match std::fs::read(path) {
        Ok(bytes) => parse_ini_text(&decode_text(&bytes)),
        Err(_) => Vec::new(),
    }
}

fn ini_value(entries: &[(String, String, String)], section: &str, key: &str) -> Option<String> {
    let section = section.to_ascii_lowercase();
    let key = key.to_ascii_lowercase();
    entries
        .iter()
        .find(|(s, k, _)| *s == section && *k == key)
        .map(|(_, _, value)| value.clone())
        .filter(|value| !value.is_empty())
}

fn ini_credential(entries: &[(String, String, String)], section: &str, key: &str) -> String {
    match ini_value(entries, section, key) {
        Some(value) => decode_credential(value.as_bytes(), INI_CREDENTIAL_MAX, true),
        None => String::new(),
    }
}

pub fn login_direct_enabled(install_dir: &Path) -> bool {
    let entries = read_ini_entries(&install_dir.join("LoginType.ini"));
    match ini_value(&entries, "LoginType", "LoginDirect") {
        Some(value) => value.trim().parse::<i32>().map(|v| v != 0).unwrap_or(true),
        None => true,
    }
}

fn system_dirs(install_dir: &Path) -> [PathBuf; 2] {
    [
        install_dir.to_path_buf(),
        install_dir.join("sys"),
    ]
}

#[cfg(quantfalcon_private_login)]
include!("../../private/defaults.rs");
#[cfg(not(quantfalcon_private_login))]
include!("public/defaults.rs");

pub fn load_saved_login(install_dir: &Path) -> Option<SavedLogin> {
    let [root, sys] = system_dirs(install_dir);
    let config_entries = read_ini_entries(&root.join("config.ini"));
    let password_entries = read_ini_entries(&root.join("PassWord.ini"));

    let mut hint = ini_credential(&config_entries, "SYSTEM", "UserName");
    if hint.is_empty() {
        hint = ini_credential(&password_entries, "SYSTEM", "UserName");
    }

    let (records, record_source) = match std::fs::read(sys.join("Userinfo.dat")) {
        Ok(bytes) => (parse_userinfo(&bytes), "sys\\Userinfo.dat"),
        Err(_) => match std::fs::read(sys.join("UStrainfo.dat")) {
            Ok(bytes) => (parse_ustrainfo(&bytes), "sys\\UStrainfo.dat"),
            Err(_) => (Vec::new(), ""),
        },
    };

    if let Some(record) = select_record(&records, &hint) {
        return Some(SavedLogin {
            account: record.account,
            password: record.password,
            source: record_source,
        });
    }

    if !hint.is_empty() {
        let candidates = [
            (
                "config.ini [SYSTEM] PassWord",
                ini_credential(&config_entries, "SYSTEM", "PassWord"),
            ),
            (
                "PassWord.ini [SYSTEM] ZJPassWord",
                ini_credential(&password_entries, "SYSTEM", "ZJPassWord"),
            ),
            (
                "PassWord.ini [SYSTEM] PassWord",
                ini_credential(&password_entries, "SYSTEM", "PassWord"),
            ),
        ];
        for (source, password) in candidates {
            if !password.is_empty() {
                return Some(SavedLogin {
                    account: hint,
                    password,
                    source,
                });
            }
        }
    }

    builtin_default_login()
}

pub fn autologin_state(install_dir: &Path) -> String {
    let direct = login_direct_enabled(install_dir);
    let [root, sys] = system_dirs(install_dir);
    let userinfo = sys.join("Userinfo.dat");
    let legacy = sys.join("UStrainfo.dat");
    let record_file = if userinfo.is_file() {
        "sys\\Userinfo.dat"
    } else if legacy.is_file() {
        "sys\\UStrainfo.dat"
    } else {
        "无用户记录文件"
    };
    let config_entries = read_ini_entries(&root.join("config.ini"));
    let password_entries = read_ini_entries(&root.join("PassWord.ini"));
    let has_ini_password = !ini_credential(&config_entries, "SYSTEM", "PassWord").is_empty()
        || !ini_credential(&password_entries, "SYSTEM", "ZJPassWord").is_empty()
        || !ini_credential(&password_entries, "SYSTEM", "PassWord").is_empty();
    let pass_keys: Vec<&str> = ["UserName", "ZJPassWord", "PassWord", "RemFirst", "ISWP"]
        .into_iter()
        .filter(|key| ini_value(&password_entries, "SYSTEM", key).is_some())
        .collect();
    format!(
        "LoginDirect={} · {} · ini密码{} · 内置默认可用 · PassWord.ini键[{}]",
        if direct { 1 } else { 0 },
        record_file,
        if has_ini_password { "有" } else { "无" },
        pass_keys.join(",")
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::quote::fingerprint::base64_encode;
    use std::sync::atomic::{AtomicU32, Ordering};

    fn encode_field(text: &str) -> [u8; FIELD_LEN] {
        let mut field = [0u8; FIELD_LEN];
        let encoded = base64_encode(text.as_bytes());
        field[..encoded.len()].copy_from_slice(encoded.as_bytes());
        field
    }

    fn new_record(
        account: &str,
        password: &str,
        remember: u32,
        kind: u32,
        futurestype: u32,
    ) -> [u8; USERINFO_RECORD_SIZE] {
        let mut record = [0u8; USERINFO_RECORD_SIZE];
        record[ACCOUNT_OFFSET..ACCOUNT_OFFSET + FIELD_LEN].copy_from_slice(&encode_field(account));
        record[PASSWORD_OFFSET..PASSWORD_OFFSET + FIELD_LEN]
            .copy_from_slice(&encode_field(password));
        record[REMEMBER_OFFSET..REMEMBER_OFFSET + 4].copy_from_slice(&remember.to_le_bytes());
        record[KIND_OFFSET..KIND_OFFSET + 4].copy_from_slice(&kind.to_le_bytes());
        record[FUTURESTYPE_OFFSET..FUTURESTYPE_OFFSET + 4]
            .copy_from_slice(&futurestype.to_le_bytes());
        record[SERVER_COUNT_OFFSET..SERVER_COUNT_OFFSET + 4].copy_from_slice(&2u32.to_le_bytes());
        record[SERVER_IDS_OFFSET..SERVER_IDS_OFFSET + 4].copy_from_slice(&7u32.to_le_bytes());
        record[SERVER_IDS_OFFSET + 4..SERVER_IDS_OFFSET + 8].copy_from_slice(&9u32.to_le_bytes());
        record
    }

    fn new_userinfo(records: &[[u8; USERINFO_RECORD_SIZE]]) -> Vec<u8> {
        let mut bytes = (records.len() as u32).to_le_bytes().to_vec();
        for record in records {
            bytes.extend_from_slice(record);
        }
        bytes
    }

    fn temp_dir(tag: &str) -> PathBuf {
        static COUNTER: AtomicU32 = AtomicU32::new(0);
        let id = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "quantfalcon-autologin-{}-{}-{}",
            std::process::id(),
            tag,
            id
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("sys")).unwrap();
        dir
    }

    #[test]
    fn userinfo_records_decode_and_require_remember_flag() {
        let alice = new_record("alice", "secret1", 1, 0, -1i32 as u32);
        let bob = new_record("bob", "secret2", 0, 0, -1i32 as u32);
        let bytes = new_userinfo(&[alice, bob]);
        let records = parse_userinfo(&bytes);
        assert_eq!(records.len(), 2);
        assert_eq!(records[0].account, "alice");
        assert_eq!(records[0].password, "secret1");
        assert_eq!(records[0].server_ids, vec![7, 9]);
        assert_eq!(records[1].account, "bob");

        let picked = select_record(&records, "bob").expect("fallback to remembered record");
        assert_eq!(picked.account, "alice");
        let picked = select_record(&records, "alice").expect("hint match");
        assert_eq!(picked.account, "alice");
        assert!(select_record(&records[1..], "bob").is_none());
    }

    #[test]
    fn hint_prefers_matching_kind_zero_record() {
        let other_kind = new_record("alice", "other", 1, 5, -1i32 as u32);
        let quote = new_record("alice", "quotepw", 1, 0, -1i32 as u32);
        let records = parse_userinfo(&new_userinfo(&[other_kind, quote]));
        let picked = select_record(&records, "alice").unwrap();
        assert_eq!(picked.password, "quotepw");
    }

    #[test]
    fn legacy_ustrainfo_records_decode_flags_into_server_ids() {
        let mut record = [0u8; LEGACY_RECORD_SIZE];
        record[..FIELD_LEN].copy_from_slice(&encode_field("olduser"));
        record[FIELD_LEN..FIELD_LEN * 2].copy_from_slice(&encode_field("oldpass"));
        record[REMEMBER_OFFSET..REMEMBER_OFFSET + 4].copy_from_slice(&1u32.to_le_bytes());
        record[SERVER_IDS_OFFSET] = 1;
        record[SERVER_IDS_OFFSET + 2] = 1;
        let mut bytes = 1u32.to_le_bytes().to_vec();
        bytes.extend_from_slice(&record);
        let records = parse_ustrainfo(&bytes);
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].account, "olduser");
        assert_eq!(records[0].password, "oldpass");
        assert_eq!(records[0].server_ids, vec![2, 4]);
    }

    #[test]
    fn ini_parser_is_case_insensitive_and_strips_quotes() {
        let entries = parse_ini_text(
            "\u{feff}[SYSTEM]\r\nUserName = \"YWxpY2U=\"\r\n; comment\r\nPassWord=plain\r\n",
        );
        assert_eq!(
            ini_value(&entries, "system", "username").as_deref(),
            Some("YWxpY2U=")
        );
        assert_eq!(
            ini_credential(&entries, "SYSTEM", "UserName"),
            "alice"
        );
        assert!(ini_value(&entries, "SYSTEM", "missing").is_none());
        assert!(base64_decode_lenient(b"YWxpY2U").is_some());
        assert!(base64_decode_lenient(b"not base64!!").is_none());
    }

    #[test]
    fn load_saved_login_uses_record_and_config_hint() {
        let dir = temp_dir("record");
        let record = new_record("alice", "secret1", 1, 0, -1i32 as u32);
        std::fs::write(dir.join("sys").join("Userinfo.dat"), new_userinfo(&[record])).unwrap();
        std::fs::write(
            dir.join("config.ini"),
            format!("[SYSTEM]\r\nUserName={}\r\n", base64_encode(b"alice")),
        )
        .unwrap();

        let saved = load_saved_login(&dir).expect("saved login");
        assert_eq!(saved.account(), "alice");
        assert_eq!(saved.password(), "secret1");
        assert_eq!(saved.source(), "sys\\Userinfo.dat");
        assert!(!format!("{saved:?}").contains("secret1"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn load_saved_login_falls_back_to_ini_password() {
        let dir = temp_dir("ini");
        std::fs::write(
            dir.join("PassWord.ini"),
            format!(
                "[SYSTEM]\r\nUserName={}\r\nZJPassWord={}\r\n",
                base64_encode(b"alice"),
                base64_encode(b"inipw")
            ),
        )
        .unwrap();
        let saved = load_saved_login(&dir).expect("ini saved login");
        assert_eq!(saved.account(), "alice");
        assert_eq!(saved.password(), "inipw");
        assert_eq!(saved.source(), "PassWord.ini [SYSTEM] ZJPassWord");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn login_direct_defaults_true_and_reads_login_type_ini() {
        let dir = temp_dir("direct");
        assert!(login_direct_enabled(&dir));
        std::fs::write(
            dir.join("LoginType.ini"),
            "[LoginType]\r\nLoginDirect=0\r\nAllowChange=0\r\n",
        )
        .unwrap();
        assert!(!login_direct_enabled(&dir));
        std::fs::write(
            dir.join("LoginType.ini"),
            "[LoginType]\r\nLoginDirect=1\r\nAllowChange=0\r\n",
        )
        .unwrap();
        assert!(login_direct_enabled(&dir));
        #[cfg(quantfalcon_private_login)]
        {
            let saved = load_saved_login(&dir).expect("compiled-in default");
            assert!(saved.source().contains("内置默认"));
            assert!(!format!("{saved:?}").contains(saved.password()));
        }
        #[cfg(not(quantfalcon_private_login))]
        assert!(load_saved_login(&dir).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(quantfalcon_private_login)]
    include!("../../private/defaults_test1.rs");

    #[test]
    fn ini_credentials_decode_base64_without_misreading_plaintext() {
        let entries = parse_ini_text(
            "[SYSTEM]\r\nUserName=MTIzNDU2Nzg=\r\nPassWord=12345678\r\n",
        );
        assert_eq!(ini_credential(&entries, "SYSTEM", "UserName"), "12345678");
        assert_eq!(ini_credential(&entries, "SYSTEM", "PassWord"), "12345678");
        assert_eq!(decode_credential(b"data", INI_CREDENTIAL_MAX, true), "data");
        assert_eq!(
            decode_credential(b"ZGVtbw==", INI_CREDENTIAL_MAX, true),
            "demo"
        );
    }
}
