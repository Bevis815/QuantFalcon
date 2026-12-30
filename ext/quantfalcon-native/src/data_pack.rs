// SPDX-License-Identifier: GPL-3.0-only
//! Encrypted bundled data payload (`data.qfdat`).
//!
//! The installer scripts pack the local QuantFalcon data directory (servers,
//! saved login files, code tables, history, ...) into a single ChaCha20
//! payload next to the executable. On first start the payload is unpacked
//! into a per-user directory and `install_home` points every module there.
//!
//! This keeps plain files out of the install directory; it is obfuscation,
//! not a secret store, because the key is part of the client binary.
//!
//! Payload layout: `QFPACK01` magic, 16-byte pack id, 12-byte nonce, then the
//! encrypted stream of entries: `u16 path_len` (0 ends the archive), UTF-8
//! relative path with `/` separators, `u64 size`, `size` file bytes.

use std::fs::{self, File};
use std::io::{BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};

const MAGIC: &[u8; 8] = b"QFPACK01";
const PAYLOAD_NAME: &str = "data.qfdat";
const MARKER_NAME: &str = ".pack-id";
const HEADER_LEN: usize = 8 + 16 + 12;
const MAX_PATH_LEN: usize = 4096;

/// 32-byte payload key, stored as two XOR halves.
const KEY_A: [u8; 32] = [
    0x52, 0x6d, 0x0f, 0x0f, 0xdd, 0xf0, 0x3f, 0xc3, 0x44, 0x3c, 0xfc, 0x4b, 0xe7, 0x4a, 0x90, 0x0c,
    0x05, 0x7d, 0xbf, 0x49, 0xd5, 0x3e, 0x6c, 0xc9, 0xb2, 0xb3, 0x86, 0x28, 0xe6, 0x3d, 0x36, 0xe1,
];
const KEY_B: [u8; 32] = [
    0x04, 0xc7, 0x91, 0xf1, 0x1f, 0x6d, 0x38, 0x63, 0x2b, 0x3a, 0x65, 0x0c, 0xd4, 0x4d, 0x51, 0x82,
    0x70, 0x9b, 0x0f, 0xf2, 0x9d, 0xe8, 0xad, 0xcf, 0xc9, 0xf0, 0x52, 0x64, 0x25, 0xe6, 0xf6, 0xd7,
];

fn payload_key() -> [u8; 32] {
    let mut key = [0u8; 32];
    for (index, slot) in key.iter_mut().enumerate() {
        *slot = KEY_A[index] ^ KEY_B[index];
    }
    key
}

struct Header {
    id: [u8; 16],
    nonce: [u8; 12],
}

fn read_header(payload: &Path) -> Option<Header> {
    let mut file = File::open(payload).ok()?;
    let mut header = [0u8; HEADER_LEN];
    file.read_exact(&mut header).ok()?;
    if &header[..8] != MAGIC {
        return None;
    }
    let mut id = [0u8; 16];
    id.copy_from_slice(&header[8..24]);
    let mut nonce = [0u8; 12];
    nonce.copy_from_slice(&header[24..36]);
    Some(Header { id, nonce })
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn cache_dir() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        let base = std::env::var_os("LOCALAPPDATA").or_else(|| std::env::var_os("APPDATA"))?;
        Some(PathBuf::from(base).join("QuantFalcon").join("data"))
    }
    #[cfg(target_os = "macos")]
    {
        let home = std::env::var_os("HOME")?;
        Some(
            PathBuf::from(home)
                .join("Library")
                .join("Application Support")
                .join("QuantFalcon")
                .join("data"),
        )
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        if let Some(data_home) = std::env::var_os("XDG_DATA_HOME") {
            return Some(PathBuf::from(data_home).join("QuantFalcon").join("data"));
        }
        let home = std::env::var_os("HOME")?;
        Some(
            PathBuf::from(home)
                .join(".local")
                .join("share")
                .join("QuantFalcon")
                .join("data"),
        )
    }
}

/// Returns the per-user data directory, unpacking `data.qfdat` beside the
/// executable on first use. `None` when no payload sits there.
pub(crate) fn materialize(exe_dir: &Path) -> Option<String> {
    let payload = exe_dir.join(PAYLOAD_NAME);
    if !payload.is_file() {
        return None;
    }
    let header = read_header(&payload)?;
    let cache = cache_dir()?;
    let id_hex = hex(&header.id);
    if cache.join("sys").is_dir()
        && cache.join("WHData").is_dir()
        && fs::read_to_string(cache.join(MARKER_NAME)).ok().as_deref() == Some(id_hex.as_str())
    {
        return Some(cache.to_string_lossy().into_owned());
    }
    let parent = cache.parent()?;
    fs::create_dir_all(parent).ok()?;
    let staging = parent.join(format!("data.tmp-{}", std::process::id()));
    let _ = fs::remove_dir_all(&staging);
    if extract_payload(&payload, &header, &staging).is_err() {
        let _ = fs::remove_dir_all(&staging);
        return None;
    }
    if fs::write(staging.join(MARKER_NAME), &id_hex).is_err() {
        let _ = fs::remove_dir_all(&staging);
        return None;
    }
    let _ = fs::remove_dir_all(&cache);
    if fs::rename(&staging, &cache).is_err() {
        let _ = fs::remove_dir_all(&staging);
        return None;
    }
    Some(cache.to_string_lossy().into_owned())
}

fn extract_payload(payload: &Path, header: &Header, target: &Path) -> std::io::Result<()> {
    let mut file = BufReader::new(File::open(payload)?);
    let mut raw_header = [0u8; HEADER_LEN];
    file.read_exact(&mut raw_header)?;
    fs::create_dir_all(target)?;
    let mut reader = ChaCha20Reader::new(file, payload_key(), header.nonce);
    loop {
        let path_len = reader.read_u16()? as usize;
        if path_len == 0 {
            break;
        }
        if path_len > MAX_PATH_LEN {
            return Err(invalid("entry path too long"));
        }
        let mut name = vec![0u8; path_len];
        reader.fill(&mut name)?;
        let relative = String::from_utf8(name).map_err(|_| invalid("entry path is not UTF-8"))?;
        let size = reader.read_u64()?;
        let out_path = safe_join(target, &relative).ok_or_else(|| invalid("unsafe entry path"))?;
        if let Some(parent) = out_path.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut out = BufWriter::new(File::create(&out_path)?);
        reader.copy_to(&mut out, size)?;
        out.flush()?;
    }
    Ok(())
}

fn invalid(message: &str) -> std::io::Error {
    std::io::Error::new(std::io::ErrorKind::InvalidData, message)
}

fn safe_join(root: &Path, relative: &str) -> Option<PathBuf> {
    if relative.is_empty() {
        return None;
    }
    let mut path = root.to_path_buf();
    for part in relative.split('/') {
        if part.is_empty()
            || part == "."
            || part == ".."
            || part.contains('\\')
            || part.contains(':')
        {
            return None;
        }
        path.push(part);
    }
    Some(path)
}

struct ChaCha20Reader<R: Read> {
    inner: R,
    key: [u8; 32],
    nonce: [u8; 12],
    counter: u32,
    block: [u8; 64],
    used: usize,
}

impl<R: Read> ChaCha20Reader<R> {
    fn new(inner: R, key: [u8; 32], nonce: [u8; 12]) -> Self {
        Self {
            inner,
            key,
            nonce,
            counter: 0,
            block: [0u8; 64],
            used: 64,
        }
    }

    fn fill(&mut self, out: &mut [u8]) -> std::io::Result<()> {
        let mut offset = 0;
        while offset < out.len() {
            if self.used >= 64 {
                self.block = chacha20_block(&self.key, self.counter, &self.nonce);
                self.counter = self.counter.wrapping_add(1);
                self.used = 0;
            }
            let take = (64 - self.used).min(out.len() - offset);
            let slice = &mut out[offset..offset + take];
            self.inner.read_exact(slice)?;
            for (index, byte) in slice.iter_mut().enumerate() {
                *byte ^= self.block[self.used + index];
            }
            self.used += take;
            offset += take;
        }
        Ok(())
    }

    fn read_u16(&mut self) -> std::io::Result<u16> {
        let mut bytes = [0u8; 2];
        self.fill(&mut bytes)?;
        Ok(u16::from_le_bytes(bytes))
    }

    fn read_u64(&mut self) -> std::io::Result<u64> {
        let mut bytes = [0u8; 8];
        self.fill(&mut bytes)?;
        Ok(u64::from_le_bytes(bytes))
    }

    fn copy_to<W: Write>(&mut self, out: &mut W, size: u64) -> std::io::Result<()> {
        let mut remaining = size;
        let mut buffer = vec![0u8; 64 * 1024];
        while remaining > 0 {
            let take = remaining.min(buffer.len() as u64) as usize;
            self.fill(&mut buffer[..take])?;
            out.write_all(&buffer[..take])?;
            remaining -= take as u64;
        }
        Ok(())
    }
}

fn quarter_round(state: &mut [u32; 16], a: usize, b: usize, c: usize, d: usize) {
    state[a] = state[a].wrapping_add(state[b]);
    state[d] ^= state[a];
    state[d] = state[d].rotate_left(16);
    state[c] = state[c].wrapping_add(state[d]);
    state[b] ^= state[c];
    state[b] = state[b].rotate_left(12);
    state[a] = state[a].wrapping_add(state[b]);
    state[d] ^= state[a];
    state[d] = state[d].rotate_left(8);
    state[c] = state[c].wrapping_add(state[d]);
    state[b] ^= state[c];
    state[b] = state[b].rotate_left(7);
}

fn chacha20_block(key: &[u8; 32], counter: u32, nonce: &[u8; 12]) -> [u8; 64] {
    let mut state = [0u32; 16];
    state[0] = 0x6170_7865;
    state[1] = 0x3320_646e;
    state[2] = 0x7962_2d32;
    state[3] = 0x6b20_6574;
    for index in 0..8 {
        let offset = index * 4;
        state[4 + index] = u32::from_le_bytes([
            key[offset],
            key[offset + 1],
            key[offset + 2],
            key[offset + 3],
        ]);
    }
    state[12] = counter;
    for index in 0..3 {
        let offset = index * 4;
        state[13 + index] = u32::from_le_bytes([
            nonce[offset],
            nonce[offset + 1],
            nonce[offset + 2],
            nonce[offset + 3],
        ]);
    }
    let mut working = state;
    for _ in 0..10 {
        quarter_round(&mut working, 0, 4, 8, 12);
        quarter_round(&mut working, 1, 5, 9, 13);
        quarter_round(&mut working, 2, 6, 10, 14);
        quarter_round(&mut working, 3, 7, 11, 15);
        quarter_round(&mut working, 0, 5, 10, 15);
        quarter_round(&mut working, 1, 6, 11, 12);
        quarter_round(&mut working, 2, 7, 8, 13);
        quarter_round(&mut working, 3, 4, 9, 14);
    }
    let mut out = [0u8; 64];
    for index in 0..16 {
        let word = working[index].wrapping_add(state[index]);
        out[index * 4..index * 4 + 4].copy_from_slice(&word.to_le_bytes());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn encrypt(key: [u8; 32], nonce: [u8; 12], plain: &[u8]) -> Vec<u8> {
        let mut reader = ChaCha20Reader::new(Cursor::new(plain.to_vec()), key, nonce);
        let mut out = vec![0u8; plain.len()];
        reader.fill(&mut out).unwrap();
        out
    }

    fn entry(path: &str, body: &[u8], out: &mut Vec<u8>) {
        out.extend_from_slice(&(path.len() as u16).to_le_bytes());
        out.extend_from_slice(path.as_bytes());
        out.extend_from_slice(&(body.len() as u64).to_le_bytes());
        out.extend_from_slice(body);
    }

    #[test]
    fn chacha20_block_matches_rfc8439_vector() {
        let mut key = [0u8; 32];
        for (index, byte) in key.iter_mut().enumerate() {
            *byte = index as u8;
        }
        let nonce: [u8; 12] = [0, 0, 0, 0x09, 0, 0, 0, 0x4a, 0, 0, 0, 0];
        let block = chacha20_block(&key, 1, &nonce);
        let expected = "10f1e7e4d13b5915500fdd1fa32071c4c7d1f4c733c068030422aa9ac3d46c4e\
                        d2826446079faa0914c2d705d98b02a2b5129cd1de164eb9cbd083e8a2503c4e";
        assert_eq!(hex(&block), expected);
    }

    #[test]
    fn payload_round_trips_to_files() {
        let key = payload_key();
        let nonce = [9u8; 12];
        let id = [3u8; 16];
        let mut plain = Vec::new();
        entry("wenhua.ini", b"[SERVERS]\nNum=1\n", &mut plain);
        entry("sys/ClientId.ini", b"[client]\nId=42\n", &mut plain);
        entry("WHData/CodeTable/5.dat", &[0u8, 1, 2, 250, 251, 252], &mut plain);
        plain.extend_from_slice(&0u16.to_le_bytes());
        let cipher = encrypt(key, nonce, &plain);
        let mut payload = Vec::new();
        payload.extend_from_slice(MAGIC);
        payload.extend_from_slice(&id);
        payload.extend_from_slice(&nonce);
        payload.extend_from_slice(&cipher);

        let dir = std::env::temp_dir().join(format!("qf-pack-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join(PAYLOAD_NAME);
        fs::write(&file, &payload).unwrap();
        let header = read_header(&file).unwrap();
        assert_eq!(header.id, id);
        let out = dir.join("out");
        extract_payload(&file, &header, &out).unwrap();
        assert_eq!(fs::read(out.join("wenhua.ini")).unwrap(), b"[SERVERS]\nNum=1\n");
        assert_eq!(fs::read(out.join("sys").join("ClientId.ini")).unwrap(), b"[client]\nId=42\n");
        assert_eq!(fs::read(out.join("WHData").join("CodeTable").join("5.dat")).unwrap(), vec![0u8, 1, 2, 250, 251, 252]);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn unsafe_entry_paths_are_rejected() {
        assert!(safe_join(Path::new("root"), "../escape").is_none());
        assert!(safe_join(Path::new("root"), "/abs").is_none());
        assert!(safe_join(Path::new("root"), "a/../../b").is_none());
        assert!(safe_join(Path::new("root"), "a\\b").is_none());
        assert_eq!(
            safe_join(Path::new("root"), "sys/Option.ini"),
            Some(PathBuf::from("root").join("sys").join("Option.ini"))
        );
    }
}
