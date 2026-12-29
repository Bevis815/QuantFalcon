// SPDX-License-Identifier: GPL-3.0-only

use crate::error::CoreError;
use encoding_rs::GBK;
use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewsClass {
    pub index: u32,
    pub class_id: u32,
    pub name: String,
}

fn catalog_path() -> PathBuf {
    if let Ok(path) = std::env::var(crate::local_values::ENV_NEWSCLASS) {
        return PathBuf::from(path);
    }
    PathBuf::from(crate::local_values::path_newsclass_ini())
}

fn decode(bytes: &[u8]) -> String {
    if let Ok(text) = std::str::from_utf8(bytes) {
        return text.to_owned();
    }
    let (text, _, _) = GBK.decode(bytes);
    text.into_owned()
}

/// Loads the `[SYSTEM]` class list. Missing files fail closed.
pub fn load_classes() -> Result<Vec<NewsClass>, CoreError> {
    let path = catalog_path();
    let bytes = std::fs::read(&path).map_err(|err| {
        CoreError::not_connected("news", format!("读不到资讯分类表 {}：{err}", path.display()))
    })?;
    parse_classes(&decode(&bytes))
}

pub fn parse_classes(text: &str) -> Result<Vec<NewsClass>, CoreError> {
    let mut expected = None;
    let mut rows = Vec::new();
    let mut in_system = false;
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with(';') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            in_system = line.eq_ignore_ascii_case("[SYSTEM]");
            continue;
        }
        if !in_system {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let key = key.trim();
        let value = value.trim();
        if key.eq_ignore_ascii_case("Num") {
            expected = value.parse::<u32>().ok();
            continue;
        }
        let Some(index_text) = key.strip_prefix("class").or_else(|| key.strip_prefix("CLASS")) else {
            continue;
        };
        let Ok(index) = index_text.parse::<u32>() else {
            continue;
        };
        let mut parts = value.split_whitespace();
        let Some(id_text) = parts.next() else {
            continue;
        };
        let Ok(class_id) = id_text.parse::<u32>() else {
            continue;
        };
        let name = parts.collect::<Vec<_>>().join(" ");
        if name.is_empty() {
            continue;
        }
        rows.push(NewsClass {
            index,
            class_id,
            name,
        });
    }
    if rows.is_empty() {
        return Err(CoreError::invalid("news", "资讯分类表没有 class 项"));
    }
    if let Some(num) = expected {
        if rows.len() as u32 != num {
            return Err(CoreError::invalid(
                "news",
                format!("资讯分类表声明 {num} 项，实际读到 {}", rows.len()),
            ));
        }
    }
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_system_class_rows() {
        let text = "[SYSTEM]\nNum=2\nclass001=0 商品资讯\nclass002=1 软商品资讯\n";
        let rows = parse_classes(text).unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].class_id, 0);
        assert_eq!(rows[0].name, "商品资讯");
        assert_eq!(rows[1].name, "软商品资讯");
    }

    #[test]
    fn installed_catalog_has_226_classes_when_present() {
        let path = PathBuf::from(crate::local_values::path_newsclass_ini());
        if !path.is_file() {
            return;
        }
        let rows = load_classes().unwrap();
        assert_eq!(rows.len(), 226);
        assert_eq!(rows[0].name, "商品资讯");
    }
}
