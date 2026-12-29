// SPDX-License-Identifier: GPL-3.0-only
pub fn md5code_from_digest(_digest: &str, _time_seed: u32, _context: [u8; 3]) -> String {
    String::new()
}

pub fn digest_from_md5code(_code: &str) -> Option<String> {
    None
}

pub fn channel1_md5code(_install_dir: &Path, _time_token: &str, _client_kind: u32) -> String {
    String::new()
}
