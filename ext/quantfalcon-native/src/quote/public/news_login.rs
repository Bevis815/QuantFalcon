// SPDX-License-Identifier: GPL-3.0-only
pub fn build_news_login_request(
    _account: &str,
    _password: &str,
    _machine: &MachineFingerprint,
) -> Result<Vec<u8>, String> {
    Err("本地登录组件不可用".into())
}
