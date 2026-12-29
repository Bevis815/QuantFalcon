// SPDX-License-Identifier: GPL-3.0-only
//! Local diagnostics for the 系统工具 entries: quote node ping and about info.

use std::net::TcpStream;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, PartialEq)]
pub struct NodePing {
    pub name: String,
    pub address: String,
    pub reachable: bool,
    pub latency_ms: Option<u64>,
}

pub fn ping_quote_nodes(timeout_ms: u64) -> Vec<NodePing> {
    let timeout = Duration::from_millis(timeout_ms.clamp(100, 3000));
    let entries = crate::quote::live::quote_endpoint_entries();
    std::thread::scope(|scope| {
        let handles: Vec<_> = entries
            .iter()
            .map(|(name, addr)| {
                let name = name.clone();
                let addr = *addr;
                scope.spawn(move || {
                    let started = Instant::now();
                    let reachable = TcpStream::connect_timeout(&addr, timeout).is_ok();
                    NodePing {
                        name,
                        address: addr.to_string(),
                        reachable,
                        latency_ms: reachable.then(|| started.elapsed().as_millis() as u64),
                    }
                })
            })
            .collect();
        handles
            .into_iter()
            .filter_map(|handle| handle.join().ok())
            .collect()
    })
}

/// Version and local data source summary shown by 关于 / 软件说明书.
pub fn about_lines() -> Vec<String> {
    let dir = crate::quote::live::default_install_dir();
    let exe = dir.join(crate::local_values::VALUE_LOCAL_DATA_PROGRAM_EXE);
    let exe_md5 = crate::quote::md5::md5_file_hex(&exe)
        .unwrap_or_else(|_| crate::local_values::VALUE_LOCAL_DATA_PROGRAM_EXE_2.into());
    let formula_count = crate::formula_library::load_library().len();
    vec![
        "QuantFalcon · 版本 0.1.0".to_string(),
        format!("本地数据目录：{}", dir.display()),
        format!("本地程序 MD5：{exe_md5}"),
        format!("合约代码表：{}", crate::code_table::catalog_status()),
        format!("本地公式库：{formula_count} 个 .XTRD（Formula\\TYPES）"),
        format!("本地存储：{}", crate::storage::storage_status()),
        "行情通道：8206 E6 双通道 + 0x8000 实时推送".into(),
        "交易通道：失败关闭（本轮暂缓）".into(),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ping_reports_every_configured_node() {
        let entries = crate::quote::live::quote_endpoint_entries();
        let results = ping_quote_nodes(150);
        assert_eq!(results.len(), entries.len());
        assert!(!results.is_empty());
        for row in &results {
            assert!(!row.name.is_empty());
            assert!(row.address.contains(':'));
            if row.reachable {
                assert!(row.latency_ms.is_some());
            }
        }
    }

    #[test]
    fn about_lines_mentions_version_and_sources() {
        let lines = about_lines();
        assert!(lines.iter().any(|line| line.contains(env!("CARGO_PKG_VERSION"))));
        assert!(lines.iter().any(|line| line.contains("Formula")));
    }
}
