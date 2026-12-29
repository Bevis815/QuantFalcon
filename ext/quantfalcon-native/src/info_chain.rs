// SPDX-License-Identifier: GPL-3.0-only
//! 资讯链 page data: contract profile, seat positions, consensus, supply/demand
//! rows, event library, related news and exchange announcements.
//!
//! Every value comes from the news server. Rows the server omits stay empty.

use crate::code_table::{self, CodeRecord};
use crate::quote::news::{self, NewsItem};
use crate::quote_board::plate_kind;
use serde_json::Value;
use std::sync::OnceLock;

/// `NewsType` of the 公告 tab; any other tab value means 资讯.
pub const TAB_ANNOUNCEMENT: u32 = 2;
const PAGE_ROWS: u32 = 50;

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Indicator {
    pub name: String,
    /// 0 supply, 1 demand, 2 stock, 3 spot price, 4 basis.
    pub kind: u32,
    pub previous: f32,
    pub current: f32,
    pub change: f32,
    pub unit: String,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Consensus {
    pub index: f32,
    pub bullish: u32,
    pub neutral: u32,
    pub bearish: u32,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct InfoChain {
    pub profile: String,
    pub indicator_time: i64,
    pub indicators: Vec<Indicator>,
    pub seat_time: i64,
    /// `(top, long, short)` for the first 5, 10 and 20 seats.
    pub seats: Vec<(u32, u32, u32)>,
    pub consensus: Option<Consensus>,
}

fn field_f32(field: &news::PbField<'_>) -> f32 {
    match (field.wire, <[u8; 4]>::try_from(field.bytes)) {
        (5, Ok(raw)) => f32::from_le_bytes(raw),
        _ => 0.0,
    }
}

/// `InfoChainRep` from `News.proto`.
pub fn parse_info_chain(payload: &[u8]) -> InfoChain {
    let mut out = InfoChain::default();
    for field in news::pb_parse(payload) {
        if field.wire != 2 {
            continue;
        }
        match field.field {
            3 => {
                for inner in news::pb_parse(field.bytes) {
                    if inner.field == 1 && inner.wire == 2 {
                        out.profile = news::gbk_text(inner.bytes);
                    }
                }
            }
            4 => {
                let mut values = [0u32; 9];
                for inner in news::pb_parse(field.bytes) {
                    if inner.wire == 0 {
                        if inner.field == 1 {
                            out.seat_time = inner.varint as i64;
                        }
                        if let Some(slot) = values.get_mut(inner.field as usize) {
                            *slot = inner.varint as u32;
                        }
                    }
                }
                if values[2] != 0 {
                    out.seats = vec![
                        (5, values[3], values[4]),
                        (10, values[5], values[6]),
                        (20, values[7], values[8]),
                    ];
                }
            }
            5 => {
                let mut row = Consensus::default();
                for inner in news::pb_parse(field.bytes) {
                    match (inner.field, inner.wire) {
                        (1, 5) => row.index = field_f32(&inner),
                        (2, 2) => row.bullish += 1,
                        (3, 2) => row.neutral += 1,
                        (4, 2) => row.bearish += 1,
                        _ => {}
                    }
                }
                if row.bullish + row.neutral + row.bearish > 0 {
                    out.consensus = Some(row);
                }
            }
            6 => {
                for inner in news::pb_parse(field.bytes) {
                    match (inner.field, inner.wire) {
                        (1, 0) => out.indicator_time = inner.varint as i64,
                        (2, 2) => out.indicators.push(parse_indicator(inner.bytes)),
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }
    out
}

fn parse_indicator(data: &[u8]) -> Indicator {
    let mut row = Indicator::default();
    for field in news::pb_parse(data) {
        match (field.field, field.wire) {
            (1, 2) => row.name = news::gbk_text(field.bytes),
            (2, 0) => row.kind = field.varint as u32,
            (3, 5) => row.previous = field_f32(&field),
            (4, 5) => row.current = field_f32(&field),
            (5, 5) => row.change = field_f32(&field),
            (6, 2) => row.unit = news::gbk_text(field.bytes),
            _ => {}
        }
    }
    row
}

impl Indicator {
    fn precision(&self, decimals: u32) -> usize {
        if matches!(self.kind, 3 | 4) { decimals as usize } else { 2 }
    }

    pub fn value_text(&self, value: f32, decimals: u32) -> String {
        let suffix = match self.kind {
            4 if value > 0.0 => "（升水）",
            4 if value < 0.0 => "（贴水）",
            4 => "（平水）",
            _ => "",
        };
        format!("{:.*}{}{suffix}", self.precision(decimals), value, self.unit)
    }

    pub fn change_text(&self, decimals: u32) -> String {
        if self.kind == 4 {
            return String::new();
        }
        let difference = self.current - self.previous;
        if self.change < 0.0 {
            return format!("{:.*}{}", self.precision(decimals), difference, self.unit);
        }
        let base = self.previous.abs();
        let percent = if base > 1e-6 { difference / base * 100.0 } else { 0.0 };
        format!("{percent:.2}%")
    }
}

/// `KLineNewsReply` field 5: date, title, content, news id.
pub fn parse_events(payload: &[u8]) -> Vec<NewsItem> {
    news::pb_parse(payload)
        .into_iter()
        .filter(|field| field.field == 5 && field.wire == 2)
        .map(|field| {
            let mut row = NewsItem::default();
            for inner in news::pb_parse(field.bytes) {
                match (inner.field, inner.wire) {
                    (1, 0) => row.time = inner.varint as i64,
                    (2, 2) => row.short_info = news::gbk_text(inner.bytes),
                    (3, 2) => row.title = news::gbk_text(inner.bytes),
                    (4, 2) => row.id = news::gbk_text(inner.bytes),
                    _ => {}
                }
            }
            row
        })
        .filter(|row| !row.title.is_empty())
        .collect()
}

/// Drops `//` comments outside strings; the installed file is annotated JSON.
fn strip_comments(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut quoted = false;
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '"' {
            quoted = !quoted;
        }
        if !quoted && ch == '/' && chars.peek() == Some(&'/') {
            for rest in chars.by_ref() {
                if rest == '\n' {
                    out.push('\n');
                    break;
                }
            }
            continue;
        }
        out.push(ch);
    }
    out
}

/// `newslink.json`: result count and `(MarketClass, KeyWord)` rows.
struct NewsLink {
    search_num: u32,
    rows: Vec<(Vec<String>, Vec<String>)>,
}

fn parse_news_link(text: &str) -> Option<NewsLink> {
    let root: Value = serde_json::from_str(&strip_comments(text)).ok()?;
    let strings = |row: &Value, key: &str| -> Vec<String> {
        row.get(key)
            .and_then(Value::as_array)
            .map(|items| items.iter().filter_map(|item| item.as_str().map(str::to_owned)).collect())
            .unwrap_or_default()
    };
    Some(NewsLink {
        search_num: root.get("SearchNum").and_then(Value::as_u64).unwrap_or(100) as u32,
        rows: root
            .get("NewsLink")?
            .as_array()?
            .iter()
            .map(|row| (strings(row, "MarketClass"), strings(row, "KeyWord")))
            .collect(),
    })
}

fn news_link() -> Option<&'static NewsLink> {
    static LINK: OnceLock<Option<NewsLink>> = OnceLock::new();
    LINK.get_or_init(|| {
        let path = crate::quote::live::default_install_dir().join("newslink.json");
        let bytes = std::fs::read(path).ok()?;
        parse_news_link(&encoding_rs::GBK.decode(&bytes).0)
    })
    .as_ref()
}

fn has_position_news(market_id: u32) -> bool {
    matches!(market_id, 2..=5 | 20 | 30 | 47) || code_table::is_option_market(market_id)
}

/// The underlying future for an option, otherwise the record itself.
fn news_target(record: CodeRecord) -> CodeRecord {
    if !code_table::is_option_market(record.market_id) {
        return record;
    }
    match (record.underlying_market, record.underlying_name_id) {
        (Some(market), Some(id)) => code_table::lookup_name_id(market, id).unwrap_or(record),
        _ => record,
    }
}

fn keywords(link: &NewsLink, record: &CodeRecord, breed: Option<u32>) -> Vec<String> {
    let market = record.market_id.to_string();
    let breed = format!("{market},{}", breed.unwrap_or(0));
    let find = |key: &str| link.rows.iter().find(|(classes, _)| classes.iter().any(|item| item == key));
    let mut out = find(&breed)
        .or_else(|| find(&market))
        .map(|(_, words)| words.clone())
        .unwrap_or_default();
    if has_position_news(record.market_id) {
        out.push(format!("持仓-{}", record.symbol.to_ascii_uppercase()));
    }
    out
}

fn target(symbol: &str) -> Result<CodeRecord, String> {
    code_table::lookup(symbol)
        .map(news_target)
        .ok_or_else(|| format!("码表里没有合约 {symbol}"))
}

pub fn fetch(symbol: &str) -> Result<(InfoChain, u32), String> {
    let record = target(symbol)?;
    let name_id = record.name_id.ok_or("合约没有 NameID")?;
    let mut body = Vec::new();
    news::pb_varint(&mut body, 1, u64::from(record.market_id));
    news::pb_varint(&mut body, 2, u64::from(name_id));
    let reply = news::request_raw(news::MSG_INFO_CHAIN, 0, body)?;
    Ok((parse_info_chain(&reply), record.decimal))
}

/// Events belong to the continuous main contract of the same product.
fn event_name_id(record: &CodeRecord) -> Option<u32> {
    let breed = plate_kind(record);
    breed
        .and_then(|_| {
            code_table::records_in_markets(&[record.market_id])
                .into_iter()
                .filter(|row| row.name.ends_with("主连"))
                .find(|row| plate_kind(row) == breed)
        })
        .and_then(|row| row.name_id)
        .or(record.name_id)
}

pub fn fetch_events(symbol: &str) -> Result<Vec<NewsItem>, String> {
    let record = target(symbol)?;
    let name_id = event_name_id(&record).ok_or("合约没有 NameID")?;
    let mut body = Vec::new();
    news::pb_varint(&mut body, 1, 2);
    news::pb_varint(&mut body, 2, u64::from(record.market_id));
    news::pb_varint(&mut body, 3, u64::from(name_id));
    news::pb_varint(&mut body, 6, u64::from(PAGE_ROWS));
    news::request_raw(news::MSG_KLINENEWS, 0, body).map(|reply| parse_events(&reply))
}

pub fn fetch_news(symbol: &str, tab: u32) -> Result<Vec<NewsItem>, String> {
    let record = target(symbol)?;
    if tab == TAB_ANNOUNCEMENT {
        let Some(breed) = plate_kind(&record) else {
            return Ok(Vec::new());
        };
        let mut contract = Vec::new();
        news::pb_varint(&mut contract, 1, u64::from(record.market_id));
        news::pb_varint(&mut contract, 2, u64::from(breed));
        let mut body = Vec::new();
        news::pb_varint(&mut body, 2, u64::from(PAGE_ROWS));
        news::pb_bytes(&mut body, 3, &contract);
        news::pb_varint(&mut body, 4, u64::from(TAB_ANNOUNCEMENT));
        return news::request_raw(news::MSG_NEWS_LIST, 1, body)
            .map(|reply| news::parse_list_reply(&reply));
    }
    let link = news_link().ok_or("读不到 newslink.json")?;
    let words = keywords(link, &record, plate_kind(&record));
    if words.is_empty() {
        return Ok(Vec::new());
    }
    news::search(0, link.search_num, words)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn float(out: &mut Vec<u8>, field: u8, value: f32) {
        out.push(field << 3 | 5);
        out.extend_from_slice(&value.to_le_bytes());
    }

    fn gbk(text: &str) -> Vec<u8> {
        encoding_rs::GBK.encode(text).0.into_owned()
    }

    fn row(name: &str, kind: u32, previous: f32, current: f32, unit: &str) -> Vec<u8> {
        let mut out = Vec::new();
        news::pb_bytes(&mut out, 1, &gbk(name));
        news::pb_varint(&mut out, 2, u64::from(kind));
        float(&mut out, 3, previous);
        float(&mut out, 4, current);
        news::pb_bytes(&mut out, 6, &gbk(unit));
        out
    }

    #[test]
    fn info_chain_values_match_the_original_page() {
        let mut force = Vec::new();
        for (field, value) in [(1, 1_798_128_000), (2, 1), (3, 78_567), (4, 79_439), (5, 10), (6, 11), (7, 20), (8, 21)] {
            news::pb_varint(&mut force, field, value);
        }
        let mut consensus = Vec::new();
        float(&mut consensus, 1, -0.2727);
        news::pb_bytes(&mut consensus, 2, b"a");
        for _ in 0..6 {
            news::pb_bytes(&mut consensus, 3, b"b");
        }
        for _ in 0..4 {
            news::pb_bytes(&mut consensus, 4, b"c");
        }
        let mut indicators = Vec::new();
        news::pb_varint(&mut indicators, 1, 1_798_128_000);
        news::pb_bytes(&mut indicators, 2, &row("中国产量", 0, 30_000.0, 30_730.0, "吨"));
        news::pb_bytes(&mut indicators, 2, &row("华东现货价格", 3, 114_700.0, 113_700.0, "元/吨"));
        news::pb_bytes(&mut indicators, 2, &row("基差", 4, 1_560.0, -20.0, "元/桶"));
        let mut payload = Vec::new();
        news::pb_bytes(&mut payload, 4, &force);
        news::pb_bytes(&mut payload, 5, &consensus);
        news::pb_bytes(&mut payload, 6, &indicators);

        let data = parse_info_chain(&payload);
        assert_eq!(data.seats, vec![(5, 78_567, 79_439), (10, 10, 11), (20, 20, 21)]);
        let view = data.consensus.unwrap();
        assert_eq!((view.bullish, view.neutral, view.bearish), (1, 6, 4));
        let output = &data.indicators[0];
        assert_eq!(output.value_text(output.current, 0), "30730.00吨");
        assert_eq!(output.change_text(0), "2.43%");
        let price = &data.indicators[1];
        assert_eq!(price.value_text(price.previous, 0), "114700元/吨");
        assert_eq!(price.change_text(0), "-0.87%");
        let basis = &data.indicators[2];
        assert_eq!(basis.value_text(basis.previous, 0), "1560元/桶（升水）");
        assert_eq!(basis.value_text(basis.current, 0), "-20元/桶（贴水）");
        assert_eq!(basis.change_text(0), "");
    }

    #[test]
    fn missing_sections_stay_empty() {
        assert_eq!(parse_info_chain(&[]), InfoChain::default());
        assert!(parse_events(&[]).is_empty());
    }

    #[test]
    fn keywords_follow_newslink_and_position_rule() {
        let text = "{ \"SearchNum\": 100, // 数量\n \"NewsLink\": [ { \"MarketClass\": [\"5,13\"], \"KeyWord\": [\"镍\", \"沪镍\"] } ] }";
        let link = parse_news_link(text).unwrap();
        let record = CodeRecord {
            symbol: "NI2702".into(),
            market_id: 5,
            ..CodeRecord::default()
        };
        assert_eq!(keywords(&link, &record, Some(13)), ["镍", "沪镍", "持仓-NI2702"]);
        let index = CodeRecord { market_id: 6, ..record };
        assert!(keywords(&link, &index, Some(999)).is_empty());
    }

    #[test]
    fn installed_newslink_parses_when_present() {
        let path = crate::quote::live::default_install_dir().join("newslink.json");
        if path.is_file() {
            let link = news_link().expect("installed newslink.json");
            assert!(link.rows.iter().any(|(_, words)| words.iter().any(|word| word == "沪镍")));
        }
    }
}
