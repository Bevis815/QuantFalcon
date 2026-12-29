// SPDX-License-Identifier: GPL-3.0-only

use crate::contract::market_ids;
use crate::error::CoreError;
use crate::log::{self, Level};
use encoding_rs::GBK;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};

#[derive(Debug, Clone, PartialEq, Default)]
pub struct CodeRecord {
    pub symbol: String,
    pub name: String,
    pub market_id: u32,
    pub market: String,
    pub decimal: u32,
    pub min_price: Option<f32>,
    pub name_id: Option<u32>,
    pub code: Option<u32>,
    /// `pb_Contract.ClassID`. Proto3 omits 0.
    pub class_id: Option<u32>,
    /// `pb_FutContract.Unit`. Proto3 omits 0. Arbitrage rows leave this empty.
    pub unit: Option<u32>,
    /// Option strike from `pb_OptionCont.StrikePrice`.
    pub strike: Option<f32>,
    /// `pb_OptionCont.CPFlag`. Proto3 omits 0, which is the call side on the local SSE pair.
    pub cp_flag: Option<u32>,
    pub underlying_market: Option<u32>,
    pub underlying_name_id: Option<u32>,
    pub underlying_symbol: Option<String>,
    /// Last trade day as `YYYYMMDD` from the option chain or `lastdate`.
    pub last_trade_date: Option<u32>,
    /// `pb_FutContract.CNameSimple`. Empty when the table omits it.
    pub simple_name: Option<String>,
    /// Raw `pb_FutContract.Type` bytes. Local SHFE/CFFEX rows use byte 3 for
    /// 普通/加权/主连 and byte 4 as the main-contract flag.
    pub type_bytes: Vec<u8>,
}

impl CodeRecord {
    /// `1` 普通, `2` 加权, `4` 连续, `8` 主连. Names cover rows whose Type is empty.
    pub fn series_bit(&self) -> u32 {
        if self.name.ends_with("加权") || self.type_bytes.get(3) == Some(&2) {
            return 2;
        }
        if self.name.ends_with("主连") {
            return 8;
        }
        if ["当月", "下月", "下季", "隔季"]
            .iter()
            .any(|suffix| self.name.ends_with(suffix))
        {
            return 4;
        }
        if self.type_bytes.get(3) == Some(&3) {
            return 4;
        }
        1
    }

    /// Type byte 4 is `1` on the local main month, for example `IF2701` and `RB2701`.
    pub fn is_main_contract(&self) -> bool {
        self.type_bytes.get(4) == Some(&1) || self.name.contains("主力")
    }
}

#[derive(Default)]
struct Catalog {
    loaded: bool,
    source: String,
    by_symbol: HashMap<String, CodeRecord>,
    by_name_id: HashMap<(u32, u32), String>,
    by_market: HashMap<u32, Vec<String>>,
    /// Later records that share a symbol with an earlier market (000001 上证指数 / 平安银行).
    shadowed: Vec<CodeRecord>,
    wizard: Option<Vec<WizardEntry>>,
}

fn rebuild_indexes(catalog: &mut Catalog) {
    catalog.by_name_id.clear();
    catalog.by_market.clear();
    for record in catalog.by_symbol.values() {
        if let Some(name_id) = record.name_id {
            catalog
                .by_name_id
                .entry((record.market_id, name_id))
                .or_insert_with(|| record.symbol.clone());
        }
        catalog
            .by_market
            .entry(record.market_id)
            .or_default()
            .push(record.symbol.clone());
    }
}

static CATALOG: LazyLock<Mutex<Catalog>> = LazyLock::new(|| Mutex::new(Catalog::default()));

fn lock() -> std::sync::MutexGuard<'static, Catalog> {
    CATALOG.lock().unwrap_or_else(|e| e.into_inner())
}

fn candidate_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Ok(dir) = std::env::var(crate::local_values::ENV_CODETABLE_DIR) {
        dirs.push(PathBuf::from(dir));
    }
    dirs.push(PathBuf::from(crate::local_values::path_marketdata_codetable()));
    dirs
}

fn market_name(id: u32) -> String {
    if let Some(name) = option_market_name(id) {
        return name.to_owned();
    }
    match id {
        6 => return crate::local_values::VALUE.to_owned(),
        28 => return "贵金属".to_owned(),
        55 => return "FX".to_owned(),
        _ => {}
    }
    market_ids()
        .into_iter()
        .find(|row| row.id == id)
        .map(|row| row.english_name)
        .unwrap_or_else(|| format!("M{id}"))
}

/// Option market ids come from `MarketData/CodeTable/{id}.dat` `pb_MarketOptChain`.
/// `MarketEName.ini` leaves these ids blank; folder names are the local Data directories.
pub fn option_market_name(id: u32) -> Option<&'static str> {
    match id {
        21 => Some("广州期权"),
        25 => Some("郑州期权"),
        26 => Some("上海期权"),
        29 => Some("上证期权"),
        31 => Some("能源期权"),
        32 => Some("深证期权"),
        39 => Some("大连期权"),
        45 => Some("中金期权"),
        _ => None,
    }
}

pub fn is_option_market(id: u32) -> bool {
    option_market_name(id).is_some()
}

fn decode_text(bytes: &[u8]) -> String {
    // QuantFalcon CodeTable CName is GBK. Some GBK pairs, such as 欧元纽元, are also valid UTF-8.
    if bytes.iter().all(|byte| *byte < 0x80) {
        return String::from_utf8_lossy(bytes)
            .trim_end_matches('\0')
            .trim()
            .to_owned();
    }
    let (text, _, _) = GBK.decode(bytes);
    text.trim_end_matches('\0').trim().to_owned()
}

struct Cursor<'a> {
    buf: &'a [u8],
    i: usize,
}

impl<'a> Cursor<'a> {
    fn new(buf: &'a [u8]) -> Self {
        Self { buf, i: 0 }
    }

    fn remaining(&self) -> bool {
        self.i < self.buf.len()
    }

    fn varint(&mut self) -> Result<u64, CoreError> {
        let mut shift = 0;
        let mut value = 0u64;
        loop {
            if self.i >= self.buf.len() {
                return Err(CoreError::invalid("codetable", "truncated protobuf varint"));
            }
            let byte = self.buf[self.i];
            self.i += 1;
            value |= u64::from(byte & 0x7f) << shift;
            if byte < 0x80 {
                return Ok(value);
            }
            shift += 7;
            if shift > 63 {
                return Err(CoreError::invalid("codetable", "protobuf varint is too long"));
            }
        }
    }

    fn bytes(&mut self) -> Result<&'a [u8], CoreError> {
        let len = self.varint()? as usize;
        if self.i + len > self.buf.len() {
            return Err(CoreError::invalid("codetable", "truncated protobuf bytes"));
        }
        let slice = &self.buf[self.i..self.i + len];
        self.i += len;
        Ok(slice)
    }

    fn skip(&mut self, wire: u8) -> Result<(), CoreError> {
        match wire {
            0 => {
                self.varint()?;
            }
            1 => {
                if self.i + 8 > self.buf.len() {
                    return Err(CoreError::invalid("codetable", "truncated fixed64"));
                }
                self.i += 8;
            }
            2 => {
                self.bytes()?;
            }
            5 => {
                if self.i + 4 > self.buf.len() {
                    return Err(CoreError::invalid("codetable", "truncated fixed32"));
                }
                self.i += 4;
            }
            _ => {
                return Err(CoreError::invalid(
                    "codetable",
                    format!("unsupported protobuf wire type {wire}"),
                ));
            }
        }
        Ok(())
    }
}

fn read_f32(bytes: &[u8]) -> Result<f32, CoreError> {
    let raw: [u8; 4] = bytes
        .try_into()
        .map_err(|_| CoreError::invalid("codetable", "MinPrice is not 4 bytes"))?;
    Ok(f32::from_le_bytes(raw))
}

fn decode_fut(
    buf: &[u8],
) -> Result<(String, String, String, Vec<u8>, Option<f32>, Option<u32>), CoreError> {
    let mut cur = Cursor::new(buf);
    let mut ename = String::new();
    let mut cname = String::new();
    let mut simple = String::new();
    let mut type_bytes = Vec::new();
    let mut min_price = None;
    let mut unit = None;
    while cur.remaining() {
        let key = cur.varint()?;
        let field = (key >> 3) as u32;
        let wire = (key & 7) as u8;
        match (field, wire) {
            (1, 0) => unit = Some(cur.varint()? as u32),
            (2, 5) => {
                if cur.i + 4 > cur.buf.len() {
                    return Err(CoreError::invalid("codetable", "truncated MinPrice"));
                }
                min_price = Some(read_f32(&cur.buf[cur.i..cur.i + 4])?);
                cur.i += 4;
            }
            (3, 2) => ename = decode_text(cur.bytes()?),
            (4, 2) => cname = decode_text(cur.bytes()?),
            (5, 2) => type_bytes = cur.bytes()?.to_vec(),
            (6, 2) => simple = decode_text(cur.bytes()?),
            _ => cur.skip(wire)?,
        }
    }
    Ok((ename, cname, simple, type_bytes, min_price, unit))
}

fn decode_arbi(buf: &[u8]) -> Result<(String, Option<f32>), CoreError> {
    let mut cur = Cursor::new(buf);
    let mut id = String::new();
    let mut min_price = None;
    while cur.remaining() {
        let key = cur.varint()?;
        let field = (key >> 3) as u32;
        let wire = (key & 7) as u8;
        match (field, wire) {
            (1, 5) => {
                if cur.i + 4 > cur.buf.len() {
                    return Err(CoreError::invalid("codetable", "truncated arbi MinPrice"));
                }
                min_price = Some(read_f32(&cur.buf[cur.i..cur.i + 4])?);
                cur.i += 4;
            }
            (2, 2) => id = decode_text(cur.bytes()?),
            _ => cur.skip(wire)?,
        }
    }
    Ok((id, min_price))
}

fn decode_contract(market_id: u32, buf: &[u8]) -> Result<Option<CodeRecord>, CoreError> {
    let mut cur = Cursor::new(buf);
    let mut decimal = 0u32;
    let mut name_id = None;
    let mut class_id = None;
    let mut code = None;
    let mut symbol = String::new();
    let mut name = String::new();
    let mut min_price = None;
    let mut unit = None;
    let mut simple_name = None;
    let mut type_bytes = Vec::new();
    while cur.remaining() {
        let key = cur.varint()?;
        let field = (key >> 3) as u32;
        let wire = (key & 7) as u8;
        match (field, wire) {
            (2, 0) => name_id = Some(cur.varint()? as u32),
            (3, 0) => class_id = Some(cur.varint()? as u32),
            (4, 0) => decimal = cur.varint()? as u32,
            (7, 2) => {
                let (ename, cname, simple, types, min, fut_unit) = decode_fut(cur.bytes()?)?;
                if !ename.is_empty() {
                    symbol = ename;
                }
                if !cname.is_empty() {
                    name = cname;
                }
                if !simple.is_empty() {
                    simple_name = Some(simple);
                }
                type_bytes = types;
                min_price = min;
                unit = fut_unit;
            }
            (8, 2) => {
                let (id, min) = decode_arbi(cur.bytes()?)?;
                if symbol.is_empty() {
                    symbol = id;
                }
                if min_price.is_none() {
                    min_price = min;
                }
            }
            (9, 0) => code = Some(cur.varint()? as u32),
            _ => cur.skip(wire)?,
        }
    }
    if symbol.is_empty() {
        if name.is_empty() {
            return Ok(None);
        }
        symbol = name.clone();
    }
    if name.is_empty() {
        name = symbol.clone();
    }
    Ok(Some(CodeRecord {
        symbol: symbol.to_ascii_uppercase(),
        name,
        market_id,
        market: market_name(market_id),
        decimal,
        min_price,
        name_id,
        code,
        class_id,
        unit,
        simple_name,
        type_bytes,
        ..CodeRecord::default()
    }))
}

/// Decodes one `pb_Market` file. Used by the loader and by unit tests.
pub fn decode_market_file(bytes: &[u8]) -> Result<Vec<CodeRecord>, CoreError> {
    let mut cur = Cursor::new(bytes);
    let mut market_id = 0u32;
    let mut contracts = Vec::new();
    while cur.remaining() {
        let key = cur.varint()?;
        let field = (key >> 3) as u32;
        let wire = (key & 7) as u8;
        match (field, wire) {
            (1, 0) => market_id = cur.varint()? as u32,
            (2, 2) => {
                if let Some(record) = decode_contract(market_id, cur.bytes()?)? {
                    contracts.push(record);
                }
            }
            _ => cur.skip(wire)?,
        }
    }
    Ok(contracts)
}

fn load_dir(dir: &Path, shadowed: &mut Vec<CodeRecord>) -> Result<HashMap<String, CodeRecord>, CoreError> {
    let mut map: HashMap<String, CodeRecord> = HashMap::new();
    let mut options = Vec::new();
    let entries = std::fs::read_dir(dir).map_err(|err| CoreError::storage(err.to_string()))?;
    for entry in entries {
        let entry = entry.map_err(|err| CoreError::storage(err.to_string()))?;
        let path = entry.path();
        if path.extension().and_then(|ext| ext.to_str()) != Some("dat") {
            continue;
        }
        let bytes = std::fs::read(&path).map_err(|err| CoreError::storage(err.to_string()))?;
        if looks_like_opt_chain(&bytes) {
            match decode_opt_chain(&bytes) {
                Ok(records) => options.extend(records),
                Err(err) => {
                    log::write(
                        Level::Warn,
                        "codetable",
                        format!("{}: {err}", path.display()),
                    );
                }
            }
            continue;
        }
        match decode_market_file(&bytes) {
            Ok(records) => {
                for record in records {
                    if let Some(existing) = map.get(&record.symbol) {
                        if existing.market_id != record.market_id || existing.name != record.name {
                            shadowed.push(record);
                        }
                    } else {
                        map.insert(record.symbol.clone(), record);
                    }
                }
            }
            Err(err) => {
                log::write(
                    Level::Warn,
                    "codetable",
                    format!("{}: {err}", path.display()),
                );
            }
        }
    }
    // Shanghai indexes and Shenzhen stocks share numeric codes. Keep the first
    // symbol and give the other security a market suffix so both can be opened.
    shadowed.retain_mut(|record| {
        let suffix = match record.market_id {
            0 => "SH",
            1 => "SZ",
            24 => "BJ",
            _ => return true,
        };
        let Some(existing) = map.get(&record.symbol) else { return true };
        if existing.market_id == record.market_id
            || record.symbol.len() != 6
            || !record.symbol.chars().all(|c| c.is_ascii_digit())
        {
            return true;
        }
        let alias = format!("{}.{suffix}", record.symbol);
        if map.contains_key(&alias) {
            return true;
        }
        record.symbol = alias.clone();
        map.insert(alias, record.clone());
        false
    });
    let mut by_name_id = HashMap::new();
    for record in map.values() {
        if let Some(name_id) = record.name_id {
            by_name_id.insert((record.market_id, name_id), record.symbol.clone());
        }
    }
    for mut record in options {
        if let (Some(market), Some(name_id)) = (record.underlying_market, record.underlying_name_id) {
            record.underlying_symbol = by_name_id.get(&(market, name_id)).cloned();
        }
        if let Some(existing) = map.get(&record.symbol) {
            if existing.market_id != record.market_id || existing.name != record.name {
                shadowed.push(record);
            }
        } else {
            map.insert(record.symbol.clone(), record);
        }
    }
    Ok(map)
}

/// `pb_Market.contract` is length-delimited. `pb_MarketOptChain.Version` is a varint.
fn looks_like_opt_chain(bytes: &[u8]) -> bool {
    let mut cur = Cursor::new(bytes);
    let mut saw_market = false;
    while cur.remaining() {
        let Ok(key) = cur.varint() else {
            return false;
        };
        let field = (key >> 3) as u32;
        let wire = (key & 7) as u8;
        if field == 1 && wire == 0 {
            let Ok(market) = cur.varint() else {
                return false;
            };
            saw_market = is_option_market(market as u32);
            continue;
        }
        if field == 2 {
            return saw_market && wire == 0;
        }
        if cur.skip(wire).is_err() {
            return false;
        }
    }
    false
}

#[derive(Default)]
struct OptRule {
    obj_market: u32,
    obj_name_id: u32,
    tab1: String,
    tab2: String,
    last_trade: Option<u32>,
    exe_date: Option<i64>,
    format_name: String,
    /// pb rule field 8 `Decimal`; proto3 omits 0.
    decimal: u32,
    min_price: Option<f32>,
    unit: Option<u32>,
    opt_market: u32,
}

fn decode_opt_rule(buf: &[u8]) -> Result<OptRule, CoreError> {
    let mut cur = Cursor::new(buf);
    let mut rule = OptRule::default();
    while cur.remaining() {
        let key = cur.varint()?;
        let field = (key >> 3) as u32;
        let wire = (key & 7) as u8;
        match (field, wire) {
            (1, 0) => rule.obj_market = cur.varint()? as u32,
            (2, 0) => rule.obj_name_id = cur.varint()? as u32,
            (3, 2) => rule.tab1 = decode_text(cur.bytes()?),
            (4, 2) => rule.tab2 = decode_text(cur.bytes()?),
            (8, 0) => rule.decimal = cur.varint()? as u32,
            (9, 5) => {
                if cur.i + 4 > cur.buf.len() {
                    return Err(CoreError::invalid("codetable", "truncated option ChangePrice"));
                }
                rule.min_price = Some(read_f32(&cur.buf[cur.i..cur.i + 4])?);
                cur.i += 4;
            }
            (10, 0) => rule.unit = Some(cur.varint()? as u32),
            (11, 0) => rule.last_trade = unix_to_yyyymmdd(cur.varint()? as i64),
            (12, 0) => rule.exe_date = Some(cur.varint()? as i64),
            (13, 2) => rule.format_name = decode_text(cur.bytes()?),
            (18, 0) => rule.opt_market = cur.varint()? as u32,
            _ => cur.skip(wire)?,
        }
    }
    Ok(rule)
}

fn decode_opt_cont(buf: &[u8]) -> Result<(u32, u32, Option<i64>, Vec<(u32, Option<u32>, f32, u32)>), CoreError> {
    let mut cur = Cursor::new(buf);
    let mut obj_market = 0u32;
    let mut obj_name_id = 0u32;
    let mut exe_date = None;
    let mut options = Vec::new();
    while cur.remaining() {
        let key = cur.varint()?;
        let field = (key >> 3) as u32;
        let wire = (key & 7) as u8;
        match (field, wire) {
            (1, 0) => obj_market = cur.varint()? as u32,
            (2, 0) => obj_name_id = cur.varint()? as u32,
            (3, 0) => exe_date = Some(cur.varint()? as i64),
            (6, 2) => options.push(decode_option_cont(cur.bytes()?)?),
            _ => cur.skip(wire)?,
        }
    }
    Ok((obj_market, obj_name_id, exe_date, options))
}

fn decode_option_cont(buf: &[u8]) -> Result<(u32, Option<u32>, f32, u32), CoreError> {
    let mut cur = Cursor::new(buf);
    let mut name_id = 0u32;
    let mut code = None;
    let mut strike = 0.0f32;
    let mut cp_flag = 0u32;
    while cur.remaining() {
        let key = cur.varint()?;
        let field = (key >> 3) as u32;
        let wire = (key & 7) as u8;
        match (field, wire) {
            (2, 0) => name_id = cur.varint()? as u32,
            (3, 0) => code = Some(cur.varint()? as u32),
            (4, 5) => {
                if cur.i + 4 > cur.buf.len() {
                    return Err(CoreError::invalid("codetable", "truncated StrikePrice"));
                }
                strike = read_f32(&cur.buf[cur.i..cur.i + 4])?;
                cur.i += 4;
            }
            (4, 1) => {
                if cur.i + 8 > cur.buf.len() {
                    return Err(CoreError::invalid("codetable", "truncated StrikePrice"));
                }
                let raw: [u8; 8] = cur.buf[cur.i..cur.i + 8]
                    .try_into()
                    .map_err(|_| CoreError::invalid("codetable", "StrikePrice is not 8 bytes"))?;
                strike = f64::from_le_bytes(raw) as f32;
                cur.i += 8;
            }
            (5, 0) => cp_flag = cur.varint()? as u32,
            _ => cur.skip(wire)?,
        }
    }
    Ok((name_id, code, strike, cp_flag))
}

/// Decodes one `pb_MarketOptChain` file.
pub fn decode_opt_chain(bytes: &[u8]) -> Result<Vec<CodeRecord>, CoreError> {
    let mut cur = Cursor::new(bytes);
    let mut market_id = 0u32;
    let mut rules = Vec::new();
    let mut conts = Vec::new();
    while cur.remaining() {
        let key = cur.varint()?;
        let field = (key >> 3) as u32;
        let wire = (key & 7) as u8;
        match (field, wire) {
            (1, 0) => market_id = cur.varint()? as u32,
            (3, 2) => rules.push(decode_opt_rule(cur.bytes()?)?),
            (4, 2) => conts.push(decode_opt_cont(cur.bytes()?)?),
            _ => cur.skip(wire)?,
        }
    }
    let mut out = Vec::new();
    for (obj_market, obj_name_id, exe_date, options) in conts {
        let Some(rule) = rules.iter().find(|rule| {
            rule.obj_name_id == obj_name_id
                && (rule.obj_market == obj_market || rule.obj_market == 0 || obj_market == 0)
                && (exe_date.is_none() || rule.exe_date == exe_date || rule.exe_date.is_none())
        }) else {
            continue;
        };
        let opt_market = if rule.opt_market != 0 {
            rule.opt_market
        } else {
            market_id
        };
        for (name_id, code, strike, cp_flag) in options {
            let display_code = option_display_code(rule, strike, cp_flag, name_id);
            let symbol = option_symbol(rule, strike, cp_flag, code, name_id);
            let name = if rule.tab1.is_empty() {
                display_code.clone()
            } else {
                option_rank_name(&rule.tab1, &display_code)
            };
            out.push(CodeRecord {
                symbol,
                name,
                market_id: opt_market,
                market: market_name(opt_market),
                decimal: rule.decimal,
                min_price: rule.min_price,
                name_id: Some(name_id),
                code,
                class_id: None,
                unit: rule.unit,
                strike: Some(strike),
                cp_flag: Some(cp_flag),
                underlying_market: Some(rule.obj_market),
                underlying_name_id: Some(rule.obj_name_id),
                underlying_symbol: None,
                last_trade_date: rule.last_trade,
                simple_name: if rule.tab2.is_empty() { None } else { Some(rule.tab2.clone()) },
                type_bytes: Vec::new(),
            });
        }
    }
    Ok(out)
}

fn option_display_code(rule: &OptRule, strike: f32, cp_flag: u32, name_id: u32) -> String {
    let letter = if cp_flag == 0 { "C" } else { "P" };
    let (year, month) = rule
        .exe_date
        .and_then(unix_to_ymd)
        .map(|(year, month, _)| (year, month))
        .unwrap_or((0, 0));
    let mut text = if rule.format_name.is_empty() {
        rule.tab2.clone()
    } else {
        rule.format_name.clone()
    };
    text = text.replace("@EY", &format!("{:02}", year % 100));
    text = text.replace("@EM", &format!("{month:02}"));
    text = text.replace("@C", &rule.tab2);
    text = text.replace("@F", letter);
    text = text.replace("@P", &format_strike(strike));
    if text.is_empty() {
        format!("OPT{name_id}")
    } else {
        text
    }
}

fn option_rank_name(tab1: &str, code: &str) -> String {
    if tab1.is_empty() || code.starts_with(tab1) {
        return code.to_owned();
    }
    // SSE and SZSE rules already store the Chinese product in FormatName.
    if code.chars().next().is_some_and(|ch| !ch.is_ascii()) {
        return code.to_owned();
    }
    let tail_at = tab1
        .char_indices()
        .find(|(_, ch)| ch.is_ascii_alphanumeric())
        .map(|(index, _)| index);
    if let Some(index) = tail_at {
        let tail = &tab1[index..];
        if !tail.is_empty()
            && code.len() >= tail.len()
            && code.as_bytes()[..tail.len()].eq_ignore_ascii_case(tail.as_bytes())
        {
            return format!("{}{code}", &tab1[..index]);
        }
    }
    format!("{tab1}{code}")
}

fn option_symbol(rule: &OptRule, strike: f32, cp_flag: u32, code: Option<u32>, name_id: u32) -> String {
    if let Some(code) = code {
        return code.to_string();
    }
    option_display_code(rule, strike, cp_flag, name_id).to_ascii_uppercase()
}

fn format_strike(strike: f32) -> String {
    let text = format!("{strike:.6}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

fn unix_to_ymd(seconds: i64) -> Option<(i32, u32, u32)> {
    let local = seconds + 8 * 3600;
    let days = local.div_euclid(86_400);
    Some(civil_from_unix_days(days))
}

fn unix_to_yyyymmdd(seconds: i64) -> Option<u32> {
    let (year, month, day) = unix_to_ymd(seconds)?;
    Some(year as u32 * 10_000 + month * 100 + day)
}

fn civil_from_unix_days(days: i64) -> (i32, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = (if mp < 10 { mp + 3 } else { mp - 9 }) as u32;
    let year = (y + i64::from(month <= 2)) as i32;
    (year, month, day)
}

/// Reads the local `CodeTable` files again, for 更新交易所码表.
pub fn reload_catalog() -> Result<usize, CoreError> {
    let mut catalog = lock();
    catalog.loaded = false;
    catalog.wizard = None;
    drop(catalog);
    load_catalog()
}

pub fn load_catalog() -> Result<usize, CoreError> {
    let mut catalog = lock();
    if catalog.loaded {
        return Ok(catalog.by_symbol.len());
    }
    for dir in candidate_dirs() {
        if !dir.is_dir() {
            continue;
        }
        let mut shadowed = Vec::new();
        let map = load_dir(&dir, &mut shadowed)?;
        if map.is_empty() {
            continue;
        }
        catalog.by_symbol = map;
        catalog.shadowed = shadowed;
        rebuild_indexes(&mut catalog);
        catalog.wizard = None;
        catalog.source = dir.display().to_string();
        catalog.loaded = true;
        crate::quote_board::invalidate_contract_cache();
        log::write(
            Level::Info,
            "codetable",
            format!("loaded {} contracts from {}", catalog.by_symbol.len(), catalog.source),
        );
        return Ok(catalog.by_symbol.len());
    }
    catalog.loaded = true;
    catalog.source = "missing".into();
    Ok(0)
}

/// Contracts from the local CodeTable, in file order. Does not include quote prices.
pub fn all_records() -> Vec<CodeRecord> {
    let catalog = lock();
    let mut records: Vec<CodeRecord> = catalog.by_symbol.values().cloned().collect();
    records.sort_by(|a, b| {
        a.market_id
            .cmp(&b.market_id)
            .then(a.name_id.unwrap_or(u32::MAX).cmp(&b.name_id.unwrap_or(u32::MAX)))
            .then(a.symbol.cmp(&b.symbol))
    });
    records
}

pub fn lookup(symbol: &str) -> Option<CodeRecord> {
    let catalog = lock();
    catalog.by_symbol.get(&symbol.to_ascii_uppercase()).cloned()
}

pub fn lookup_name_id(market_id: u32, name_id: u32) -> Option<CodeRecord> {
    let catalog = lock();
    let symbol = catalog.by_name_id.get(&(market_id, name_id))?;
    catalog.by_symbol.get(symbol).cloned()
}

/// Catalog rows for the given markets. Clones only the matching contracts.
pub fn records_in_markets(markets: &[u32]) -> Vec<CodeRecord> {
    let catalog = lock();
    let mut records = Vec::new();
    for market in markets {
        let Some(symbols) = catalog.by_market.get(market) else {
            continue;
        };
        for symbol in symbols {
            if let Some(record) = catalog.by_symbol.get(symbol) {
                records.push(record.clone());
            }
        }
    }
    records
}

/// Option markets present in the loaded CodeTable.
pub fn option_market_ids() -> Vec<u32> {
    let catalog = lock();
    let mut markets: Vec<u32> = catalog
        .by_market
        .keys()
        .copied()
        .filter(|market| is_option_market(*market))
        .collect();
    markets.sort_unstable();
    markets
}

/// Local option-market rows, without cloning the rest of the CodeTable.
pub fn option_market_records() -> Vec<CodeRecord> {
    let catalog = lock();
    let mut records = Vec::new();
    for (market, symbols) in &catalog.by_market {
        if !is_option_market(*market) {
            continue;
        }
        for symbol in symbols {
            if let Some(record) = catalog.by_symbol.get(symbol) {
                records.push(record.clone());
            }
        }
    }
    records
}

/// Resolve a local catalog row by market id and `pb_Contract.Code`.
pub fn lookup_market_code(market_id: u32, code: u32) -> Option<CodeRecord> {
    let catalog = lock();
    catalog
        .by_symbol
        .values()
        .find(|record| record.market_id == market_id && record.code == Some(code))
        .cloned()
}

/// Resolve a 合约代码 (`pb_Contract.Code`) or an English contract code.
pub fn lookup_code(code: &str) -> Option<CodeRecord> {
    let trimmed = code.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Ok(number) = trimmed.parse::<u32>() {
        let catalog = lock();
        if let Some(record) = catalog
            .by_symbol
            .values()
            .find(|record| record.code == Some(number))
        {
            return Some(record.clone());
        }
    }
    lookup(trimmed)
}

pub fn display_name(symbol: &str) -> Option<String> {
    lookup(symbol).map(|record| record.name)
}

pub fn catalog_status() -> String {
    let catalog = lock();
    if !catalog.loaded {
        return "合约表尚未载入".into();
    }
    if catalog.by_symbol.is_empty() {
        return "未找到可解码的 CodeTable 目录".into();
    }
    format!(
        "合约表 {} 条 · {}",
        catalog.by_symbol.len(),
        catalog.source
    )
}

/// One 键盘精灵 row: a contract under one of its aliases.
#[derive(Debug, Clone)]
struct WizardEntry {
    /// The string the query is matched against (lowercase): the exchange code, or the pinyin initials.
    key: String,
    /// Displayed code: the exchange code or the pinyin initials; 合约代码 for long non-futures names.
    code: String,
    name: String,
    market: String,
    symbol: String,
    market_id: u32,
    name_id: u32,
    is_main_contract: bool,
    /// `false`: exchange code (`j2701`, `IF2701`); `true`: pinyin initials (`JT2701`, `HYJQ`).
    pinyin: bool,
    /// Domestic futures exchanges (CZCE, DCE, SHFE, GFEX, INE, CFFEX): ranked before stocks and funds.
    futures: bool,
    /// Name-only alias of a Latin-named stock (`RepayHoldings` → 61442): never an exact hit.
    name_only: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WizardMatch {
    pub code: String,
    pub name: String,
    pub market: String,
    pub symbol: String,
    pub is_main_contract: bool,
}

/// Exchange codes keep their exchange case: DCE/SHFE/INE/GFEX lowercase, CZCE/CFFEX uppercase.
fn display_symbol(symbol: &str, market: &str) -> String {
    match market {
        "DCE" | "SHFE" | "INE" | "GFEX" => symbol.to_ascii_lowercase(),
        _ => symbol.to_ascii_uppercase(),
    }
}

fn build_wizard(catalog: &Catalog) -> Vec<WizardEntry> {
    let index = crate::quote_board::market_index();
    let labels = crate::quote_board::security_labels();
    let mut out = Vec::new();
    for record in catalog.by_symbol.values().chain(catalog.shadowed.iter()) {
        let info = index.get(&record.market_id);
        let market_type = info.map(|row| row.market_type).unwrap_or(0);
        if is_option_market(record.market_id) || matches!(market_type, 2 | 3 | 4 | 5 | 9 | 12) {
            continue;
        }
        if record.symbol.contains('&') || record.symbol.starts_with("SP ") {
            continue;
        }
        let symbol_key = record.symbol.to_ascii_uppercase();
        let market_cn = labels
            .get(&(record.market_id, symbol_key.clone()))
            .cloned()
            .or_else(|| {
                // A few SZSE main-board stocks (000001 平安银行) are missing from mainbord.json.
                let fallback = match (record.market_id, symbol_key.get(..2)) {
                    (0, Some("60")) => Some("上证A股"),
                    (1, Some("00")) | (1, Some("30")) => Some("深证A股"),
                    _ => None,
                };
                fallback.map(str::to_owned)
            })
            .or_else(|| info.map(|row| row.name.clone()).filter(|name| !name.is_empty()))
            .unwrap_or_else(|| record.market.clone());
        let display = display_symbol(&record.symbol, &record.market);
        let name_id = record.name_id.unwrap_or(u32::MAX);
        let is_main_contract = record.is_main_contract();
        let futures_market = matches!(record.market_id, 2 | 3 | 4 | 5 | 20 | 30 | 47 | 64);
        if display.chars().any(|ch| ch.is_ascii_alphabetic()) {
            out.push(WizardEntry {
                key: display.to_ascii_lowercase(),
                code: display.clone(),
                name: record.name.clone(),
                market: market_cn.clone(),
                symbol: record.symbol.clone(),
                market_id: record.market_id,
                name_id,
                is_main_contract,
                pinyin: false,
                futures: futures_market,
                name_only: false,
            });
        }
        let name = &record.name;
        let pinyin = crate::pinyin::pinyin_code(name);
        if !name.chars().any(crate::pinyin::is_cjk) {
            // Latin names such as US `RepayHoldings` match by name letters and show 合约代码.
            let code = record
                .code
                .map(|code| code.to_string())
                .unwrap_or_else(|| display.clone());
            if futures_market || !pinyin.chars().any(|ch| ch.is_ascii_alphabetic()) || code.eq_ignore_ascii_case(&display) {
                continue;
            }
            out.push(WizardEntry {
                key: pinyin.to_ascii_lowercase(),
                code,
                name: name.clone(),
                market: market_cn,
                symbol: record.symbol.clone(),
                market_id: record.market_id,
                name_id,
                is_main_contract,
                pinyin: true,
                futures: false,
                name_only: true,
            });
            continue;
        }
        if !pinyin.chars().any(|ch| ch.is_ascii_alphabetic()) {
            continue;
        }
        let futures = market_type == 1;
        let code = if futures || (crate::pinyin::is_pure_cjk(name) && crate::pinyin::cjk_count(name) <= 4) {
            pinyin.clone()
        } else {
            record
                .code
                .map(|code| code.to_string())
                .unwrap_or_else(|| display.clone())
        };
        if code.eq_ignore_ascii_case(&display) {
            continue;
        }
        out.push(WizardEntry {
            key: pinyin.to_ascii_lowercase(),
            code,
            name: name.clone(),
            market: market_cn,
            symbol: record.symbol.clone(),
            market_id: record.market_id,
            name_id,
            is_main_contract,
            pinyin: true,
            futures: futures_market,
            name_only: false,
        });
    }
    out
}

fn search_by_name(catalog: &Catalog, entries: &[WizardEntry], q: &str, limit: usize) -> Vec<WizardMatch> {
    let by_number = q.chars().all(|ch| ch.is_ascii_digit());
    let mut hits = Vec::new();
    let mut seen = HashSet::new();
    for entry in entries {
        let record = catalog.by_symbol.get(&entry.symbol).filter(|record| record.market_id == entry.market_id);
        let code = record.and_then(|record| record.code).map(|code| code.to_string()).unwrap_or_default();
        let pos = if by_number {
            if !code.starts_with(q) && !entry.symbol.starts_with(q) {
                continue;
            }
            0
        } else {
            let Some(pos) = entry.name.to_ascii_lowercase().find(q) else { continue };
            pos
        };
        if !seen.insert((entry.market_id, &entry.symbol)) {
            continue;
        }
        let number = if code.is_empty() { entry.symbol.clone() } else { code };
        hits.push(((pos > 0, !entry.futures, !entry.is_main_contract, entry.name.len(), entry.name_id), number, entry));
    }
    hits.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.2.symbol.cmp(&b.2.symbol)));
    if limit > 0 {
        hits.truncate(limit);
    }
    hits.into_iter()
        .map(|(_, number, entry)| WizardMatch {
            code: entry.name.clone(),
            name: number,
            market: entry.market.clone(),
            symbol: entry.symbol.clone(),
            is_main_contract: entry.is_main_contract,
        })
        .collect()
}

/// 键盘精灵 candidates for a typed query: codes and pinyin initials, Chinese names, or a number of
/// three digits and more (shorter ones are period codes).
pub fn search_wizard(query: &str, limit: usize) -> Vec<WizardMatch> {
    let q = query.trim().to_ascii_lowercase();
    let named = q.chars().any(crate::pinyin::is_cjk) || (q.len() >= 3 && q.chars().all(|ch| ch.is_ascii_digit()));
    if q.is_empty() || !(named || q.chars().any(|ch| ch.is_ascii_alphabetic())) {
        return Vec::new();
    }
    let mut catalog = lock();
    if catalog.wizard.is_none() {
        let built = build_wizard(&catalog);
        catalog.wizard = Some(built);
    }
    let entries = catalog.wizard.as_deref().unwrap_or(&[]);
    if named {
        return search_by_name(&catalog, entries, &q, limit);
    }
    struct Hit<'a> {
        entry: &'a WizardEntry,
        tier: u8,
        pos: usize,
    }
    let mut hits: Vec<Hit> = Vec::new();
    for entry in entries {
        let Some(pos) = entry.key.find(&q) else { continue };
        let exact = pos == 0 && entry.key.len() == q.len() && !entry.name_only;
        let block = if entry.futures {
            2
        } else if entry.pinyin {
            7
        } else {
            6
        };
        let tier = if exact {
            0
        } else {
            block + if pos == 0 { 0 } else { 2 } + if entry.pinyin && entry.futures { 1 } else { 0 }
        };
        hits.push(Hit { entry, tier, pos });
    }
    hits.sort_by(|a, b| {
        (a.tier, a.pos, a.entry.key.len())
            .cmp(&(b.tier, b.pos, b.entry.key.len()))
            .then_with(|| a.entry.key.cmp(&b.entry.key))
            .then_with(|| a.entry.pinyin.cmp(&b.entry.pinyin))
            .then_with(|| a.entry.market_id.cmp(&b.entry.market_id))
            .then_with(|| a.entry.name_id.cmp(&b.entry.name_id))
            .then_with(|| a.entry.symbol.cmp(&b.entry.symbol))
    });
    if limit > 0 && hits.len() > limit {
        hits.truncate(limit);
    }
    hits.into_iter()
        .map(|hit| WizardMatch {
            code: hit.entry.code.clone(),
            name: hit.entry.name.clone(),
            market: hit.entry.market.clone(),
            symbol: hit.entry.symbol.clone(),
            is_main_contract: hit.entry.is_main_contract,
        })
        .collect()
}

pub fn format_min_price(value: f32) -> String {
    let text = format!("{value:.6}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

#[cfg(test)]
static TEST_LOCK: Mutex<()> = Mutex::new(());

#[cfg(test)]
pub fn test_guard() -> std::sync::MutexGuard<'static, ()> {
    TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

#[cfg(test)]
pub fn reset_for_tests() {
    let mut catalog = lock();
    catalog.loaded = false;
    catalog.source.clear();
    catalog.by_symbol.clear();
    catalog.by_name_id.clear();
    catalog.by_market.clear();
    catalog.shadowed.clear();
    catalog.wizard = None;
    crate::quote_board::invalidate_contract_cache();
}

#[cfg(test)]
pub fn insert_for_tests(record: CodeRecord) {
    let mut catalog = lock();
    catalog.loaded = true;
    catalog.source = "test".into();
    catalog.by_symbol.insert(record.symbol.clone(), record);
    rebuild_indexes(&mut catalog);
    catalog.wizard = None;
    crate::quote_board::invalidate_contract_cache();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn push_varint(buf: &mut Vec<u8>, mut value: u64) {
        loop {
            let mut byte = (value & 0x7f) as u8;
            value >>= 7;
            if value != 0 {
                byte |= 0x80;
            }
            buf.push(byte);
            if value == 0 {
                break;
            }
        }
    }

    fn push_key(buf: &mut Vec<u8>, field: u32, wire: u8) {
        push_varint(buf, u64::from((field << 3) | u32::from(wire)));
    }

    fn push_bytes(buf: &mut Vec<u8>, field: u32, bytes: &[u8]) {
        push_key(buf, field, 2);
        push_varint(buf, bytes.len() as u64);
        buf.extend_from_slice(bytes);
    }

    #[test]
    fn option_rule_reads_its_decimals() {
        assert_eq!(decode_opt_rule(&[0x08, 30, 0x40, 2]).unwrap().decimal, 2);
        assert_eq!(decode_opt_rule(&[0x08, 30]).unwrap().decimal, 0);
    }

    #[test]
    fn fixture_market_decodes_gbk_name_and_proto3_decimal_default() {
        let _guard = test_guard();
        let mut fut = Vec::new();
        push_key(&mut fut, 2, 5);
        fut.extend_from_slice(&1.0f32.to_le_bytes());
        push_bytes(&mut fut, 3, b"rb2701");
        let (cname, _, _) = GBK.encode("螺纹钢2701");
        push_bytes(&mut fut, 4, &cname);

        let mut contract = Vec::new();
        push_key(&mut contract, 2, 0);
        push_varint(&mut contract, 63575);
        push_bytes(&mut contract, 7, &fut);
        push_key(&mut contract, 9, 0);
        push_varint(&mut contract, 6885);

        let mut market = Vec::new();
        push_key(&mut market, 1, 0);
        push_varint(&mut market, 5);
        push_bytes(&mut market, 2, &contract);

        let records = decode_market_file(&market).unwrap();
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].symbol, "RB2701");
        assert_eq!(records[0].name, "螺纹钢2701");
        let (euro, _, _) = GBK.encode("欧元纽元");
        assert_eq!(decode_text(&euro), "欧元纽元");
        assert_eq!(records[0].decimal, 0);
        assert_eq!(records[0].market, "SHFE");
        assert_eq!(format_min_price(records[0].min_price.unwrap()), "1");
    }

    #[test]
    fn local_shfe_table_resolves_rb2701_when_present() {
        let _guard = test_guard();
        let path = PathBuf::from(crate::local_values::path_marketdata_codetable_5_dat());
        if !path.is_file() {
            return;
        }
        let records = decode_market_file(&std::fs::read(path).unwrap()).unwrap();
        let row = records
            .iter()
            .find(|record| record.symbol == "RB2701")
            .expect("rb2701");
        assert_eq!(row.name, "螺纹钢2701");
        assert_eq!(row.decimal, 0);
        assert_eq!(row.min_price, Some(1.0));
        let gold = records
            .iter()
            .find(|record| record.symbol == "AU2701")
            .expect("au2701");
        assert_eq!(gold.decimal, 2);
        assert_eq!(format_min_price(gold.min_price.unwrap()), "0.02");
        assert!(row.unit.is_some(), "RB2701 Unit should decode from pb_FutContract");
        assert_eq!(row.type_bytes.get(4), Some(&1), "RB2701 Type byte 4 marks the main month");
        assert_eq!(row.simple_name.as_deref(), Some("螺纹2701"));
    }

    #[test]
    fn local_quantfalcon_code_matches_original_main_board() {
        let _guard = test_guard();
        reset_for_tests();
        if load_catalog().unwrap_or(0) == 0 {
            return;
        }
        for (symbol, code) in [
            ("IF2703", 8603),
            ("IH2703", 8623),
            ("AU2702", 2285),
            ("ZC701", 2771),
            ("FG703", 8723),
            ("SF703", 8543),
            ("RB2701", 6881),
            ("RB2705", 6885),
        ] {
            let row = lookup(symbol).unwrap_or_else(|| panic!("{symbol}"));
            assert_eq!(row.code, Some(code), "{symbol} 合约代码");
        }
    }

    #[test]
    fn local_catalog_keeps_index_weighted_name() {
        let _guard = test_guard();
        reset_for_tests();
        let loaded = load_catalog().unwrap_or(0);
        if loaded == 0 {
            return;
        }
        let hits: Vec<_> = all_records()
            .into_iter()
            .filter(|record| record.name.starts_with("300股指"))
            .map(|record| format!("{}:{}", record.symbol, record.name))
            .collect();
        assert!(
            hits.iter().any(|row| row.contains("300股指加权")),
            "loaded {loaded}, hits {hits:?}"
        );
    }

    #[test]
    fn local_option_chain_decodes_cu_and_sse_pair() {
        let _guard = test_guard();
        let cu = PathBuf::from(crate::local_values::path_marketdata_codetable_26_dat());
        let sse = PathBuf::from(crate::local_values::path_marketdata_codetable_29_dat());
        if !cu.is_file() || !sse.is_file() {
            return;
        }
        let copper = decode_opt_chain(&std::fs::read(cu).unwrap()).unwrap();
        let call = copper
            .iter()
            .find(|row| row.name_id == Some(58464))
            .expect("cu call");
        assert_eq!(call.symbol, "CU2701C76000");
        assert_eq!(call.cp_flag, Some(0));
        assert_eq!(call.strike, Some(76000.0));
        assert_eq!(call.underlying_name_id, Some(37849));
        assert_eq!(call.last_trade_date, Some(20261225));
        let put = copper
            .iter()
            .find(|row| row.name_id == Some(58465))
            .expect("cu put");
        assert_eq!(put.symbol, "CU2701P76000");
        assert_eq!(put.cp_flag, Some(1));

        let sse_rows = decode_opt_chain(&std::fs::read(sse).unwrap()).unwrap();
        let sse_call = sse_rows
            .iter()
            .find(|row| row.code == Some(10013063))
            .expect("sse call");
        assert_eq!(sse_call.symbol, "10013063");
        assert_eq!(sse_call.cp_flag, Some(0));
        assert_eq!(sse_call.strike, Some(2.65));
        let sse_put = sse_rows
            .iter()
            .find(|row| row.code == Some(10013064))
            .expect("sse put");
        assert_eq!(sse_put.cp_flag, Some(1));
    }

    #[test]
    fn local_catalog_keeps_option_strike_and_side() {
        let _guard = test_guard();
        reset_for_tests();
        let loaded = load_catalog().unwrap_or(0);
        if loaded == 0 {
            return;
        }
        let rows: Vec<_> = all_records()
            .into_iter()
            .filter(|record| is_option_market(record.market_id))
            .collect();
        assert!(!rows.is_empty(), "option chain files should decode");
        assert!(
            rows.iter()
                .any(|row| row.strike.is_some() && row.cp_flag.is_some()),
            "decoded option rows should keep strike and CPFlag"
        );
        assert!(
            rows.iter()
                .any(|row| row.market_id == 45 && row.name.starts_with("上证50")),
            "CFFEX option names come from pb_OptionRule.tab1"
        );
        assert!(
            rows.iter().any(|row| row.symbol == "AU2702C1000" && row.name == "沪金au2702C1000"),
            "ranking names keep the original product prefix and contract code"
        );
        assert!(
            rows.iter().any(|row| row.name.starts_with("科创50ETF") && !row.name.contains("科创50ETF科创50ETF")),
            "STAR option names keep one product prefix"
        );
        assert!(
            !rows.iter().any(|row| row.name.contains("创业板ETF创业板ETF") || row.name.contains("科创50ETF易方达科创板")),
            "option names do not repeat the product prefix"
        );
    }
    #[test]
    fn wizard_search_matches_original_order_for_j_jt_rb_zx() {
        let _guard = test_guard();
        if load_catalog().unwrap_or(0) == 0 {
            return;
        }
        let rows = |q: &str, n: usize| -> Vec<String> {
            search_wizard(q, n)
                .into_iter()
                .map(|m| format!("{}|{}|{}", m.code, m.name, m.market))
                .collect()
        };
        let j = rows("j", 20);
        assert_eq!(j.len(), 20);
        assert_eq!(j[0], "J|雅各布工程|美国股票");
        assert_eq!(j[1], "j2701|焦炭2701|大连商品");
        assert_eq!(j[2], "j2702|焦炭2702|大连商品");
        assert_eq!(j[13], "JR701|粳稻2701|郑州商品");
        assert_eq!(j[18], "JR711|粳稻2711|郑州商品");
        assert!(rows("j", 80).iter().any(|row| row == "jm2701|焦煤2701|大连商品"));
        let cc = rows("cc", 20);
        assert_eq!(cc.len(), 20, "{cc:?}");
        assert_eq!(cc[0], "CC|The Chemours|美国股票");
        assert_eq!(cc[1], "CCB|Coastal Financial|美国股票");
        assert_eq!(cc[13], "CCU|智利CCU|美国股票");
        assert_eq!(cc[15], "CCZ|康卡斯特 2％ 20291115|美国股票");
        let all_cc = rows("cc", 200);
        let pos = |needle: &str| all_cc.iter().position(|row| row.starts_with(needle)).unwrap_or(usize::MAX);
        assert!(pos("CCN7|") < pos("CCBF7|"));
        assert!(pos("CCBF7|") < pos("CCQ|"), "{all_cc:?}");
        assert_eq!(rows("j2701", 3)[0], "j2701|焦炭2701|大连商品");
        let jt = rows("jt", 6);
        assert_eq!(jt[0], "JT|简普科技|美国股票");
        assert_eq!(jt[1], "JT|金田|美国股票");
        assert_eq!(jt[2], "JTJQ|焦炭加权|大连商品");
        assert_eq!(jt[3], "JTZL|焦炭主连|大连商品");
        assert_eq!(jt[0..3].len(), 3);
        assert!(jt.iter().any(|row| row == "JT2701|焦炭2701|大连商品"), "{jt:?}");
        let rb = rows("rb", 3);
        assert_eq!(rb[0], "RB|罗素2000每日缓冲ETF|美国股票");
        assert_eq!(rb[1], "rb2701|螺纹钢2701|上期所二");
        assert_eq!(rows("ag", 3)[1], "ag2701|沪银2701|上期所二");
        assert_eq!(rows("hy2701", 1)[0], "HY2701|沪银2701|上期所二");
        let zx = rows("zx", 10);
        assert_eq!(zx[0], "ZXDJQ|早籼稻加权|郑州商品");
        assert_eq!(zx[1], "ZXDZL|早籼稻主连|郑州商品");
        assert_eq!(zx[2], "ZXD2701|早籼稻2701|郑州商品");
        assert!(zx.contains(&"ENZXJ|二年债下季|中金所".to_owned()), "{zx:?}");
        assert!(zx.contains(&"SNZXJ|十年债下季|中金所".to_owned()), "{zx:?}");
        assert_eq!(zx.last().map(String::as_str), Some("SNZXJ|十年债下季|中金所"), "{zx:?}");
        assert!(rows("if2701", 2)[0].starts_with("IF2701|300股指2701|"));
        assert!(rows("pg", 4).iter().any(|row| row == "PG|苹果|美国股票"));
        let payh = rows("payh", 4);
        assert_eq!(payh[0], "PAYH|标普对冲结构化高收益|美国股票", "{payh:?}");
        assert_eq!(payh[1], "PAYH|平安银行|深证A股", "{payh:?}");
        assert_eq!(payh[2], "61442|Repay Holdings|美国股票", "{payh:?}");
        assert!(rows("qqzzxx", 1).is_empty());
        // Digits find stock codes.
        assert!(rows("000001", 5).iter().any(|row| row.contains("平安银行")), "{:?}", rows("000001", 5));
        assert!(rows("cclb", 5).is_empty());
    }

}




