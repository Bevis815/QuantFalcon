// SPDX-License-Identifier: GPL-3.0-only

use crate::error::CoreError;
use crate::storage;
use serde_json::Value;
use std::collections::BTreeSet;

const MAX_LAYOUT_BYTES: usize = 16_384;
const PANELS: [&str; 5] = ["quotes", "kline", "trade", "formula", "tools"];
const REQUIRED: [&str; 3] = ["quotes", "kline", "trade"];

/// Returns the saved layout, or an empty string when the default should be used.
pub fn load() -> Result<String, CoreError> {
    let raw = storage::load_dock_layout()?;
    if raw.is_empty() {
        return Ok(raw);
    }
    validate(&raw)?;
    Ok(raw)
}

/// Validates and stores one dock layout.
pub fn save(raw: &str) -> Result<(), CoreError> {
    validate(raw)?;
    storage::save_dock_layout(raw)
}

/// Removes the saved layout.
pub fn clear() -> Result<(), CoreError> {
    storage::clear_dock_layout()
}

fn validate(raw: &str) -> Result<(), CoreError> {
    if raw.len() > MAX_LAYOUT_BYTES {
        return Err(CoreError::invalid("layout", "停靠布局超过长度限制"));
    }
    let value: Value = serde_json::from_str(raw)
        .map_err(|_| CoreError::invalid("layout", "停靠布局不是合法 JSON"))?;

    let (dock, detached) = split_shell(&value)?;
    let mut panels = BTreeSet::new();
    collect_panels(dock, &mut panels)?;
    for name in detached {
        if !PANELS.contains(&name.as_str()) {
            return Err(CoreError::invalid("layout", "停靠布局含有未知面板"));
        }
        if !panels.insert(name) {
            return Err(CoreError::invalid(
                "layout",
                "拖出面板与停靠面板重复",
            ));
        }
    }
    for name in REQUIRED {
        if !panels.contains(name) {
            return Err(CoreError::invalid(
                "layout",
                "停靠布局必须包含行情、K线和交易面板（可在停靠区或独立窗口）",
            ));
        }
    }
    Ok(())
}

fn split_shell(value: &Value) -> Result<(&Value, Vec<String>), CoreError> {
    let Some(obj) = value.as_object() else {
        return Err(CoreError::invalid("layout", "停靠布局必须是对象"));
    };

    if obj.get("version").and_then(Value::as_u64) == Some(1) {
        let dock = obj
            .get("dock")
            .ok_or_else(|| CoreError::invalid("layout", "缺少 dock 字段"))?;
        ensure_dock_root(dock)?;
        let detached = match obj.get("detached") {
            None => Vec::new(),
            Some(Value::Array(items)) => {
                let mut out = Vec::with_capacity(items.len());
                for item in items {
                    let Some(name) = item.as_str() else {
                        return Err(CoreError::invalid("layout", "拖出面板名必须是字符串"));
                    };
                    out.push(name.to_string());
                }
                out
            }
            Some(_) => {
                return Err(CoreError::invalid("layout", "detached 必须是数组"));
            }
        };
        return Ok((dock, detached));
    }

    ensure_dock_root(value)?;
    Ok((value, Vec::new()))
}

fn ensure_dock_root(value: &Value) -> Result<(), CoreError> {
    let Some(center) = value.get("center") else {
        return Err(CoreError::invalid("layout", "停靠布局缺少 center"));
    };
    let Some(ty) = center.get("type").and_then(Value::as_str) else {
        return Err(CoreError::invalid("layout", "center 缺少 type"));
    };
    if ty != "split" && ty != "tabs" {
        return Err(CoreError::invalid("layout", "center.type 无效"));
    }
    Ok(())
}

fn collect_panels(value: &Value, panels: &mut BTreeSet<String>) -> Result<(), CoreError> {
    match value {
        Value::Object(map) => {
            if let Some(Value::Array(items)) = map.get("panels") {
                for item in items {
                    let Some(name) = item.as_str() else {
                        return Err(CoreError::invalid("layout", "停靠面板名必须是字符串"));
                    };
                    if !PANELS.contains(&name) {
                        return Err(CoreError::invalid("layout", "停靠布局含有未知面板"));
                    }
                    if !panels.insert(name.to_string()) {
                        return Err(CoreError::invalid("layout", "停靠面板重复"));
                    }
                }
            }
            for (key, child) in map {
                // `detached` is only valid on the shell wrapper, not inside dock nodes.
                if key == "detached" {
                    continue;
                }
                collect_panels(child, panels)?;
            }
            Ok(())
        }
        Value::Array(items) => {
            for item in items {
                collect_panels(item, panels)?;
            }
            Ok(())
        }
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::{reset_for_tests, test_guard, use_dir_for_tests};

    const VALID: &str = r#"{
        "center": {"type": "tabs", "panels": ["kline"]},
        "left": {"layout": {"type": "tabs", "panels": ["quotes"]}, "size": 520, "open": true},
        "bottom": {"layout": {"type": "tabs", "panels": ["trade"]}, "size": 180, "open": true}
    }"#;

    const VALID_V1: &str = r#"{
        "version": 1,
        "dock": {
            "center": {"type": "tabs", "panels": ["formula"]},
            "left": {"layout": {"type": "tabs", "panels": ["quotes"]}, "size": 520, "open": true},
            "bottom": {"layout": {"type": "tabs", "panels": ["trade"]}, "size": 180, "open": true}
        },
        "detached": ["kline"]
    }"#;

    #[test]
    fn accepts_the_three_workspace_panels() {
        validate(VALID).unwrap();
    }

    #[test]
    fn accepts_versioned_layout_with_detached() {
        validate(VALID_V1).unwrap();
    }

    #[test]
    fn rejects_unknown_or_missing_panels() {
        let unknown = VALID.replace("trade", "news");
        assert!(validate(&unknown).is_err());
        let missing = r#"{"center":{"type":"tabs","panels":["kline","quotes"]}}"#;
        assert!(validate(missing).is_err());
    }

    #[test]
    fn rejects_detached_overlap_with_dock() {
        let overlap = r#"{
            "version": 1,
            "dock": {
                "center": {"type": "tabs", "panels": ["kline"]},
                "left": {"layout": {"type": "tabs", "panels": ["quotes"]}, "size": 520},
                "bottom": {"layout": {"type": "tabs", "panels": ["trade"]}, "size": 180}
            },
            "detached": ["kline"]
        }"#;
        assert!(validate(overlap).is_err());
    }

    #[test]
    fn layout_survives_reopen() {
        let _guard = test_guard();
        let dir = std::env::temp_dir().join(format!(
            "quantfalcon-layout-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        use_dir_for_tests(dir.clone());
        save(VALID_V1).unwrap();
        reset_for_tests();
        use_dir_for_tests(dir.clone());
        let loaded = load().unwrap();
        assert!(loaded.contains("\"kline\""));
        assert!(loaded.contains("\"quotes\""));
        assert!(loaded.contains("\"trade\""));
        assert!(loaded.contains("\"detached\""));
        let _ = std::fs::remove_dir_all(dir);
        reset_for_tests();
    }
}
