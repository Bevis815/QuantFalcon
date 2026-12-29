// SPDX-License-Identifier: GPL-3.0-only

use crate::error::CoreError;
use encoding_rs::GBK;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BillTable {
    pub kind: String,
    pub title: String,
    pub columns: Vec<String>,
    pub rows: Vec<Vec<String>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BillParse {
    pub source: String,
    pub tables: Vec<BillTable>,
    pub money: Vec<(String, String)>,
    pub note: String,
}

fn decode(bytes: &[u8]) -> String {
    if let Ok(text) = std::str::from_utf8(bytes) {
        if text.chars().any(|ch| ch == '\u{FFFD}') {
            let (gbk, _, _) = GBK.decode(bytes);
            return gbk.into_owned();
        }
        return text.to_owned();
    }
    let (text, _, _) = GBK.decode(bytes);
    text.into_owned()
}

fn configure_path() -> PathBuf {
    if let Ok(path) = std::env::var(crate::local_values::ENV_BILL_CONFIGURE) {
        return PathBuf::from(path);
    }
    PathBuf::from(crate::local_values::path_sys_trhtml_billanalysis_configure_ini())
}

fn split_aliases(value: &str) -> Vec<String> {
    value
        .split('|')
        .map(str::trim)
        .filter(|item| !item.is_empty())
        .map(ToOwned::to_owned)
        .collect()
}

struct Configure {
    tables: Vec<String>,
    titles: BTreeMap<String, Vec<String>>,
    columns: BTreeMap<String, Vec<(String, Vec<String>)>>,
    totals: Vec<String>,
    money: Vec<(String, Vec<String>)>,
}

fn parse_ini(text: &str) -> Configure {
    let mut section = String::new();
    let mut tables = Vec::new();
    let mut titles = BTreeMap::new();
    let mut columns: BTreeMap<String, Vec<(String, Vec<String>)>> = BTreeMap::new();
    let mut totals = Vec::new();
    let mut money = Vec::new();
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with(';') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            section = line[1..line.len() - 1].trim().to_string();
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let key = key.trim();
        let value = value.trim();
        if section.eq_ignore_ascii_case("BILL_CONFIGURE") {
            if key.eq_ignore_ascii_case("TABELS") {
                tables = split_aliases(value);
            } else if key.eq_ignore_ascii_case("TOTAL_FLAG") {
                totals = split_aliases(value);
            } else if tables.iter().any(|name| name == key) {
                titles.insert(key.to_string(), split_aliases(value));
            }
            continue;
        }
        if section.eq_ignore_ascii_case("MONEY_RECORD") {
            money.push((key.to_string(), split_aliases(value)));
            continue;
        }
        if tables.iter().any(|name| name == &section) {
            columns
                .entry(section.clone())
                .or_default()
                .push((key.to_string(), split_aliases(value)));
        }
    }
    Configure {
        tables,
        titles,
        columns,
        totals,
        money,
    }
}

fn load_configure() -> Result<Configure, CoreError> {
    let path = configure_path();
    let bytes = std::fs::read(&path).map_err(|err| {
        CoreError::not_connected(
            "bill",
            format!("读不到结算单配置 {}：{err}", path.display()),
        )
    })?;
    Ok(parse_ini(&decode(&bytes)))
}

/// HTML bills keep the same keywords. Tags become line breaks so table rows stay readable.
fn html_to_text(text: &str) -> String {
    let lower = text.to_ascii_lowercase();
    if !(lower.contains("<html") || lower.contains("<table") || lower.contains("<td") || lower.contains("<tr")) {
        return text.to_owned();
    }
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch != '<' {
            out.push(ch);
            continue;
        }
        let mut tag = String::new();
        for next in chars.by_ref() {
            if next == '>' {
                break;
            }
            tag.push(next);
        }
        let name = tag.trim().trim_start_matches('/').to_ascii_lowercase();
        if name.starts_with("br")
            || name.starts_with("tr")
            || name.starts_with("p")
            || name.starts_with("div")
            || name.starts_with("table")
        {
            out.push('\n');
        } else if name.starts_with("td") || name.starts_with("th") {
            out.push('|');
        } else {
            out.push(' ');
        }
    }
    out.replace("&nbsp;", " ")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
}

fn contains_alias(line: &str, aliases: &[String]) -> bool {
    aliases.iter().any(|alias| !alias.is_empty() && line.contains(alias))
}

fn split_row(line: &str) -> Vec<String> {
    if line.contains('|') {
        line.split('|')
            .map(str::trim)
            .filter(|item| !item.is_empty())
            .map(ToOwned::to_owned)
            .collect()
    } else {
        line.split_whitespace().map(ToOwned::to_owned).collect()
    }
}

fn header_hits(line: &str, columns: &[(String, Vec<String>)]) -> usize {
    columns
        .iter()
        .filter(|(_, aliases)| contains_alias(line, aliases))
        .count()
}

fn is_total(line: &str, totals: &[String]) -> bool {
    totals.iter().any(|flag| line.contains(flag))
}

pub fn parse_file(path: &Path) -> Result<BillParse, CoreError> {
    let bytes = std::fs::read(path)
        .map_err(|err| CoreError::storage(format!("读结算单失败 {}：{err}", path.display())))?;
    parse_bytes(&bytes, &path.display().to_string())
}

pub fn decode_base64(payload: &str) -> Result<Vec<u8>, CoreError> {
    fn val(ch: u8) -> Option<u8> {
        match ch {
            b'A'..=b'Z' => Some(ch - b'A'),
            b'a'..=b'z' => Some(ch - b'a' + 26),
            b'0'..=b'9' => Some(ch - b'0' + 52),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    }
    let clean: Vec<u8> = payload.bytes().filter(|ch| !ch.is_ascii_whitespace()).collect();
    if clean.len() % 4 != 0 {
        return Err(CoreError::invalid("bill", "结算单内容不是合法 Base64"));
    }
    let mut out = Vec::with_capacity(clean.len() / 4 * 3);
    for chunk in clean.chunks(4) {
        let pad = chunk.iter().filter(|ch| **ch == b'=').count();
        let n = [
            val(chunk[0]).unwrap_or(0),
            val(chunk[1]).unwrap_or(0),
            if chunk[2] == b'=' { 0 } else { val(chunk[2]).unwrap_or(0) },
            if chunk[3] == b'=' { 0 } else { val(chunk[3]).unwrap_or(0) },
        ];
        if chunk.iter().take(4 - pad).any(|ch| val(*ch).is_none()) {
            return Err(CoreError::invalid("bill", "结算单内容不是合法 Base64"));
        }
        let triple = (u32::from(n[0]) << 18) | (u32::from(n[1]) << 12) | (u32::from(n[2]) << 6) | u32::from(n[3]);
        out.push(((triple >> 16) & 0xff) as u8);
        if pad < 2 {
            out.push(((triple >> 8) & 0xff) as u8);
        }
        if pad < 1 {
            out.push((triple & 0xff) as u8);
        }
    }
    Ok(out)
}

pub fn parse_bytes(bytes: &[u8], source: &str) -> Result<BillParse, CoreError> {
    let configure = load_configure()?;
    parse_with_configure(bytes, source, &configure)
}

fn parse_with_configure(bytes: &[u8], source: &str, configure: &Configure) -> Result<BillParse, CoreError> {
    if bytes.is_empty() {
        return Err(CoreError::invalid("bill", "结算单是空文件"));
    }
    let text = html_to_text(&decode(bytes));
    let lines: Vec<&str> = text.lines().map(str::trim).filter(|line| !line.is_empty()).collect();
    let mut tables = Vec::new();
    let mut money = Vec::new();
    let mut index = 0;
    while index < lines.len() {
        let line = lines[index];
        if let Some(kind) = configure.tables.iter().find(|kind| {
            configure
                .titles
                .get(*kind)
                .is_some_and(|aliases| contains_alias(line, aliases))
        }) {
            let columns_spec = configure.columns.get(kind).cloned().unwrap_or_default();
            let mut header_at = None;
            for look in index..lines.len().min(index + 8) {
                if header_hits(lines[look], &columns_spec) >= 2 {
                    header_at = Some(look);
                    break;
                }
            }
            if let Some(header_line) = header_at {
                let header = split_row(lines[header_line]);
                let mut rows = Vec::new();
                let mut cursor = header_line + 1;
                while cursor < lines.len() {
                    let row_line = lines[cursor];
                    if is_total(row_line, &configure.totals) {
                        break;
                    }
                    if configure.tables.iter().any(|other| {
                        other != kind
                            && configure
                                .titles
                                .get(other)
                                .is_some_and(|aliases| contains_alias(row_line, aliases))
                    }) {
                        break;
                    }
                    if header_hits(row_line, &columns_spec) >= 2 {
                        break;
                    }
                    let cells = split_row(row_line);
                    if cells.len() >= 2 {
                        rows.push(cells);
                    }
                    cursor += 1;
                }
                tables.push(BillTable {
                    kind: kind.clone(),
                    title: line.to_string(),
                    columns: if header.is_empty() {
                        columns_spec.iter().map(|(name, _)| name.clone()).collect()
                    } else {
                        header
                    },
                    rows,
                });
                index = cursor;
                continue;
            }
        }
        for (key, aliases) in &configure.money {
            if let Some(alias) = aliases.iter().find(|alias| line.contains(alias.as_str())) {
                let rest = line.split(alias).nth(1).unwrap_or("").trim();
                let value = rest
                    .split_whitespace()
                    .find(|item| item.chars().any(|ch| ch.is_ascii_digit() || ch == '.' || ch == '-'))
                    .unwrap_or(rest)
                    .trim_matches(|ch: char| ch == ':' || ch == '：' || ch == '|')
                    .to_string();
                if !value.is_empty() {
                    money.push((key.clone(), value));
                }
            }
        }
        index += 1;
    }
    let note = if tables.is_empty() && money.is_empty() {
        "按 configure.ini 关键字没有识别出成交、持仓或资金表。未识别的行没有填入模拟数据。".into()
    } else {
        format!(
            "已按 BillAnalysis configure.ini 解析 {} 张表、{} 项资金字段。",
            tables.len(),
            money.len()
        )
    };
    Ok(BillParse {
        source: source.to_string(),
        tables,
        money,
        note,
    })
}

pub fn summarize(parsed: &BillParse) -> String {
    let mut lines = vec![parsed.note.clone(), format!("来源 {}", parsed.source)];
    for table in &parsed.tables {
        lines.push(format!(
            "{} {}：{} 列，{} 行",
            table.kind,
            table.title,
            table.columns.len(),
            table.rows.len()
        ));
        for row in table.rows.iter().take(8) {
            lines.push(row.join(" | "));
        }
        if table.rows.len() > 8 {
            lines.push(format!("… 还有 {} 行", table.rows.len() - 8));
        }
    }
    for (key, value) in &parsed.money {
        lines.push(format!("{key} = {value}"));
    }
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_configure() -> Configure {
        parse_ini(
            r#"
[BILL_CONFIGURE]
TOTAL_FLAG = |共|合计|小计
TABELS = |MATCH_RECORD|PING_DETAIL|OPI_DETAIL|MONEY_RECORD
MATCH_RECORD = |成交单|成交记录
PING_DETAIL = |平仓明细
OPI_DETAIL = |持仓明细
MONEY_RECORD = |资金清单|资金状况

[MATCH_RECORD]
MATCH_DATE = |成交日期
CONTRACT = |合约
BID = |买卖
MATCH_PRICE = |成交价
MATCH_VOL = |手数

[MONEY_RECORD]
KHQY_NAME = |客户权益
KYZJ_NAME = |可用资金
"#,
        )
    }

    #[test]
    fn parses_match_table_and_money_fields() {
        let bill = "\
交易结算单\n\
成交记录\n\
|成交日期|合约|买卖|成交价|手数|\n\
|20261222|rb2701|买|3500|1|\n\
|合计||||1|\n\
资金状况\n\
客户权益 1000\n\
可用资金 800\n";
        let parsed = parse_with_configure(bill.as_bytes(), "fixture", &sample_configure()).unwrap();
        assert_eq!(parsed.tables.len(), 1);
        assert_eq!(parsed.tables[0].kind, "MATCH_RECORD");
        assert_eq!(parsed.tables[0].rows.len(), 1);
        assert_eq!(parsed.tables[0].rows[0][1], "rb2701");
        assert!(parsed.money.iter().any(|(key, value)| key == "KHQY_NAME" && value.contains("1000")));
        assert!(parsed.money.iter().any(|(key, value)| key == "KYZJ_NAME" && value.contains("800")));
    }

    #[test]
    fn unknown_layout_does_not_invent_rows() {
        let parsed = parse_with_configure(b"not a bill", "fixture", &sample_configure()).unwrap();
        assert!(parsed.tables.is_empty());
        assert!(parsed.money.is_empty());
    }

    #[test]
    fn html_bill_keeps_the_same_match_keywords() {
        let bill = "\
<html><body>\
<div>成交记录</div>\
<table>\
<tr><td>成交日期</td><td>合约</td><td>买卖</td><td>成交价</td><td>手数</td></tr>\
<tr><td>20261222</td><td>rb2701</td><td>买</td><td>3500</td><td>1</td></tr>\
</table>\
<div>资金状况</div>\
<div>客户权益 1000</div>\
</body></html>";
        let parsed = parse_with_configure(bill.as_bytes(), "html", &sample_configure()).unwrap();
        assert_eq!(parsed.tables.len(), 1);
        assert_eq!(parsed.tables[0].rows.len(), 1);
        assert!(parsed.tables[0].rows[0].iter().any(|cell| cell.contains("rb2701")));
    }
}
