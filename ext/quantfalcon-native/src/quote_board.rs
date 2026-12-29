// SPDX-License-Identifier: GPL-3.0-only
//! Quote-board catalogs shipped with the QuantFalcon install.
//!
//! `ClassPlate.ini` 的种类号与 `行业分类.json` 的 `TabClass`、`UnitInfo.json`
//! 的 `breed` 对齐。`CodeTable` 的 `ClassID` 不是这套品种号。

use crate::code_table::{self, CodeRecord};
use crate::local_catalog;
use encoding_rs::GBK;
use serde_json::Value;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plate {
    pub name: String,
    pub code: String,
    pub kind: u32,
    pub market_id: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IndustryTab {
    pub label: String,
    pub filter: u32,
    pub classes: Vec<(u32, u32)>,
    pub codes: Vec<(u32, u32)>,
    pub markets: Vec<u32>,
    pub market_id: Option<u32>,
    pub gen_market: Option<u32>,
    pub gen_variety: Option<u32>,
    pub unknown_filter: bool,
    /// `sys/Class` 分类号。股票、基金、债券和港股通书签用这个号取成分。
    pub item_class: Option<u32>,
    /// `TabFilter` 100：本地主力月，对应 Type 字节 4。
    pub main_only: bool,
    /// `TabMenu` 指向的其它书签页名。
    /// `TabMenu`: the pages the tab offers in a menu, by label and page file.
    pub menu_pages: Vec<(String, String)>,
    pub dpg: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PriceWarn {
    pub symbol: String,
    pub name: String,
    pub note: String,
}

struct Cache {
    plates: Option<Arc<Vec<Plate>>>,
    tabs: Option<Vec<IndustryTab>>,
    plate_by_symbol: HashMap<String, Option<Plate>>,
    industry_symbols: HashMap<String, Vec<String>>,
    main_symbols: Option<Vec<String>>,
    folder_symbols: HashMap<String, Vec<String>>,
    related: Option<Vec<(u32, u32, Vec<(u32, u32)>)>>,
    folders: Option<Vec<FolderBook>>,
    class_members: Option<HashMap<u32, Vec<(u32, u32)>>>,
    class_groups: Option<HashMap<u32, Vec<(u32, String)>>>,
    market_codes: HashMap<(u32, u32), String>,
    market_groups: Option<Arc<HashMap<u32, Vec<(String, Vec<u32>)>>>>,
    /// Main months, by symbol.
    main_months: Option<Arc<HashSet<String>>>,
    underlying_rank: Option<Vec<(String, u32)>>,
    /// The last code of the adjusted options of each ETF.
    adjusted_until: Option<HashMap<String, u32>>,
    market_records: HashMap<u32, Vec<CodeRecord>>,
}

static CACHE: LazyLock<Mutex<Cache>> = LazyLock::new(|| {
    Mutex::new(Cache {
        plates: None,
        tabs: None,
        plate_by_symbol: HashMap::new(),
        industry_symbols: HashMap::new(),
        main_symbols: None,
        folder_symbols: HashMap::new(),
        related: None,
        folders: None,
        class_members: None,
        class_groups: None,
        market_codes: HashMap::new(),
        market_groups: None,
        main_months: None,
        underlying_rank: None,
        adjusted_until: None,
        market_records: HashMap::new(),
    })
});

/// Drop contract-dependent caches after the CodeTable is reset or reloaded.
pub fn invalidate_contract_cache() {
    local_catalog::forget_series_trades();
    let mut cache = CACHE.lock().unwrap_or_else(|err| err.into_inner());
    cache.plate_by_symbol.clear();
    cache.industry_symbols.clear();
    cache.main_symbols = None;
    cache.main_months = None;
    cache.folder_symbols.clear();
    cache.market_codes.clear();
    cache.underlying_rank = None;
    cache.adjusted_until = None;
    cache.market_records.clear();
}

/// The month an option is listed under, such as `300ETF2701`. The contracts that a dividend adjusted keep
/// their name but have odd strikes; QuantFalcon lists them as a month of their own, `300ETF2701A`.
pub fn option_series(record: &CodeRecord) -> String {
    let Some(month) = record.simple_name.as_ref().filter(|_| record.strike.is_some()) else { return String::new() };
    if !matches!(record.market_id, 29 | 32) {
        return month.clone();
    }
    let known = CACHE.lock().unwrap_or_else(|err| err.into_inner()).adjusted_until.is_some();
    if !known {
        let mut until: HashMap<String, u32> = HashMap::new();
        for option in code_table::option_market_records() {
            let odd = option.strike.is_some_and(|strike| {
                let cents = f64::from(strike) * 100.0;
                (cents - cents.round()).abs() > 0.02
            });
            if !odd || !matches!(option.market_id, 29 | 32) {
                continue;
            }
            // Contracts listed after the dividend have higher codes and round strikes again.
            if let (Some(etf), Some(code)) = (option.underlying_symbol, option.code) {
                let last = until.entry(etf).or_insert(0);
                *last = (*last).max(code);
            }
        }
        CACHE.lock().unwrap_or_else(|err| err.into_inner()).adjusted_until = Some(until);
    }
    let cache = CACHE.lock().unwrap_or_else(|err| err.into_inner());
    let last = record.underlying_symbol.as_ref().and_then(|etf| cache.adjusted_until.as_ref()?.get(etf)).copied();
    if last.zip(record.code).is_some_and(|(last, code)| code <= last) { format!("{month}A") } else { month.clone() }
}

fn cached_market_records(markets: &[u32]) -> Vec<CodeRecord> {
    let mut out = Vec::new();
    for market in markets {
        let cached = {
            let cache = CACHE.lock().unwrap_or_else(|err| err.into_inner());
            cache.market_records.get(market).cloned()
        };
        if let Some(rows) = cached {
            out.extend(rows);
            continue;
        }
        let rows = code_table::records_in_markets(&[*market]);
        CACHE
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .market_records
            .insert(*market, rows.clone());
        out.extend(rows);
    }
    out
}

pub(crate) fn sys_dir() -> PathBuf {
    if let Ok(path) = std::env::var(crate::local_values::ENV_SYS_DIR) {
        return PathBuf::from(path);
    }
    PathBuf::from(crate::local_values::path_sys())
}

fn decode(bytes: &[u8]) -> String {
    if let Ok(text) = std::str::from_utf8(bytes) {
        if !text.contains('\u{FFFD}') {
            return text.to_owned();
        }
    }
    let (text, _, _) = GBK.decode(bytes);
    text.into_owned()
}

fn read_text(path: &Path) -> String {
    std::fs::read(path).map(|bytes| decode(&bytes)).unwrap_or_default()
}

fn strip_json_comments(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    let mut in_string = false;
    let mut escape = false;
    while let Some(ch) = chars.next() {
        if in_string {
            out.push(ch);
            if escape {
                escape = false;
            } else if ch == '\\' {
                escape = true;
            } else if ch == '"' {
                in_string = false;
            }
            continue;
        }
        if ch == '"' {
            in_string = true;
            out.push(ch);
            continue;
        }
        if ch == '/' && chars.peek() == Some(&'/') {
            chars.next();
            for next in chars.by_ref() {
                if next == '\n' {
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

fn parse_plates(text: &str) -> Vec<Plate> {
    let mut plates = Vec::new();
    let mut in_section = false;
    for raw in text.lines() {
        let line = raw.trim();
        if line.starts_with('[') {
            in_section = line == "[国内盘]" || line == "[境外盘]";
            continue;
        }
        if !in_section {
            continue;
        }
        let Some((_, rest)) = line.split_once('=') else {
            continue;
        };
        let body = rest.split(';').next().unwrap_or(rest).trim();
        let mut parts = body.split(',');
        let Some(label) = parts.next() else { continue };
        let Some(kind) = parts.next().and_then(|item| item.trim().parse::<u32>().ok()) else {
            continue;
        };
        let Some(market_id) = parts.next().and_then(|item| item.trim().parse::<u32>().ok()) else {
            continue;
        };
        let (name, code) = if let Some((name, code)) = label.split_once('(') {
            (
                name.trim().to_owned(),
                code.trim_end_matches(')').trim().to_owned(),
            )
        } else {
            (label.trim().to_owned(), String::new())
        };
        if name.is_empty() {
            continue;
        }
        plates.push(Plate {
            name,
            code,
            kind,
            market_id,
        });
    }
    plates
}

fn plates_locked(cache: &mut Cache) -> Arc<Vec<Plate>> {
    cache
        .plates
        .get_or_insert_with(|| Arc::new(parse_plates(&read_text(&sys_dir().join("ClassPlate.ini")))))
        .clone()
}

pub fn plates() -> Arc<Vec<Plate>> {
    plates_locked(&mut CACHE.lock().unwrap_or_else(|err| err.into_inner()))
}

fn ascii_prefix(symbol: &str) -> String {
    symbol
        .chars()
        .take_while(|ch| ch.is_ascii_alphabetic())
        .collect::<String>()
        .to_ascii_uppercase()
}

/// Product row for a futures record. Weighted and main-continuous rows match by Chinese name.
fn match_plate(record: &CodeRecord, plates: &[Plate]) -> Option<Plate> {
    let prefix = ascii_prefix(&record.symbol);
    if !prefix.is_empty() {
        let mut best: Option<Plate> = None;
        for plate in plates {
            if plate.market_id != record.market_id || plate.code.is_empty() {
                continue;
            }
            if prefix == plate.code.to_ascii_uppercase()
                && best
                    .as_ref()
                    .is_none_or(|current| plate.code.len() > current.code.len())
            {
                best = Some(plate.clone());
            }
        }
        if best.is_some() {
            return best;
        }
    }
    let mut best: Option<Plate> = None;
    for plate in plates {
        if plate.market_id != record.market_id {
            continue;
        }
        let short = plate
            .name
            .rsplit_once('_')
            .map(|(_, rest)| rest)
            .unwrap_or(plate.name.as_str());
        let hit = record.name.starts_with(&plate.name)
            || record.name.starts_with(short)
            || record
                .simple_name
                .as_deref()
                .is_some_and(|name| name.starts_with(short) || name.starts_with(&plate.name));
        if hit
            && best.as_ref().is_none_or(|current| {
                plate.name.len() > current.name.len() || short.len() > current.name.len()
            })
        {
            best = Some(plate.clone());
        }
    }
    best
}

pub fn plate_for(record: &CodeRecord) -> Option<Plate> {
    let mut cache = CACHE.lock().unwrap_or_else(|err| err.into_inner());
    if let Some(found) = cache.plate_by_symbol.get(&record.symbol) {
        return found.clone();
    }
    let plates = plates_locked(&mut cache);
    let matched = match_plate(record, &plates);
    cache
        .plate_by_symbol
        .insert(record.symbol.clone(), matched.clone());
    matched
}

pub fn plate_kind(record: &CodeRecord) -> Option<u32> {
    plate_for(record).map(|plate| plate.kind)
}

fn tab_filter(folder: &Value) -> (u32, bool, bool) {
    let raw = folder
        .get("Filter")
        .or_else(|| folder.get("TabFilter"))
        .and_then(Value::as_u64);
    match raw {
        None => (0x1f, false, false),
        // 书签文件把主力、加权、主连写成 TabFilter 100/200/300。
        Some(100) => (0x1f, false, true),
        Some(200) => (2, false, false),
        Some(300) => (8, false, false),
        Some(value) if value <= 0x1f => (value as u32, false, false),
        Some(_) => (0, true, false),
    }
}

fn tab_menu_pages(folder: &Value) -> Vec<(String, String)> {
    folder
        .get("TabMenu")
        .and_then(Value::as_array)
        .map(|rows| {
            rows.iter()
                .filter_map(|item| item.as_str())
                .filter_map(|text| text.trim().rsplit_once(' '))
                .map(|(name, code)| (name.trim().to_owned(), code.to_ascii_lowercase()))
                .collect()
        })
        .unwrap_or_default()
}

fn tab_dpg(folder: &Value) -> Option<String> {
    folder
        .get("TabDpg")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(ToOwned::to_owned)
}

fn tab_classes(folder: &Value) -> (Vec<(u32, u32)>, Vec<(u32, u32)>) {
    let mut classes = Vec::new();
    let mut codes = Vec::new();
    let Some(rows) = folder.get("TabClass").and_then(Value::as_array) else {
        return (classes, codes);
    };
    for row in rows {
        let Some(text) = row.as_str() else { continue };
        let nums: Vec<u32> = text
            .split(',')
            .filter_map(|item| item.trim().parse().ok())
            .collect();
        if nums.len() >= 4 {
            codes.push((nums[0], nums[1]));
            classes.push((nums[2], nums[3]));
        } else if nums.len() >= 2 {
            classes.push((nums[0], nums[1]));
        }
    }
    (classes, codes)
}

fn tab_markets(folder: &Value) -> Vec<u32> {
    folder
        .get("TabMarket")
        .and_then(Value::as_array)
        .map(|rows| {
            rows.iter()
                .filter_map(|item| item.as_u64().map(|value| value as u32))
                .collect()
        })
        .unwrap_or_default()
}

fn parse_tabs(text: &str) -> Vec<IndustryTab> {
    let Ok(value) = serde_json::from_str::<Value>(&strip_json_comments(text)) else {
        return Vec::new();
    };
    let Some(folders) = value
        .get("DATA")
        .and_then(|item| item.get("Folders"))
        .and_then(Value::as_array)
    else {
        return Vec::new();
    };
    let mut tabs = Vec::new();
    for folder in folders {
        let Some(label) = folder.get("TabName").and_then(Value::as_str) else {
            continue;
        };
        let (filter, unknown_filter, main_only) = tab_filter(folder);
        let (classes, codes) = tab_classes(folder);
        tabs.push(IndustryTab {
            label: label.to_owned(),
            filter,
            classes,
            codes,
            markets: tab_markets(folder),
            market_id: folder
                .get("MarketID")
                .and_then(Value::as_u64)
                .map(|item| item as u32),
            gen_market: folder
                .get("TabGenVarID")
                .and_then(|item| item.get("GenVarMID"))
                .and_then(Value::as_u64)
                .map(|item| item as u32),
            gen_variety: folder
                .get("TabGenVarID")
                .and_then(|item| item.get("GenVarVID"))
                .and_then(Value::as_u64)
                .map(|item| item as u32),
            unknown_filter,
            item_class: None,
            main_only,
            menu_pages: tab_menu_pages(folder),
            dpg: tab_dpg(folder),
        });
    }
    tabs
}

fn blank_tab(label: String, item_class: Option<u32>) -> IndustryTab {
    IndustryTab {
        label,
        filter: 0x1f,
        classes: Vec::new(),
        codes: Vec::new(),
        markets: Vec::new(),
        market_id: None,
        gen_market: None,
        gen_variety: None,
        unknown_filter: false,
        item_class,
        main_only: false,
        menu_pages: Vec::new(),
        dpg: None,
    }
}

fn class_dir() -> PathBuf {
    sys_dir().join("Class")
}

fn json_u32(value: Option<&Value>) -> Option<u32> {
    let value = value?;
    value
        .as_u64()
        .map(|item| item as u32)
        .or_else(|| value.as_str().and_then(|item| item.trim().parse().ok()))
}

fn load_class_index() -> (HashMap<u32, Vec<(u32, u32)>>, HashMap<u32, Vec<(u32, String)>>) {
    let mut members = HashMap::new();
    let mut groups = HashMap::new();
    let mut stack = vec![class_dir()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
                continue;
            }
            if path.file_name().and_then(|name| name.to_str()) == Some("ClassTab.json") {
                continue;
            }
            if path.extension().and_then(|ext| ext.to_str()) != Some("json") {
                continue;
            }
            let text = read_text(&path);
            let Ok(value) = serde_json::from_str::<Value>(&strip_json_comments(&text)) else {
                continue;
            };
            let Some(rows) = value.get("Subclass").and_then(Value::as_array) else {
                continue;
            };
            let mut group = Vec::new();
            for row in rows {
                let Some(id) = json_u32(row.get("id")) else {
                    continue;
                };
                let name = row
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_owned();
                let mut list = Vec::new();
                if let Some(items) = row.get("constituent").and_then(Value::as_array) {
                    for item in items {
                        let Some(text) = item.as_str() else { continue };
                        let mut parts = text.split(',');
                        let Some(market) = parts.next().and_then(|part| part.trim().parse().ok()) else {
                            continue;
                        };
                        let Some(code) = parts.next().and_then(|part| part.trim().parse().ok()) else {
                            continue;
                        };
                        list.push((market, code));
                    }
                }
                members.insert(id, list);
                group.push((id, name));
            }
            if let Some(sub_id) = json_u32(value.get("SubID")) {
                groups.insert(sub_id, group);
            }
        }
    }
    (members, groups)
}

fn class_index() -> (HashMap<u32, Vec<(u32, u32)>>, HashMap<u32, Vec<(u32, String)>>) {
    {
        let cache = CACHE.lock().unwrap_or_else(|err| err.into_inner());
        if let (Some(members), Some(groups)) = (&cache.class_members, &cache.class_groups) {
            return (members.clone(), groups.clone());
        }
    }
    let loaded = load_class_index();
    let mut cache = CACHE.lock().unwrap_or_else(|err| err.into_inner());
    cache.class_members = Some(loaded.0.clone());
    cache.class_groups = Some(loaded.1.clone());
    loaded
}

fn lookup_market_code(market: u32, code: u32) -> Option<CodeRecord> {
    {
        let cache = CACHE.lock().unwrap_or_else(|err| err.into_inner());
        if let Some(symbol) = cache.market_codes.get(&(market, code)) {
            return code_table::lookup(symbol);
        }
        // The map holds the whole catalog: what it lacks is not listed.
        if !cache.market_codes.is_empty() {
            return None;
        }
    }
    let _ = code_table::load_catalog();
    let mut map = HashMap::new();
    for record in code_table::all_records() {
        if let Some(item_code) = record.code {
            map.insert((record.market_id, item_code), record.symbol);
        }
    }
    let found = map
        .get(&(market, code))
        .and_then(|symbol| code_table::lookup(symbol));
    CACHE
        .lock()
        .unwrap_or_else(|err| err.into_inner())
        .market_codes = map;
    found
}

fn class_contracts(item_class: u32) -> Vec<CodeRecord> {
    if item_class == 0 {
        return Vec::new();
    }
    let (members, _) = class_index();
    let Some(rows) = members.get(&item_class) else {
        return Vec::new();
    };
    rows.iter()
        .filter_map(|(market, code)| lookup_market_code(*market, *code))
        .collect()
}

fn parse_folder_tabs(data: &Value) -> Vec<IndustryTab> {
    let Some(folders) = data.get("Folders").and_then(Value::as_array) else {
        return Vec::new();
    };
    let (_, groups) = class_index();
    let mut tabs = Vec::new();
    for folder in folders {
        if let Some(items) = folder.get("TabItemGroup").and_then(Value::as_array) {
            for item in items {
                let Some(label) = item.get("ItemName").and_then(Value::as_str) else {
                    continue;
                };
                tabs.push(blank_tab(
                    label.to_owned(),
                    json_u32(item.get("ItemClass")),
                ));
            }
            continue;
        }
        if let Some(item_class) = json_u32(folder.get("TabItemClass")) {
            if item_class != 0 {
                let label = folder
                    .get("TabName")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_owned();
                if !label.is_empty() {
                    tabs.push(blank_tab(label, Some(item_class)));
                }
                continue;
            }
        }
        let group_id = json_u32(folder.get("TabGroupClass"))
            .or_else(|| json_u32(folder.get("TabGroupClassEx")));
        if let Some(group_id) = group_id {
            if let Some(rows) = groups.get(&group_id) {
                for (id, name) in rows {
                    if !name.is_empty() {
                        tabs.push(blank_tab(name.clone(), Some(*id)));
                    }
                }
                continue;
            }
        }
        let wrapped = serde_json::json!({ "DATA": { "Folders": [folder] } }).to_string();
        tabs.extend(parse_tabs(&wrapped));
    }
    tabs
}

fn parse_stock_groups(data: &Value) -> Vec<(String, Vec<String>)> {
    let Some(folders) = data.get("Folders").and_then(Value::as_array) else {
        return Vec::new();
    };
    let (_, class_groups) = class_index();
    let mut groups = Vec::new();
    for folder in folders {
        let Some(label) = folder.get("TabName").and_then(Value::as_str) else {
            continue;
        };
        if label.is_empty() {
            continue;
        }
        let mut items = Vec::new();
        if let Some(rows) = folder.get("TabItemGroup").and_then(Value::as_array) {
            for item in rows {
                if let Some(name) = item.get("ItemName").and_then(Value::as_str) {
                    if json_u32(item.get("ItemClass")).unwrap_or(0) != 0 {
                        items.push(name.to_owned());
                    }
                }
            }
        } else if json_u32(folder.get("TabItemClass")).unwrap_or(0) == 0
            && folder.get("TabItemClass").is_none()
        {
            let group_id = json_u32(folder.get("TabGroupClass"))
                .or_else(|| json_u32(folder.get("TabGroupClassEx")));
            if let Some(group_id) = group_id {
                if let Some(rows) = class_groups.get(&group_id) {
                    for (_, name) in rows {
                        if !name.is_empty() {
                            items.push(name.clone());
                        }
                    }
                }
            }
        }
        groups.push((label.to_owned(), items));
    }
    groups
}

pub fn industry_tabs() -> Vec<IndustryTab> {
    let mut cache = CACHE.lock().unwrap_or_else(|err| err.into_inner());
    if cache.tabs.is_none() {
        let text = read_text(
            &sys_dir()
                .join("Folders")
                .join("Future")
                .join("行业分类.json"),
        );
        cache.tabs = Some(parse_tabs(&text));
    }
    cache.tabs.clone().unwrap_or_default()
}

fn is_option_row(record: &CodeRecord) -> bool {
    record.name.contains('购')
        || record.name.contains('沽')
        || record.name.contains("期权")
        || record.symbol.contains("-C-")
        || record.symbol.contains("-P-")
        || code_table::is_option_market(record.market_id)
}

fn record_plate_key(record: &CodeRecord) -> Option<(u32, u32)> {
    plate_for(record).map(|plate| (plate.market_id, plate.kind))
}

/// Product numbers by market and product name, from `MarketIndex.json`. `ClassPlate.ini` knows only some of the
/// products abroad, and their `ClassID` is the same for all of them.
fn varieties() -> Arc<HashMap<(u32, String), u32>> {
    static VARIETIES: LazyLock<Mutex<Option<Arc<HashMap<(u32, String), u32>>>>> = LazyLock::new(|| Mutex::new(None));
    let mut slot = VARIETIES.lock().unwrap_or_else(|err| err.into_inner());
    if let Some(found) = &*slot {
        return found.clone();
    }
    fn collect(value: &Value, out: &mut HashMap<(u32, String), u32>) {
        match value {
            Value::Array(items) => items.iter().for_each(|item| collect(item, out)),
            Value::Object(map) => {
                let id = map.get("ID").and_then(Value::as_str).and_then(|id| id.split_once(','));
                if let (Some(name), Some((market, kind))) = (map.get("VarietyName").and_then(Value::as_str), id) {
                    if let (Ok(market), Ok(kind)) = (market.trim().parse(), kind.trim().parse()) {
                        out.insert((market, name.to_owned()), kind);
                    }
                }
                map.values().for_each(|item| collect(item, out));
            }
            _ => {}
        }
    }
    let mut out = HashMap::new();
    let text = strip_json_comments(&read_text(&sys_dir().join("MarketIndex.json")));
    match serde_json::from_str::<Value>(&text) {
        Ok(value) => collect(&value, &mut out),
        Err(error) => crate::log::write(crate::log::Level::Warn, "quote_board", format!("MarketIndex.json: {error}")),
    }
    let out = Arc::new(out);
    *slot = Some(out.clone());
    out
}

/// 聚乙烯2702F, settled on the average price of its month.
fn is_average_month(name: &str) -> bool {
    name.strip_suffix('F').is_some_and(|name| name.ends_with(|ch: char| ch.is_ascii_digit()))
}

/// The product of a contract: by the name before its month or series, else by `ClassPlate.ini`.
fn product_key(record: &CodeRecord) -> Option<(u32, u32)> {
    let mut name = record.name.as_str();
    if is_average_month(name) {
        name = &name[..name.len() - 1];
    }
    for suffix in ["加权", "主连", "连续", "当月", "下月", "下季", "隔季"] {
        name = name.strip_suffix(suffix).unwrap_or(name);
    }
    let name = name.trim_end_matches(|ch: char| ch.is_ascii_digit());
    let varieties = varieties();
    // 小恒加权 belongs to 小恒指.
    [name.to_owned(), format!("{name}指")]
        .into_iter()
        .find_map(|name| varieties.get(&(record.market_id, name)).map(|kind| (record.market_id, *kind)))
        .or_else(|| record_plate_key(record))
}

/// 加权, 主连, 连续, then the months.
fn series_rank(record: &CodeRecord) -> u32 {
    match record.series_bit() {
        2 => 0,
        8 => 1,
        4 => 2,
        _ => 3,
    }
}

fn today_yyyymmdd() -> u32 {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |time| time.as_secs() as i64);
    crate::historical_data::format_beijing(now)[..10].replace('-', "").parse().unwrap_or(0)
}

/// The digits that end a contract's name: `2705`, or `12` abroad.
fn month_digits(name: &str) -> &str {
    let name = if is_average_month(name) { &name[..name.len() - 1] } else { name };
    &name[name.trim_end_matches(|ch: char| ch.is_ascii_digit()).len()..]
}

/// The month a contract ends in, as `YYYYMM`: from `2705`, else from its last trade day, else from the month
/// number that ends the name of a contract abroad, taken as the next such month.
fn end_month(record: &CodeRecord, today: u32) -> u32 {
    if let Some(rank) = ["当月", "下月", "下季", "隔季"].iter().position(|suffix| record.name.ends_with(suffix)) {
        return rank as u32;
    }
    let digits = month_digits(&record.name);
    let number = digits.parse::<u32>().unwrap_or(0);
    if digits.len() == 4 {
        return 200_000 + number;
    }
    if let Some(date) = local_catalog::market_last_trade_yyyymmdd(record.market_id, &record.symbol)
        .or_else(|| crate::expire::last_trade_yyyymmdd(record))
        .filter(|date| *date >= today)
    {
        return date / 100;
    }
    if (1..=12).contains(&number) {
        let (year, now) = (today / 10_000, today / 100 % 100);
        return (year + u32::from(number < now)) * 100 + number;
    }
    u32::MAX
}

fn listed_by_code(record: &CodeRecord, tab: &IndustryTab) -> bool {
    record.code.is_some_and(|code| tab.codes.contains(&(record.market_id, code)))
}

fn tab_lists(record: &CodeRecord, tab: &IndustryTab, today: u32) -> bool {
    if listed_by_code(record, tab) {
        return true;
    }
    // 上能INE's TAS market has no product list.
    if record.name.ends_with("TAS") {
        return record_matches_tab(record, tab, &[]);
    }
    let past = month_digits(&record.name).len() == 4 && end_month(record, today) < today / 100;
    !past && product_key(record).is_some_and(|key| tab.classes.contains(&key))
}

/// Order of the boards of 期货 and 外盘: the index of the group, then the products in the order of `classes`,
/// each with 加权, 主连 and the nearest month first, and the contracts on average prices last.
fn sort_products(records: &mut [CodeRecord], tab: &IndustryTab, classes: &[(u32, u32)]) {
    let today = today_yyyymmdd();
    let plates = plates();
    records.sort_by_cached_key(|record| {
        let key = product_key(record);
        let class = classes.iter().position(|class| key == Some(*class)).unwrap_or(usize::MAX);
        let plate = plates.iter().position(|plate| key == Some((plate.market_id, plate.kind))).unwrap_or(usize::MAX);
        (
            !listed_by_code(record, tab),
            class,
            plate,
            is_average_month(&record.name),
            series_rank(record),
            end_month(record, today),
            record.name.clone(),
        )
    });
}

/// Futures rows for one `行业分类.json` tab. `Filter` bits follow the folder comment.
pub fn industry_contracts(label: &str) -> Vec<CodeRecord> {
    let _ = code_table::load_catalog();
    {
        let cache = CACHE.lock().unwrap_or_else(|err| err.into_inner());
        if let Some(symbols) = cache.industry_symbols.get(label) {
            return symbols
                .iter()
                .filter_map(|symbol| code_table::lookup(symbol))
                .collect();
        }
    }
    let tabs = industry_tabs();
    let Some(tab) = tabs.iter().find(|tab| tab.label == label) else {
        return Vec::new();
    };
    let today = today_yyyymmdd();
    let mut markets: Vec<u32> = tab.classes.iter().map(|(market, _)| *market).collect();
    markets.extend(tab.codes.iter().map(|(market, _)| *market));
    let mut records: Vec<CodeRecord> = code_table::all_records()
        .into_iter()
        .filter(|record| markets.contains(&record.market_id))
        .filter(|record| !is_option_row(record) && !record.name.contains("VIX"))
        .filter(|record| tab_lists(record, tab, today))
        .filter(|record| listed_by_code(record, tab) || record.series_bit() & tab.filter != 0)
        .collect();
    sort_products(&mut records, tab, &tab.classes);
    let symbols: Vec<String> = records.iter().map(|record| record.symbol.clone()).collect();
    CACHE
        .lock()
        .unwrap_or_else(|err| err.into_inner())
        .industry_symbols
        .insert(label.to_owned(), symbols);
    records
}

/// Local main-month futures in the product order of the industry book.
pub fn main_futures(limit: usize) -> Vec<CodeRecord> {
    let _ = code_table::load_catalog();
    let cached = CACHE.lock().unwrap_or_else(|err| err.into_inner()).main_symbols.clone();
    let symbols = cached.unwrap_or_else(|| {
        let mut ranks = HashMap::new();
        for (rank, key) in industry_tabs().into_iter().flat_map(|tab| tab.classes).enumerate() {
            ranks.entry(key).or_insert(rank);
        }
        let mut markets: Vec<u32> = ranks.keys().map(|(market, _)| *market).collect();
        markets.sort_unstable();
        markets.dedup();
        let this_month = today_yyyymmdd() / 100;
        let mut records: Vec<(usize, CodeRecord)> = series_records(&markets, true, 1)
            .into_iter()
            .filter(|record| !is_average_month(&record.name) && end_month(record, 0) >= this_month)
            .filter_map(|record| Some((*ranks.get(&product_key(&record)?)?, record)))
            .collect();
        records.sort_by_key(|(rank, _)| *rank);
        records.dedup_by_key(|(rank, _)| *rank);
        let records = records.into_iter().map(|(_, record)| record);
        let symbols: Vec<_> = records.map(|record| record.symbol).collect();
        CACHE.lock().unwrap_or_else(|err| err.into_inner()).main_symbols = Some(symbols.clone());
        symbols
    });
    symbols
        .iter()
        .take(if limit == 0 { usize::MAX } else { limit })
        .filter_map(|symbol| code_table::lookup(symbol))
        .collect()
}

fn related_sections() -> Vec<(u32, u32, Vec<(u32, u32)>)> {
    {
        let cache = CACHE.lock().unwrap_or_else(|err| err.into_inner());
        if let Some(rows) = &cache.related {
            return rows.clone();
        }
    }
    let rows = parse_related_sections();
    CACHE.lock().unwrap_or_else(|err| err.into_inner()).related = Some(rows.clone());
    rows
}

fn parse_related_sections() -> Vec<(u32, u32, Vec<(u32, u32)>)> {
    let text = read_text(&sys_dir().join("Related.ini"));
    let mut sections = Vec::new();
    let mut market = None;
    let mut name_id = None;
    let mut items = Vec::new();
    let flush = |market: &mut Option<u32>, name_id: &mut Option<u32>, items: &mut Vec<(u32, u32)>, sections: &mut Vec<(u32, u32, Vec<(u32, u32)>)>| {
        if let (Some(market_id), Some(id)) = (*market, *name_id) {
            sections.push((market_id, id, items.clone()));
        }
        *market = None;
        *name_id = None;
        items.clear();
    };
    for raw in text.lines() {
        let line = raw.trim();
        if line.starts_with('[') {
            flush(&mut market, &mut name_id, &mut items, &mut sections);
            continue;
        }
        if let Some(value) = line.strip_prefix("marketid=") {
            market = value.trim().parse().ok();
        } else if let Some(value) = line.strip_prefix("nameid=") {
            name_id = value.trim().parse().ok();
        } else if let Some(value) = line.strip_prefix("item") {
            let Some((_, body)) = value.split_once('=') else {
                continue;
            };
            let body = body.split(';').next().unwrap_or(body).trim();
            let mut parts = body.split(',');
            let Some(item_market) = parts.next().and_then(|item| item.trim().parse().ok()) else {
                continue;
            };
            let Some(item_name) = parts.next().and_then(|item| item.trim().parse().ok()) else {
                continue;
            };
            items.push((item_market, item_name));
        }
    }
    flush(&mut market, &mut name_id, &mut items, &mut sections);
    sections
}

/// Current monthly contracts of the product of a weighted futures series.
pub fn weighted_members(index: &CodeRecord) -> Vec<CodeRecord> {
    let Some(product) = product_key(index) else { return Vec::new() };
    let today = today_yyyymmdd();
    code_table::records_in_markets(&[index.market_id])
        .into_iter()
        .filter(|record| {
            record.series_bit() == 1
                && !is_option_row(record)
                && record.strike.is_none()
                && !is_average_month(&record.name)
                && !record.name.ends_with("TAS")
                && end_month(record, today) >= today / 100
                && product_key(record) == Some(product)
        })
        .collect()
}

/// Related contracts listed for this market and NameID in `Related.ini`.
pub fn related_contracts(symbol: &str) -> Vec<CodeRecord> {
    let _ = code_table::load_catalog();
    let Some(record) = code_table::lookup(symbol).or_else(|| code_table::lookup_code(symbol)) else {
        return Vec::new();
    };
    let Some(name_id) = record.name_id else {
        return Vec::new();
    };
    let Some((_, _, items)) = related_sections()
        .into_iter()
        .find(|(market, id, _)| *market == record.market_id && *id == name_id)
    else {
        return Vec::new();
    };
    items
        .into_iter()
        .filter_map(|(market, id)| code_table::lookup_name_id(market, id))
        .collect()
}

/// Saved price warnings from `Warning.json`. They are listed only; live checks stay closed.
pub fn price_warnings() -> Vec<PriceWarn> {
    let _ = code_table::load_catalog();
    let text = read_text(&sys_dir().join("Warning.json"));
    let Ok(value) = serde_json::from_str::<Value>(&text) else {
        return Vec::new();
    };
    let Some(rows) = value.get("PriceWarn").and_then(Value::as_array) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for row in rows {
        let market = row.get("MarketID").and_then(Value::as_u64).unwrap_or(u64::MAX) as u32;
        let name_id = row.get("NameID").and_then(Value::as_u64).unwrap_or(u64::MAX) as u32;
        let record = code_table::lookup_name_id(market, name_id);
        let symbol = record
            .as_ref()
            .map(|item| item.symbol.clone())
            .unwrap_or_else(|| format!("{market},{name_id}"));
        let name = record
            .as_ref()
            .map(|item| item.name.clone())
            .or_else(|| {
                row.get("szContractName")
                    .and_then(Value::as_str)
                    .map(ToOwned::to_owned)
            })
            .unwrap_or_default();
        let mut parts = Vec::new();
        if row.get("bValue1Up").and_then(Value::as_u64) == Some(1) {
            if let Some(price) = row.get("fValue1Up").and_then(Value::as_f64) {
                parts.push(format!("上破 {price}"));
            }
        }
        if row.get("bValue1Down").and_then(Value::as_u64) == Some(1) {
            if let Some(price) = row.get("fValue1Down").and_then(Value::as_f64) {
                parts.push(format!("下破 {price}"));
            }
        }
        if row.get("bLine1Up").and_then(Value::as_u64) == Some(1) {
            parts.push("画线上破".into());
        }
        parts.push("行情未接入，预警不触发".into());
        out.push(PriceWarn {
            symbol,
            name,
            note: parts.join(" · "),
        });
    }
    out
}

pub fn quote_units(record: &CodeRecord) -> (String, String) {
    let Some((market, kind)) = product_key(record).or_else(|| named_breed(record)) else {
        return (String::new(), String::new());
    };
    local_catalog::unit_pair(market, kind).unwrap_or_default()
}

/// The product number `MarketEName.ini` gives a name in the comment of its `breed` line: 伦敦金 and the
/// other metals of market 28 are in no product table.
fn named_breed(record: &CodeRecord) -> Option<(u32, u32)> {
    if record.market_id != 28 {
        return None;
    }
    let text = read_text(&sys_dir().join("MarketEName.ini"));
    let section = format!("[Market{}]", record.market_id);
    text.lines()
        .map(str::trim)
        .skip_while(|line| *line != section)
        .skip(1)
        .take_while(|line| !line.starts_with('['))
        .find_map(|line| {
            let (body, name) = line.strip_prefix("breed")?.split_once('=')?.1.split_once(';')?;
            (name.trim() == record.name).then(|| body.split(',').next()?.trim().parse().ok()).flatten()
        })
        .map(|kind| (record.market_id, kind))
}

fn record_matches_tab(record: &CodeRecord, tab: &IndustryTab, siblings: &[String]) -> bool {
    if tab.unknown_filter {
        return false;
    }
    if record
        .code
        .is_some_and(|code| tab.codes.iter().any(|(market, item)| record.market_id == *market && code == *item))
    {
        return true;
    }
    if let Some(key) = record_plate_key(record) {
        if tab.classes.contains(&key) {
            return true;
        }
    }
    let plates = plates();
    let market_has_plate = |market: u32, kind: u32| {
        plates
            .iter()
            .any(|plate| plate.market_id == market && plate.kind == kind)
    };
    if tab.classes.iter().any(|(market, kind)| {
        record.market_id == *market
            && record.class_id == Some(*kind)
            && !market_has_plate(*market, *kind)
    }) {
        return true;
    }
    tab.classes.iter().any(|(market, kind)| {
        record.market_id == *market
            && (market_group_contains(*market, &tab.label, record)
                || plate_kind_hits(record, *kind, &plates)
                || label_hits(record, &tab.label, siblings))
    })
}

fn contains_token(record: &CodeRecord, token: &str) -> bool {
    if token.is_empty() {
        return false;
    }
    let upper = token.to_ascii_uppercase();
    record.name.contains(token)
        || record
            .simple_name
            .as_deref()
            .is_some_and(|name| name.contains(token))
        || record.symbol.to_ascii_uppercase().contains(&upper)
}

fn label_hits(record: &CodeRecord, label: &str, siblings: &[String]) -> bool {
    if !contains_token(record, label) {
        return false;
    }
    !siblings.iter().any(|other| {
        other.len() > label.len() && other.contains(label) && contains_token(record, other)
    })
}

fn plate_kind_hits(record: &CodeRecord, kind: u32, plates: &[Plate]) -> bool {
    plates.iter().any(|plate| {
        plate.kind == kind
            && plate.market_id == record.market_id
            && (contains_token(record, &plate.name)
                || (!plate.code.is_empty() && contains_token(record, &plate.code))
                || plate
                    .name
                    .rsplit_once('_')
                    .is_some_and(|(_, short)| contains_token(record, short)))
    })
}

fn market_groups() -> Arc<HashMap<u32, Vec<(String, Vec<u32>)>>> {
    {
        let cache = CACHE.lock().unwrap_or_else(|err| err.into_inner());
        if let Some(rows) = &cache.market_groups {
            return rows.clone();
        }
    }
    let mut groups = HashMap::new();
    let dir = sys_dir().join("MarketIni");
    if let Ok(entries) = std::fs::read_dir(&dir) {
        for entry in entries.filter_map(Result::ok) {
            let name = entry.file_name().to_string_lossy().into_owned();
            let Some(market) = name
                .strip_prefix("Market")
                .and_then(|rest| rest.strip_suffix(".ini"))
                .and_then(|id| id.parse::<u32>().ok())
            else {
                continue;
            };
            groups.insert(market, parse_market_groups(&read_text(&entry.path())));
        }
    }
    let groups = Arc::new(groups);
    CACHE.lock().unwrap_or_else(|err| err.into_inner()).market_groups = Some(groups.clone());
    groups
}

fn parse_market_groups(text: &str) -> Vec<(String, Vec<u32>)> {
    let mut groups = Vec::new();
    let mut current = String::new();
    let mut ids = Vec::new();
    let flush = |current: &mut String, ids: &mut Vec<u32>, groups: &mut Vec<(String, Vec<u32>)>| {
        if !current.is_empty() && !ids.is_empty() {
            ids.sort_unstable();
            ids.dedup();
            groups.push((current.clone(), ids.clone()));
        }
        current.clear();
        ids.clear();
    };
    for raw in text.lines() {
        let line = raw.trim();
        if let Some(comment) = line.strip_prefix(';') {
            let name = comment.trim().trim_end_matches('-').trim();
            if name.is_empty()
                || name.starts_with("以合约")
                || name.starts_with("ver")
                || name.contains("版本")
                || name.contains("起始时间")
                || name.contains("市场起始")
            {
                continue;
            }
            flush(&mut current, &mut ids, &mut groups);
            current = name.to_owned();
            continue;
        }
        let value = if let Some(rest) = line.strip_prefix("index") {
            rest.split_once('=').map(|(_, body)| body)
        } else if let Some(rest) = line.strip_prefix("NameID") {
            rest.split_once('=').map(|(_, body)| body)
        } else {
            None
        };
        let Some(body) = value else { continue };
        let Some(name_id) = body.split(',').next().and_then(|item| item.trim().parse().ok()) else {
            continue;
        };
        if current.is_empty() {
            continue;
        }
        ids.push(name_id);
    }
    flush(&mut current, &mut ids, &mut groups);
    groups
}

fn market_group_contains(market: u32, label: &str, record: &CodeRecord) -> bool {
    let Some(name_id) = record.name_id else {
        return false;
    };
    market_groups()
        .get(&market)
        .into_iter()
        .flatten()
        .any(|(name, ids)| (name == label || name.ends_with(label) || label.ends_with(name)) && ids.contains(&name_id))
}

fn folder_dir() -> PathBuf {
    sys_dir().join("Folders")
}

#[derive(Debug, Clone)]
struct FolderBook {
    category: String,
    page: String,
    title: String,
    /// The page file, such as `ice_us`; `TabMenu` names pages by it.
    code: String,
    option_markets: Vec<u32>,
    tabs: Vec<IndustryTab>,
    /// `IsHideTab`：伦敦金、全球股票指数这类页面不显示品种书签。
    hide_tabs: bool,
    /// 股票页的一级书签。合约仍按二级名称查找。
    groups: Vec<(String, Vec<String>)>,
}

fn lev2_files() -> Vec<(String, String)> {
    let text = read_text(&folder_dir().join("Lev2Folder.json"));
    let Ok(value) = serde_json::from_str::<Value>(&strip_json_comments(&text)) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut push = |category: &str, rows: Option<&Vec<Value>>| {
        let Some(rows) = rows else { return };
        for row in rows {
            let Some(path) = row.as_str() else { continue };
            out.push((category.to_owned(), path.replace('/', "\\")));
        }
    };
    push("期货", value.get("Folders").and_then(Value::as_array));
    push("股票", value.get(crate::local_values::VALUE_FOLDERS_MARKET).and_then(Value::as_array));
    out.push(("股票".into(), "Stock\\全球股票指数.json".into()));
    out
}

fn category_for_path(path: &str, fallback: &str) -> String {
    let lower = path.replace('/', "\\").to_ascii_lowercase();
    if lower.starts_with("option\\") {
        "期权".into()
    } else if lower.starts_with("futurewp\\") {
        "外盘".into()
    } else if lower.starts_with("银行otc\\") {
        "场外OTC".into()
    } else if lower.starts_with("stock\\") {
        "股票".into()
    } else if lower.starts_with("future\\") {
        "期货".into()
    } else {
        fallback.to_owned()
    }
}

fn parse_folder_book(category: &str, relative: &str) -> Option<FolderBook> {
    let text = read_text(&folder_dir().join(relative));
    if text.is_empty() {
        return None;
    }
    let value = serde_json::from_str::<Value>(&strip_json_comments(&text)).ok()?;
    let data = value.get("DATA")?;
    let page = if relative.replace('/', "\\").ends_with("收藏品种.json") {
        // 收藏品种.json 的 DimName 是未按 UTF-8 保存的 GBK，页面名以文件名为准。
        "收藏品种".to_owned()
    } else {
        data.get("DimName")
            .and_then(Value::as_str)
            .unwrap_or(relative)
            .to_owned()
    };
    let title = data
        .get("TitleName")
        .and_then(Value::as_str)
        .unwrap_or(page.as_str())
        .to_owned();
    let code = data
        .get("FoName")
        .and_then(Value::as_str)
        .and_then(|name| name.split('.').next())
        .unwrap_or("")
        .to_ascii_lowercase();
    let mut option_markets = Vec::new();
    if let Some(market) = data.get("MarketID").and_then(Value::as_u64) {
        option_markets.push(market as u32);
    }
    if let Some(rows) = data.get("MarketIDs").and_then(Value::as_array) {
        for row in rows {
            if let Some(market) = row.as_u64() {
                option_markets.push(market as u32);
            }
        }
    }
    let category = category_for_path(relative, category);
    let tabs = parse_folder_tabs(data);
    let groups = if category == "股票" {
        parse_stock_groups(data)
    } else {
        Vec::new()
    };
    let hide_tabs = data
        .get("IsHideTab")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    Some(FolderBook {
        category,
        page,
        title,
        code,
        option_markets,
        tabs,
        hide_tabs,
        groups,
    })
}

fn folder_books() -> Vec<FolderBook> {
    {
        let cache = CACHE.lock().unwrap_or_else(|err| err.into_inner());
        if let Some(rows) = &cache.folders {
            return rows.clone();
        }
    }
    let mut books = Vec::new();
    for (category, relative) in lev2_files() {
        // Lev2Folder 的 Folders 同时列出期货、外盘、期权和 OTC。
        let category = category_for_path(&relative, &category);
        if let Some(book) = parse_folder_book(&category, &relative) {
            books.push(book);
        }
    }
    if !books.iter().any(|book| book.page == "上海黄金交易所") {
        books.push(FolderBook {
            category: "场外OTC".into(),
            page: "上海黄金交易所".into(),
            title: "上海黄金交易所".into(),
            code: "sge".into(),
            option_markets: Vec::new(),
            tabs: vec![IndustryTab {
                dpg: Some("sge".into()),
                ..blank_tab("上海黄金交易所".into(), None)
            }],
            hide_tabs: true,
            groups: Vec::new(),
        });
    }
    CACHE.lock().unwrap_or_else(|err| err.into_inner()).folders = Some(books.clone());
    books
}

/// Bookmark row on the live QuantFalcon option board, in display order.
/// `收藏品种` is shown as `我的关注`. Foreign option books stay in the folder
/// files and are left off this row.
const OPTION_BOARD_PAGES: &[&str] = &[
    "我的关注",
    "上期所期权",
    "上期能源期权",
    "大商所期权",
    "郑商所期权",
    "广期所期权",
    "中金所期权",
    "上交所期权",
    "深交所期权",
    "期权主力合约",
    "平值期权",
    "期权条件筛选",
    "期权VIX指数",
    "标的排名",
];

fn option_folder_page(page: &str) -> &str {
    if page == "我的关注" {
        "收藏品种"
    } else {
        page
    }
}

fn folder_page_name(category: &str, page: &str) -> String {
    if category == "股票" {
        match page {
            "国内股票" => "沪深股市".into(),
            "香港股票" => "香港内资股".into(),
            other => other.to_owned(),
        }
    } else {
        page.to_owned()
    }
}

fn display_page_name(category: &str, page: &str) -> String {
    if category == "股票" {
        match page {
            "沪深股市" => "国内股票".into(),
            "香港内资股" => "香港股票".into(),
            other => other.to_owned(),
        }
    } else {
        page.to_owned()
    }
}

const FUTURES_BOARD_PAGES: &[&str] = &[
    "行业板块",
    "上期所",
    "上能INE",
    "大商所",
    "郑商所",
    "广期所",
    "中金所",
    "主力合约排名",
    "品种加权排名",
    "商品分类指数",
];

/// Bookmark row of the live QuantFalcon stock board.
const STOCK_BOARD_PAGES: &[&str] = &["全球股票指数", "国内股票", "香港股票", "美国股票"];

/// `商品分类指数` in the order of the live board, by 合约代码.
const COMMODITY_INDEX_CODES: &[u32] = &[
    7186, 7193, 7192, 7183, 7189, 7926, 7161, 7219, 7927, 7168, 7191, 7218, 7925, 7195, 7196, 7187, 7194, 7188,
    7929, 7930, 7165, 7166, 7217,
];

/// Pages built from the code table instead of a folder file. `None` for every other page.
fn computed_page(category: &str, page: &str) -> Option<Vec<CodeRecord>> {
    if let Some((_, file)) = LINKED_PAGES.iter().find(|(label, _)| category == "期货" && *label == page) {
        let _ = code_table::load_catalog();
        return Some(dpg_mixed_records(&format!("{file}.dpg"), &[0, 1]));
    }
    let abroad = match (category, page) {
        ("期货", "主力合约排名") => return Some(main_futures(0)),
        ("期货", "商品分类指数") => {
            return Some(COMMODITY_INDEX_CODES.iter().filter_map(|code| lookup_market_code(6, *code)).collect());
        }
        ("期货", "品种加权排名") => false,
        ("外盘", "外盘主力合约" | "外盘加权") => true,
        _ => return None,
    };
    let _ = code_table::load_catalog();
    let classes: Vec<(u32, u32)> = if abroad {
        folder_books()
            .into_iter()
            .filter(|book| book.category == "外盘" && book.page.contains("行业"))
            .flat_map(|book| book.tabs)
            .flat_map(|tab| tab.classes)
            .collect()
    } else {
        industry_tabs().into_iter().flat_map(|tab| tab.classes).collect()
    };
    let mut ranks = HashMap::new();
    for (rank, key) in classes.iter().enumerate() {
        ranks.entry(*key).or_insert(rank);
    }
    let rank = |record: &CodeRecord| if abroad { product_key(record) } else { record_plate_key(record) }.and_then(|key| ranks.get(&key).copied());
    let mut records: Vec<CodeRecord> = if page == "外盘主力合约" {
        let mut markets: Vec<u32> = classes.iter().map(|(market, _)| *market).collect();
        markets.sort_unstable();
        markets.dedup();
        series_records(&markets, true, 1)
    } else {
        code_table::all_records().into_iter().filter(|record| record.series_bit() == 2 && !is_option_row(record)).collect()
    };
    records.retain(|record| rank(record).is_some());
    records.sort_by_cached_key(|record| (rank(record), record.symbol.clone()));
    let mut products = HashSet::new();
    records.retain(|record| products.insert(rank(record)));
    Some(records)
}

/// Quote pages available for one side-tab category.
pub fn quote_pages(category: &str) -> Vec<String> {
    let fixed = match category {
        "期权" => OPTION_BOARD_PAGES,
        "首页" | "期货" => FUTURES_BOARD_PAGES,
        "股票" => STOCK_BOARD_PAGES,
        _ => &[],
    };
    if !fixed.is_empty() {
        return fixed.iter().map(|page| (*page).to_owned()).collect();
    }
    let wanted = match category {
        "首页" | "期货" => "期货",
        other => other,
    };
    let mut pages = Vec::new();
    for book in folder_books() {
        if book.category == wanted
            && !book.tabs.is_empty()
            && !pages.iter().any(|page| page == &book.page)
        {
            pages.push(display_page_name(&book.category, &book.page));
        }
    }
    if wanted == "外盘" {
        pages.extend(["外盘主力合约".to_owned(), "外盘加权".to_owned()]);
    }
    pages
}

/// Tabs on one quote page.
pub fn quote_tabs(category: &str, page: &str) -> Vec<String> {
    let wanted = match category {
        "首页" | "期货" => "期货",
        other => other,
    };
    let page = if wanted == "期权" {
        option_folder_page(page).to_owned()
    } else {
        folder_page_name(wanted, page)
    };
    folder_books()
        .into_iter()
        .find(|book| book.category == wanted && book.page == page)
        .map(|book| {
            if book.hide_tabs {
                Vec::new()
            } else if !book.groups.is_empty() {
                book.groups.into_iter().map(|(label, _)| label).collect()
            } else {
                book.tabs.into_iter().map(|tab| tab.label).collect()
            }
        })
        .unwrap_or_default()
}

/// Secondary stock bookmarks under one first-level tab. Empty when the page hides tabs
/// or the first-level tab lists contracts directly.
pub fn quote_tab_items(category: &str, page: &str, tab: &str) -> Vec<String> {
    let wanted = match category {
        "首页" | "期货" => "期货",
        other => other,
    };
    let page = folder_page_name(wanted, page);
    folder_books()
        .into_iter()
        .find(|book| book.category == wanted && book.page == page)
        .and_then(|book| {
            book.groups
                .into_iter()
                .find(|(label, _)| label == tab)
                .map(|(_, items)| items)
        })
        .unwrap_or_default()
}

#[derive(Clone)]
struct UnderlyingInfo {
    code: Option<u32>,
    product: Option<(u32, u32)>,
}

fn option_underlying(
    record: &CodeRecord,
    cache: &mut HashMap<String, Option<UnderlyingInfo>>,
) -> Option<UnderlyingInfo> {
    let found = if let Some(symbol) = record.underlying_symbol.as_deref() {
        cache
            .entry(symbol.to_owned())
            .or_insert_with(|| code_table::lookup(symbol).map(|row| underlying_info(&row)))
            .clone()
    } else {
        match (record.underlying_market, record.underlying_name_id) {
            (Some(market), Some(name_id)) => {
                let key = format!("{market}:{name_id}");
                cache
                    .entry(key)
                    .or_insert_with(|| {
                        code_table::lookup_name_id(market, name_id).map(|row| underlying_info(&row))
                    })
                    .clone()
            }
            _ => None,
        }
    };
    found
}

fn underlying_info(record: &CodeRecord) -> UnderlyingInfo {
    UnderlyingInfo {
        code: record.code,
        product: product_key(record),
    }
}

fn option_matches(
    record: &CodeRecord,
    book: &FolderBook,
    tab: &IndustryTab,
    underlyings: &mut HashMap<String, Option<UnderlyingInfo>>,
) -> bool {
    if !code_table::is_option_market(record.market_id) {
        return false;
    }
    if !book.option_markets.is_empty() && !book.option_markets.contains(&record.market_id) {
        return false;
    }
    let (Some(gen_market), Some(gen_variety)) = (tab.gen_market, tab.gen_variety) else {
        return false;
    };
    let Some(underlying) = option_underlying(record, underlyings) else {
        return false;
    };
    // 上证 and 深证 list the code of the ETF or index.
    if gen_market <= 1 {
        return underlying.code == Some(gen_variety)
            || underlying
                .code
                .is_some_and(|code| code == gen_variety % 1000 || code + 999000 == gen_variety);
    }
    underlying.product == Some((gen_market, gen_variety))
}

fn book_scope_markets(book: &FolderBook) -> Vec<u32> {
    let mut markets = book.option_markets.clone();
    for tab in &book.tabs {
        markets.extend(tab.classes.iter().map(|(market, _)| *market));
        markets.extend(tab.codes.iter().map(|(market, _)| *market));
        markets.extend(tab.markets.iter().copied());
        if let Some(market) = tab.market_id {
            markets.push(market);
        }
    }
    markets.sort_unstable();
    markets.dedup();
    markets
}

fn series_tab_records(book: &FolderBook, tab: &IndustryTab) -> Vec<CodeRecord> {
    // An index listed by its code is of 上证 or 深证: those markets are not the exchange's own.
    let mut markets: Vec<u32> = book.tabs.iter().flat_map(|tab| tab.classes.iter().map(|(market, _)| *market)).collect();
    markets.sort_unstable();
    markets.dedup();
    if markets.is_empty() {
        markets = book_scope_markets(book);
    }
    series_records(&markets, tab.main_only, tab.filter)
}

/// The main contracts of these markets, or their contracts of one series.
fn series_records(markets: &[u32], main_only: bool, filter: u32) -> Vec<CodeRecord> {
    if markets.is_empty() {
        return Vec::new();
    }
    let rows = code_table::records_in_markets(markets);
    if !main_only {
        return rows.into_iter().filter(|record| !is_option_row(record) && record.series_bit() == filter).collect();
    }
    let months = main_months();
    rows.into_iter().filter(|record| months.contains(&record.symbol)).collect()
}

/// The symbols marked `M`. The 主连 row of a product names its main month; `Type` marks the others, and the
/// contracts on average prices, which have no 主连 row. For a product with a 主连 row `Type` may be out of date.
fn main_months() -> Arc<HashSet<String>> {
    if let Some(months) = CACHE.lock().unwrap_or_else(|err| err.into_inner()).main_months.clone() {
        return months;
    }
    let mut months = HashSet::new();
    let mut products = HashSet::new();
    let mut rest = Vec::new();
    let mut flagged_markets = HashSet::new();
    for record in code_table::all_records() {
        if is_option_row(&record) || record.strike.is_some() {
            continue;
        }
        match record.series_bit() {
            8 => {
                let trade = record.name_id.and_then(|id| local_catalog::series_trade_contract(record.market_id, id));
                if let Some(trade) = trade.and_then(|symbol| code_table::lookup(&symbol)).filter(|trade| trade.series_bit() == 1) {
                    products.extend(product_key(&trade));
                    months.insert(trade.symbol);
                }
            }
            1 => {
                if record.is_main_contract() {
                    flagged_markets.insert(record.market_id);
                }
                rest.push(record);
            }
            _ => {}
        }
    }
    for record in rest {
        let flagged = if flagged_markets.contains(&record.market_id) {
            record.is_main_contract()
        } else {
            record.type_bytes.get(2) == Some(&1)
        };
        if flagged && (is_average_month(&record.name) || product_key(&record).is_some_and(|key| !products.contains(&key))) {
            months.insert(record.symbol);
        }
    }
    let months = Arc::new(months);
    CACHE.lock().unwrap_or_else(|err| err.into_inner()).main_months = Some(months.clone());
    months
}

fn market_records(market: u32) -> Vec<CodeRecord> {
    code_table::records_in_markets(&[market])
}

fn lme_token(label: &str) -> Option<String> {
    if label.contains("主要") {
        return None;
    }
    let raw = label
        .strip_prefix("Lme")
        .or_else(|| label.strip_prefix("LME"))
        .unwrap_or(label)
        .trim();
    let token = if raw.contains("Fastmarkets") {
        "钴"
    } else if raw.contains("Platts") {
        "钼"
    } else if raw.contains("热卷") {
        "热卷"
    } else {
        raw
    };
    if token.is_empty() {
        None
    } else {
        Some(token.to_owned())
    }
}

/// Rows of a quote page that mixes markets, in file order and each once.
fn dpg_mixed_records(file: &str, markets: &[u8]) -> Vec<CodeRecord> {
    let Ok(bytes) = std::fs::read(page_dir().join(file)) else {
        return Vec::new();
    };
    let mut best: Vec<(u32, u32)> = Vec::new();
    // Every offset is tried: a run that starts one byte early would swallow the first contracts.
    for index in 0..bytes.len() {
        let mut rows = Vec::new();
        let mut cursor = index;
        while cursor + 3 <= bytes.len() && markets.contains(&bytes[cursor]) && bytes[cursor + 1..cursor + 3] != [0, 0] {
            rows.push((u32::from(bytes[cursor]), u32::from(u16::from_le_bytes([bytes[cursor + 1], bytes[cursor + 2]]))));
            cursor += 3;
        }
        if rows.len() > best.len() {
            best = rows;
        }
    }
    let mut seen = HashSet::new();
    best.into_iter()
        .filter(|key| seen.insert(*key))
        .filter_map(|(market, name_id)| code_table::lookup_name_id(market, name_id))
        .collect()
}

fn lme_records(tab: &IndustryTab) -> Vec<CodeRecord> {
    if let Some(file) = tab.dpg.as_deref() {
        let rows = dpg_mixed_records(&format!("{file}.dpg"), &[11, 52]);
        if !rows.is_empty() {
            return rows;
        }
    }
    let token = lme_token(&tab.label);
    let mut records: Vec<CodeRecord> = code_table::all_records()
        .into_iter()
        .filter(|record| record.market_id == 11 || record.market_id == 52)
        .filter(|record| match token.as_deref() {
            None => true,
            Some("铝") => record.name.contains("铝") && !record.name.contains("铝合金"),
            Some(metal) => record.name.contains(metal),
        })
        .collect();
    records.sort_by(|a, b| a.market_id.cmp(&b.market_id).then(a.name.cmp(&b.name)));
    records
}

fn page_dir() -> PathBuf {
    sys_dir()
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from(crate::local_values::path()))
        .join("page")
}

/// QuantFalcon `.dpg` quote pages store each contract as market byte plus little-endian NameID.
fn dpg_name_ids(file: &str, market: u8) -> Vec<u32> {
    let Ok(bytes) = std::fs::read(page_dir().join(file)) else {
        return Vec::new();
    };
    let mut best = Vec::new();
    let mut index = 0usize;
    while index + 3 <= bytes.len() {
        if bytes[index] != market {
            index += 1;
            continue;
        }
        let mut rows = Vec::new();
        let mut cursor = index;
        while cursor + 3 <= bytes.len() && bytes[cursor] == market {
            rows.push(u16::from_le_bytes([bytes[cursor + 1], bytes[cursor + 2]]) as u32);
            cursor += 3;
        }
        if rows.len() > best.len() {
            best = rows;
        }
        index = cursor.max(index + 1);
    }
    best
}

fn records_for_name_ids(market: u32, ids: &[u32]) -> Vec<CodeRecord> {
    ids.iter()
        .filter_map(|name_id| code_table::lookup_name_id(market, *name_id))
        .collect()
}

fn dpg_records(book: &FolderBook, tab: &IndustryTab) -> Vec<CodeRecord> {
    if book.page.contains("LME") || tab.label.starts_with("Lme") || tab.label.starts_with("LME") {
        return lme_records(tab);
    }
    if book.page.contains("全球") || tab.dpg.as_deref() == Some("index") {
        // The Chinese indexes come first: 上证 0, 深证 1 and 北证 24.
        let rows = dpg_mixed_records("index.dpg", &[0, 1, 24, 15]);
        return if rows.is_empty() { market_records(15) } else { rows };
    }
    if book.page.contains("伦敦金") || tab.dpg.as_deref().is_some_and(|name| name.eq_ignore_ascii_case("Ldj")) {
        let ids = dpg_name_ids("ldj.dpg", 28);
        let rows = records_for_name_ids(28, &ids);
        if !rows.is_empty() {
            return rows;
        }
        let mut rows = market_records(28);
        rows.extend(market_records(27).into_iter().filter(|record| {
            record.name.contains("伦敦") || record.name.to_ascii_uppercase().contains("LONDON")
        }));
        return rows;
    }
    if book.page.contains("上海黄金") {
        let mut rows = market_records(27);
        rows.sort_by_cached_key(|record| GBK.encode(&record.name).0.into_owned());
        return rows;
    }
    Vec::new()
}

fn market55_groups() -> HashMap<String, Vec<u32>> {
    let text = read_text(&sys_dir().join("MarketIni").join("Market55.ini"));
    let mut groups: HashMap<String, Vec<u32>> = HashMap::new();
    let mut current = String::new();
    for raw in text.lines() {
        let line = raw.trim();
        if let Some(comment) = line.strip_prefix(';') {
            let name = comment.trim().trim_end_matches('-').trim();
            if matches!(
                name,
                "美元" | "欧元" | "英镑" | "澳元" | "加元" | "瑞郎" | "日元" | "港币" | "纽元" | "人民币" | "星元" | "其他"
            ) {
                current = name.to_owned();
            }
            continue;
        }
        let Some(body) = line.strip_prefix("NameID").and_then(|rest| rest.split_once('=').map(|(_, body)| body)) else {
            continue;
        };
        let Some(name_id) = body.split(',').next().and_then(|item| item.trim().parse().ok()) else {
            continue;
        };
        if current.is_empty() {
            groups.entry("其他".into()).or_default().push(name_id);
        } else {
            groups.entry(current.clone()).or_default().push(name_id);
        }
    }
    groups
}

fn fx_name_group(record: &CodeRecord) -> &'static str {
    let name = format!("{} {}", record.name, record.symbol).to_ascii_uppercase();
    if name.contains("CNY") || record.name.contains("人民币") {
        "人民币"
    } else if name.contains("SGD") || record.name.contains("星元") || record.name.contains("新加坡") {
        "星元"
    } else if name.contains("USD") {
        "美元"
    } else if name.contains("EUR") {
        "欧元"
    } else if name.contains("GBP") {
        "英镑"
    } else if name.contains("AUD") {
        "澳元"
    } else if name.contains("CAD") {
        "加元"
    } else if name.contains("CHF") {
        "瑞郎"
    } else if name.contains("JPY") {
        "日元"
    } else if name.contains("HKD") {
        "港币"
    } else if name.contains("NZD") {
        "纽元"
    } else {
        "其他"
    }
}

fn fx_dpg_file(tab: &str) -> Option<&'static str> {
    Some(match tab {
        "人民币" => "fx-rmb.dpg",
        "美元" => "fx-my.dpg",
        "欧元" => "fx-oy.dpg",
        "英镑" => "fx-yb.dpg",
        "澳元" => "fx-ay.dpg",
        "加元" => "fx-jy.dpg",
        "瑞郎" => "fx-rl.dpg",
        "日元" => "fx-ry.dpg",
        "港币" => "fx-gb.dpg",
        "纽元" => "fx-ny.dpg",
        "其他" => "fx-qt.dpg",
        "星元" => "fx.dpg",
        _ => return None,
    })
}

const FX_RMB_CODES: &[u32] = &[
    8188, 8189, 8190, 8191, 8199, 1116, 8299, 1114, 1117, 8151, 8142, 8143, 8144, 8159, 8154, 8152,
    8153, 8155, 8156, 8157, 8194, 8193, 8297, 9029, 8160, 8165, 8168, 8167, 8166, 8282, 8164, 8175,
    9043, 9059, 9063, 8161, 8170, 8173, 8172, 8171, 8169, 8223, 8174, 9044, 9060, 9064,
];

fn fx_records(tab: &str) -> Vec<CodeRecord> {
    if tab == "人民币" {
        let rows: Vec<CodeRecord> = FX_RMB_CODES
            .iter()
            .filter_map(|code| code_table::lookup_market_code(55, *code))
            .collect();
        if !rows.is_empty() {
            return rows;
        }
    }
    if let Some(file) = fx_dpg_file(tab) {
        let mut ids = dpg_name_ids(file, 55);
        if tab == "星元" {
            ids.retain(|name_id| {
                code_table::lookup_name_id(55, *name_id)
                    .is_some_and(|record| record.name.starts_with("星元"))
            });
        }
        let rows = records_for_name_ids(55, &ids);
        if !rows.is_empty() {
            return rows;
        }
    }
    let groups = market55_groups();
    let mut ids = groups.get(tab).cloned().unwrap_or_default();
    if tab == "人民币" || tab == "星元" || tab == "其他" {
        for record in market_records(55) {
            if fx_name_group(&record) == tab {
                if let Some(name_id) = record.name_id {
                    ids.push(name_id);
                }
            }
        }
    }
    ids.dedup();
    ids.into_iter()
        .filter_map(|name_id| code_table::lookup_name_id(55, name_id))
        .collect()
}

/// Pages of `TabMenu` that no folder file describes: `page/<file>.dpg` lists their contracts of 上证 and 深证.
const LINKED_PAGES: [(&str, &str); 3] = [("股票指数", "gpzs"), ("股指ETF", "ifetf"), ("国债ETF", "tfetf")];

/// The menu of a tab such as 外盘关联: label, category and page of each entry. Empty for a tab that shows a list.
pub fn quote_tab_menu(category: &str, page: &str, tab: &str) -> Vec<(String, String, String)> {
    let wanted = if category == "首页" { "期货" } else { category };
    let page = folder_page_name(wanted, page);
    let books = folder_books();
    let Some(tab) = books
        .iter()
        .find(|book| book.category == wanted && book.page == page)
        .and_then(|book| book.tabs.iter().find(|item| item.label == tab))
    else {
        return Vec::new();
    };
    tab.menu_pages
        .iter()
        .filter_map(|(label, code)| {
            if let Some((page, _)) = LINKED_PAGES.iter().find(|(_, file)| file == code) {
                return Some((label.clone(), "期货".to_owned(), (*page).to_owned()));
            }
            let book = books.iter().find(|book| book.category == "外盘" && book.code == *code)?;
            Some((label.clone(), book.category.clone(), display_page_name(&book.category, &book.page)))
        })
        .collect()
}

fn collect_folder_records(book: &FolderBook, tab: &IndustryTab) -> Vec<CodeRecord> {
    let _ = code_table::load_catalog();
    if tab.unknown_filter {
        return Vec::new();
    }
    let futures = book.category == "期货" || book.category == "外盘";
    let today = today_yyyymmdd();
    let mut records: Vec<CodeRecord> = if !tab.menu_pages.is_empty() {
        return Vec::new();
    } else if tab.dpg.is_some() || book.page.contains("上海黄金") || book.page.contains("伦敦金") {
        dpg_records(book, tab)
    } else if book.page == "外汇" {
        fx_records(&tab.label)
    } else if let Some(item_class) = tab.item_class {
        class_contracts(item_class)
    } else if book.category == "期权" {
        let markets = if book.option_markets.is_empty() {
            code_table::option_market_ids()
        } else {
            book.option_markets.clone()
        };
        let mut underlyings = HashMap::new();
        cached_market_records(&markets)
            .into_iter()
            .filter(|record| option_matches(record, book, tab, &mut underlyings))
            .collect()
    } else if tab.main_only || ((tab.filter == 2 || tab.filter == 8) && tab.classes.is_empty() && tab.codes.is_empty()) {
        series_tab_records(book, tab)
    } else if !tab.markets.is_empty() {
        code_table::records_in_markets(&tab.markets)
            .into_iter()
            .filter(|record| !is_option_row(record))
            .collect()
    } else if let Some(market) = tab.market_id {
        if book.page == "香港内资股" && market == 23 {
            let ids = dpg_name_ids("gg.dpg", 23);
            let rows = records_for_name_ids(23, &ids);
            if rows.is_empty() {
                code_table::records_in_markets(&[market])
            } else {
                rows
            }
        } else {
            let mut rows = code_table::records_in_markets(&[market]);
            rows.sort_by(|a, b| a.code.cmp(&b.code).then(a.symbol.cmp(&b.symbol)));
            rows
        }
    } else if !tab.classes.is_empty() || !tab.codes.is_empty() {
        let mut markets: Vec<u32> = tab.classes.iter().map(|(market, _)| *market).collect();
        markets.extend(tab.codes.iter().map(|(market, _)| *market));
        markets.sort_unstable();
        markets.dedup();
        code_table::records_in_markets(&markets)
            .into_iter()
            .filter(|record| book.category == "期权" || !is_option_row(record))
            .filter(|record| !record.name.contains("VIX") || tab.classes.iter().any(|(market, _)| *market == record.market_id))
            .filter(|record| {
                if futures {
                    tab_lists(record, tab, today)
                } else {
                    record_matches_tab(record, tab, &[])
                }
            })
            .filter(|record| (futures && listed_by_code(record, tab)) || record.series_bit() & tab.filter != 0)
            .collect()
    } else {
        Vec::new()
    };
    if book.category == "期权" {
        records.sort_by(|a, b| {
            a.underlying_symbol
                .cmp(&b.underlying_symbol)
                .then(a.strike.partial_cmp(&b.strike).unwrap_or(std::cmp::Ordering::Equal))
                .then(a.cp_flag.cmp(&b.cp_flag))
                .then(a.symbol.cmp(&b.symbol))
        });
    } else if book.category == "股票" || book.category == "场外OTC" {
        // Stock class files and QuantFalcon quote pages already carry the display order.
    } else {
        // 主力, 加权 and 主连 name no products: theirs is the order of the product tabs beside them.
        let classes: Vec<(u32, u32)> =
            if tab.classes.is_empty() { book.tabs.iter().flat_map(|tab| tab.classes.iter().copied()).collect() } else { tab.classes.clone() };
        sort_products(&mut records, tab, &classes);
    }
    records
}

/// The main month of its product. Contracts abroad carry no flag of their own: their 主连 row names the month.
pub fn is_main_month(record: &CodeRecord) -> bool {
    record.series_bit() == 1 && !is_option_row(record) && main_months().contains(&record.symbol)
}

/// Fills the caches of the first list of every page, so that its first press shows the list at once.
/// Returns one contract of every market on these pages.
pub fn warm_boards() -> Vec<CodeRecord> {
    let mut markets = HashSet::new();
    let mut samples = Vec::new();
    for category in ["期货", "外盘", "场外OTC", "股票", "期权"] {
        let pages = if category == "期权" { vec!["上期所期权".to_owned()] } else { quote_pages(category) };
        for page in &pages {
            let tab = quote_tabs(category, page).into_iter().next().unwrap_or_default();
            let item = quote_tab_items(category, page, &tab).into_iter().next();
            for record in quote_contracts(category, page, item.as_deref().unwrap_or(&tab)) {
                if markets.insert(record.market_id) {
                    samples.push(record);
                }
            }
        }
    }
    for page in ["外盘主力合约", "外盘加权"] {
        quote_contracts("外盘", page, "");
    }
    for page in ["主力合约排名", "品种加权排名"] {
        quote_contracts("期货", page, "");
    }
    samples
}

/// The product tabs of an exchange page of 期货 or 外盘. Their contracts form one list, and a tab leads to its place in it.
/// 行业分类 and the tabs 主力, 加权, 主连 are lists of their own.
fn joined_tabs(category: &str, page: &str) -> Vec<String> {
    let wanted = if category == "首页" { "期货" } else { category };
    if (wanted != "期货" && wanted != "外盘") || page.contains("行业") {
        return Vec::new();
    }
    let page = folder_page_name(wanted, page);
    folder_books()
        .into_iter()
        .find(|book| book.category == wanted && book.page == page)
        .map(|book| book.tabs.into_iter().filter(|tab| !tab.classes.is_empty() && !tab.main_only).map(|tab| tab.label).collect())
        .unwrap_or_default()
}

/// The contracts of the list a tab shows or leads into.
pub fn quote_list(category: &str, page: &str, tab: &str) -> Vec<CodeRecord> {
    let tabs = joined_tabs(category, page);
    if !tabs.iter().any(|label| label == tab) {
        return quote_contracts(category, page, tab);
    }
    tabs.iter().flat_map(|tab| quote_contracts(category, page, tab)).collect()
}

/// The row of its list a tab leads to.
pub fn quote_tab_start(category: &str, page: &str, tab: &str) -> usize {
    let tabs = joined_tabs(category, page);
    let Some(index) = tabs.iter().position(|label| label == tab) else {
        return 0;
    };
    tabs[..index].iter().map(|tab| quote_contracts(category, page, tab).len()).sum()
}

/// Contracts for one local folder page and tab. Prices stay blank until a local frame exists.
pub fn quote_contracts(category: &str, page: &str, tab: &str) -> Vec<CodeRecord> {
    let wanted = match category {
        "首页" | "期货" => "期货",
        other => other,
    };
    let page = if wanted == "期权" {
        option_folder_page(page).to_owned()
    } else {
        folder_page_name(wanted, page)
    };
    let key = format!("{wanted}|{page}|{tab}");
    {
        let cache = CACHE.lock().unwrap_or_else(|err| err.into_inner());
        if let Some(symbols) = cache.folder_symbols.get(&key) {
            return symbols
                .iter()
                .filter_map(|symbol| code_table::lookup(symbol))
                .collect();
        }
    }
    if let Some(records) = computed_page(wanted, &page) {
        let symbols = records.iter().map(|record| record.symbol.clone()).collect();
        CACHE.lock().unwrap_or_else(|err| err.into_inner()).folder_symbols.insert(key, symbols);
        return records;
    }
    let Some(book) = folder_books()
        .into_iter()
        .find(|book| book.category == wanted && book.page == page)
    else {
        return Vec::new();
    };
    let folder_tab = book
        .tabs
        .iter()
        .find(|item| item.label == tab)
        .or_else(|| {
            book.groups
                .iter()
                .find(|(label, _)| label == tab)
                .and_then(|(_, items)| items.first())
                .and_then(|item| book.tabs.iter().find(|row| row.label == *item))
        })
        .or_else(|| if tab.is_empty() { book.tabs.first() } else { None });
    let Some(folder_tab) = folder_tab else {
        return Vec::new();
    };
    let records = collect_folder_records(&book, folder_tab);
    let symbols: Vec<String> = records.iter().map(|record| record.symbol.clone()).collect();
    CACHE
        .lock()
        .unwrap_or_else(|err| err.into_inner())
        .folder_symbols
        .insert(key, symbols);
    records
}

/// Option VIX rows from `optionMarket.ini` `[OptionClass_VIX]`, in file order.
pub fn option_vix_contracts(limit: usize) -> Vec<CodeRecord> {
    let _ = code_table::load_catalog();
    let text = read_text(&sys_dir().join("optionMarket.ini"));
    let mut in_section = false;
    let mut out = Vec::new();
    for raw in text.lines() {
        let line = raw.trim();
        if line.starts_with('[') {
            in_section = line == "[OptionClass_VIX]";
            continue;
        }
        if !in_section {
            continue;
        }
        let Some((_, value)) = line.split_once('=') else {
            continue;
        };
        let mut parts = value.split(',');
        let _name = parts.next();
        let Some(market) = parts.next().and_then(|item| item.trim().parse::<u32>().ok()) else {
            continue;
        };
        let Some(name_id) = parts.next().and_then(|item| item.trim().parse::<u32>().ok()) else {
            continue;
        };
        if let Some(record) = code_table::lookup_name_id(market, name_id) {
            out.push(record);
        }
        if limit > 0 && out.len() >= limit {
            break;
        }
    }
    out
}

const RANK_PAGES: &[&str] = &[
    "郑商所期权", "大商所期权", "上期所期权", "上期能源期权", "广期所期权", "中金所期权", "上交所期权", "深交所期权",
];

/// How the synthetic futures name the ETF of an option.
const ETF_SERIES: &[(&str, &str)] = &[
    ("510050", "50ETF"), ("510300", "SH300ETF"), ("510500", "SH500ETF"), ("588000", "科创50ETF"),
    ("588080", "科创板50ETF"), ("159919", "SZ300ETF"), ("159922", "SZ500ETF"), ("159915", "创业板ETF"),
    ("159901", "SZ100ETF"),
];

/// The underlyings of 标的排名 with the last day of their options. A month with 序列期权 is listed by its
/// synthetic future, and so are the 序列期权 themselves, after the months of the product. Index and ETF
/// options always are, the adjusted contracts (A) after the others.
fn underlying_rank() -> Vec<(String, u32)> {
    let _ = code_table::load_catalog();
    if let Some(rows) = CACHE.lock().unwrap_or_else(|err| err.into_inner()).underlying_rank.clone() {
        return rows;
    }
    let synthetic: HashMap<String, String> = code_table::all_records()
        .into_iter()
        .filter_map(|record| Some((record.name.strip_suffix("合成期货")?.to_owned(), record.symbol)))
        .collect();
    let mut rows = Vec::new();
    let mut seen = HashSet::new();
    for page in RANK_PAGES {
        let Some(book) = folder_books().into_iter().find(|book| book.category == "期权" && book.page == *page) else {
            continue;
        };
        let markets = if book.option_markets.is_empty() { code_table::option_market_ids() } else { book.option_markets.clone() };
        let records = cached_market_records(&markets);
        let mut underlyings = HashMap::new();
        for tab in &book.tabs {
            // (序列期权 or adjusted, name of the synthetic future, underlying) with the first day on
            // which one of its options ends.
            let mut months: BTreeMap<(bool, String, String), u32> = BTreeMap::new();
            for option in &records {
                if !option_matches(option, &book, tab, &mut underlyings) {
                    continue;
                }
                let Some(symbol) = option.underlying_symbol.clone() else { continue };
                let series = option_series(option);
                let cash = tab.gen_market.is_some_and(|market| market <= 1);
                let (serial, name) = if cash {
                    let name = match ETF_SERIES.iter().find(|(etf, _)| *etf == symbol) {
                        Some((_, prefix)) => {
                            let from = series.trim_end_matches('A').len().saturating_sub(4);
                            format!("{prefix}{}", series.get(from..).unwrap_or_default())
                        }
                        None => series.clone(),
                    };
                    (series.ends_with('A'), name)
                } else {
                    (series.ends_with("MS"), String::new())
                };
                let end = option.last_trade_date.unwrap_or(u32::MAX);
                months.entry((serial, name, symbol)).and_modify(|first| *first = (*first).min(end)).or_insert(end);
            }
            for ((serial, series, symbol), end) in months {
                let cash = !series.is_empty();
                let name = if cash {
                    series
                } else {
                    let name = code_table::lookup(&symbol).map(|record| record.name).unwrap_or_default();
                    if serial { format!("{name}MS") } else { name }
                };
                let listed = match synthetic.get(&name) {
                    Some(found) => found.clone(),
                    None if serial || cash => continue,
                    None => symbol,
                };
                if seen.insert(listed.clone()) {
                    rows.push((listed, end));
                }
            }
        }
    }
    CACHE.lock().unwrap_or_else(|err| err.into_inner()).underlying_rank = Some(rows.clone());
    rows
}

/// Underlyings listed by the option `标的排名` page.
pub fn option_underlying_rank(limit: usize) -> Vec<CodeRecord> {
    let limit = if limit == 0 { usize::MAX } else { limit };
    underlying_rank().into_iter().filter_map(|(symbol, _)| code_table::lookup(&symbol)).take(limit).collect()
}

/// The last day of the nearest options of each underlying of 标的排名, as `YYYYMMDD`.
pub fn option_ends() -> HashMap<String, u32> {
    underlying_rank().into_iter().filter(|(_, end)| *end != u32::MAX).collect()
}

/// Saved at-the-money options from `atTheMoneyOption.json`.
pub fn atm_option_contracts(limit: usize) -> Vec<CodeRecord> {
    let _ = code_table::load_catalog();
    let text = read_text(&sys_dir().join("atTheMoneyOption.json"));
    let Ok(value) = serde_json::from_str::<Value>(&text) else {
        return Vec::new();
    };
    let Some(rows) = value.get("optionBeans").and_then(Value::as_array) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for row in rows {
        let Some(market) = row.get("optionMarketId").and_then(Value::as_u64) else {
            continue;
        };
        let Some(name_id) = row.get("optionNameId").and_then(Value::as_u64) else {
            continue;
        };
        if let Some(record) = code_table::lookup_name_id(market as u32, name_id as u32) {
            out.push(record);
        }
        if limit > 0 && out.len() >= limit {
            break;
        }
    }
    out
}

/// Markets the quote server sends to an account without paid rights only after 15 minutes: `sys/ExtentedRights.ini`
/// `[DelayMarketRightsIndex]` less the ones the live board shows without its red `D`.
const DELAYED_MARKETS: &[u32] = &[7, 9, 10, 11, 13, 17, 19, 22, 23, 27, 28, 43, 52, 54, 55, 56, 57, 58, 59, 60, 61];
/// `sys/DelayTimeMarket.ini` `[DelayMarketId15]`: the global indexes with a delay.
const DELAYED_INDEXES: &[u32] = &[
    33926, 33924, 33923, 33940, 33921, 33942, 33943, 33962, 33932, 33951, 33908, 33893, 33900, 33959, 33997, 33998,
];

pub fn is_delayed(record: &CodeRecord) -> bool {
    DELAYED_MARKETS.contains(&record.market_id)
        || (record.market_id == 15 && record.name_id.is_some_and(|id| DELAYED_INDEXES.contains(&id)))
}

pub fn market_type(market_id: u32) -> Option<u32> {
    market_index().get(&market_id).map(|info| info.market_type)
}

/// One `sys/MarketIndex.json` row: the Chinese market name (美国股票, 大连商品) and MarketType.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MarketIndexInfo {
    pub name: String,
    pub market_type: u32,
}

static MARKET_INDEX: LazyLock<Mutex<Option<HashMap<u32, MarketIndexInfo>>>> =
    LazyLock::new(|| Mutex::new(None));

/// `sys/MarketIndex.json` `Markets` keyed by MarketID.
pub fn market_index() -> HashMap<u32, MarketIndexInfo> {
    let mut guard = MARKET_INDEX.lock().unwrap_or_else(|err| err.into_inner());
    if let Some(map) = guard.as_ref() {
        return map.clone();
    }
    let mut map = HashMap::new();
    let text = read_text(&sys_dir().join("MarketIndex.json"));
    if let Ok(value) = serde_json::from_str::<Value>(&strip_json_comments(&text)) {
        if let Some(rows) = value.get("Markets").and_then(Value::as_array) {
            for row in rows {
                let Some(id) = row.get("MarketID").and_then(Value::as_u64) else {
                    continue;
                };
                let name = row
                    .get("MarketName")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_owned();
                let market_type = row.get("MarketType").and_then(Value::as_u64).unwrap_or(0) as u32;
                map.insert(
                    id as u32,
                    MarketIndexInfo {
                        name,
                        market_type,
                    },
                );
            }
        }
    }
    *guard = Some(map.clone());
    map
}

#[cfg(test)]
pub fn invalidate_market_index() {
    *MARKET_INDEX.lock().unwrap_or_else(|err| err.into_inner()) = None;
}

static SECURITY_LABELS: LazyLock<Mutex<Option<HashMap<(u32, String), String>>>> =
    LazyLock::new(|| Mutex::new(None));

/// 键盘精灵's market column for domestic securities: the 分类查找 subclasses shipped in
/// `sys/Class` (`上证A股`, `创业板`, `科创板`, `ETF基金`, `LOF基金`, `上证转债`, `概念指数` ...).
pub fn security_labels() -> HashMap<(u32, String), String> {
    let mut guard = SECURITY_LABELS.lock().unwrap_or_else(|err| err.into_inner());
    if let Some(map) = guard.as_ref() {
        return map.clone();
    }
    let mut map = HashMap::new();
    let sources: &[(&str, &str)] = &[
        ("Stock/index.json", ""),
        ("Stock/chinext.json", "创业板"),
        ("Stock/star.json", "科创板"),
        ("Stock/beijing.json", "北交所"),
        ("Stock/mainbord.json", "A股"),
        ("Fund/etf.json", "ETF基金"),
        ("Fund/lof.json", "LOF基金"),
        ("Bond/shzq.json", "上证债券"),
        ("Bond/shzz.json", "上证转债"),
        ("Bond/szzq.json", "深证债券"),
        ("Bond/szzz.json", "深证转债"),
    ];
    let base = sys_dir().join("Class");
    for &(file, label) in sources {
        let bytes = std::fs::read(base.join(file)).unwrap_or_default();
        let (text, _, _) = GBK.decode(&bytes);
        let Ok(value) = serde_json::from_str::<Value>(&text) else {
            continue;
        };
        let Some(rows) = value.get("Subclass").and_then(Value::as_array) else {
            continue;
        };
        for row in rows {
            let name = if label.is_empty() {
                row.get("name").and_then(Value::as_str).unwrap_or("").to_owned()
            } else {
                (*label).to_owned()
            };
            if name.is_empty() {
                continue;
            }
            for item in row.get("constituent").and_then(Value::as_array).into_iter().flatten() {
                let Some(text) = item.as_str() else { continue };
                let Some((market, code)) = text.split_once(',') else { continue };
                let Ok(market) = market.trim().parse::<u32>() else { continue };
                let code = code.trim().to_ascii_uppercase();
                let value = if label == "A股" {
                    if market == 0 { "上证A股".to_owned() } else { "深证A股".to_owned() }
                } else {
                    name.clone()
                };
                map.entry((market, code)).or_insert(value);
            }
        }
    }
    *guard = Some(map.clone());
    map
}

#[cfg(test)]
pub fn invalidate_security_labels() {
    *SECURITY_LABELS.lock().unwrap_or_else(|err| err.into_inner()) = None;
}

#[cfg(test)]
mod tests {
    use super::*;


    #[test]
    fn rebar_plate_kind_matches_class_plate() {
        let _guard = code_table::test_guard();
        if code_table::load_catalog().unwrap_or(0) == 0 {
            return;
        }
        let record = code_table::lookup("RB2701").expect("RB2701");
        let plate = plate_for(&record).expect("plate");
        assert_eq!(plate.kind, 7);
        assert_eq!(plate.name, "螺纹钢");
        let (trade, quote) = quote_units(&record);
        assert_eq!(trade, "吨/手");
        assert_eq!(quote, "元(人民币)/吨");
        let index = code_table::all_records()
            .into_iter()
            .find(|row| row.name == "300股指加权")
            .expect("300 weighted");
        let (index_trade, index_quote) = quote_units(&index);
        assert_eq!(index_trade, "元/点");
        assert_eq!(index_quote, "指数点");
    }

    #[test]
    fn index_tab_keeps_weighted_and_hides_nearby_series() {
        let _guard = code_table::test_guard();
        if code_table::load_catalog().unwrap_or(0) == 0 {
            return;
        }
        let rows = industry_contracts("股指期货");
        assert!(rows.iter().any(|row| row.name == "300股指加权"));
        assert!(rows.iter().any(|row| row.symbol == "IF2701" && row.is_main_contract()));
        assert!(!rows.iter().any(|row| row.name.ends_with("当月")));
        assert!(!main_futures(20).is_empty());
    }

    #[test]
    fn main_board_follows_industry_product_order() {
        let _guard = code_table::test_guard();
        if code_table::load_catalog().unwrap_or(0) == 0 || industry_tabs().is_empty() {
            return;
        }
        let rows = main_futures(8);
        let actual: Vec<_> = rows
            .iter()
            .map(|row| (ascii_prefix(&row.symbol), row.decimal))
            .collect();
        let expected = [("IF", 1), ("IH", 1), ("IC", 1), ("IM", 1), ("TS", 3), ("TF", 3), ("T", 3), ("TL", 2)];
        assert_eq!(actual, expected.map(|(product, decimal)| (product.to_owned(), decimal)));
        assert!(rows.iter().all(|row| row.series_bit() == 1));
        assert!(rows.iter().all(|row| row.name_id.is_some()));
        assert_eq!(rows[0].unit, Some(300));
        let continuous = code_table::all_records()
            .into_iter()
            .find(|row| row.name == "300股指主连")
            .expect("300 continuous");
        let trade = local_catalog::series_trade_contract(
            continuous.market_id,
            continuous.name_id.expect("continuous name id"),
        )
        .expect("series trade contract");
        assert_eq!(rows[0].symbol, trade);
        assert_eq!(
            local_catalog::market_last_trade_yyyymmdd(rows[0].market_id, &rows[0].symbol),
            Some(20270319)
        );
    }

    /// Every product tab lists its own product only, and the option pages the options on it.
    #[test]
    fn underlying_rank_lists_synthetic_months() {
        let _guard = code_table::test_guard();
        if code_table::load_catalog().unwrap_or(0) == 0 {
            return;
        }
        invalidate_contract_cache();
        let names: Vec<_> = option_underlying_rank(0).into_iter().map(|row| row.name).collect();
        assert!(names[0].starts_with("PTA"), "{}", names[0]);
        for prefix in ["IO", "MO", "50ETF", "SH300ETF", "SZ300ETF", "创业板ETF"] {
            assert!(names.iter().filter(|name| name.starts_with(prefix)).count() > 2, "{prefix}");
        }
        assert!(!names.iter().any(|name| name.contains("华夏") || name == "沪深300"));
        println!("RANK {} {:?}", names.len(), &names[names.len().saturating_sub(66)..]);
    }

    #[test]
    fn product_tabs_list_one_product() {
        let _guard = code_table::test_guard();
        if code_table::load_catalog().unwrap_or(0) == 0 {
            return;
        }
        invalidate_contract_cache();
        for page in ["上期所", "大商所", "郑商所", "广期所", "中金所"] {
            for tab in joined_tabs("期货", page) {
                let rows = quote_contracts("期货", page, &tab);
                assert!(!rows.is_empty(), "{page} {tab}");
                let products: HashSet<_> = rows.iter().filter(|row| row.market_id > 1).filter_map(product_key).collect();
                assert_eq!(products.len(), 1, "{page} {tab}");
            }
        }
        let beans = quote_contracts("期货", "大商所", "豆一");
        assert!(beans.iter().all(|row| !row.name.ends_with("1901")), "contracts of past years stay out");
        assert_eq!(quote_contracts("期货", "中金所", "300股指")[0].name, "沪深300");
        // The product tabs of an exchange page lead into one list.
        let list = quote_list("期货", "大商所", "豆一");
        assert_eq!(list[quote_tab_start("期货", "大商所", "豆一")].name, "豆一加权");
        assert_eq!(list[0].name, "铁矿石加权");
        for page in ["上交所期权", "深交所期权", "中金所期权", "大商所期权", "郑商所期权"] {
            for tab in quote_tabs("期权", page) {
                let rows = quote_contracts("期权", page, &tab);
                assert!(!rows.is_empty() && rows.len() < 2000, "{page} {tab}: {}", rows.len());
            }
        }
        // 300ETF2701 and the contracts a dividend adjusted share their names, not their month.
        for (series, strikes) in quote_contracts("期权", "深交所期权", "深证300ETF").iter().fold(
            HashMap::<String, Vec<String>>::new(),
            |mut found, row| {
                found.entry(option_series(row)).or_default().push(row.strike.unwrap_or_default().to_string());
                found
            },
        ) {
            let odd = strikes.iter().any(|strike| strike.split('.').nth(1).is_some_and(|part| part.len() > 2));
            assert_eq!(series.ends_with('A'), odd, "{series}: {strikes:?}");
        }
        let menu = quote_tab_menu("期货", "中金所", "ETF基金");
        assert_eq!(menu.iter().map(|(label, ..)| label.as_str()).collect::<Vec<_>>(), ["股指ETF", "国债ETF"]);
        assert!(!quote_contracts("期货", "股指ETF", "").is_empty());
        assert!(main_futures(0).iter().all(|row| is_main_month(row)));
        assert!(main_futures(0).len() < 100, "futures only");
    }

    #[test]
    fn foreign_boards_list_products_in_folder_order() {
        let _guard = code_table::test_guard();
        if code_table::load_catalog().unwrap_or(0) == 0 {
            return;
        }
        invalidate_contract_cache();
        let names = |page: &str, tab: &str| -> Vec<String> {
            quote_contracts("外盘", page, tab).into_iter().map(|row| row.name).collect()
        };
        let first = quote_pages("外盘")[0].clone();
        let indexes = names(&first, "股指期货");
        assert_eq!(indexes[..2], ["恒指加权", "恒指主连"]);
        assert!(indexes.iter().all(|name| !name.starts_with("美豆") && !name.starts_with("马棕油")));
        for (tab, product) in [("国债期货", "2年美债"), ("货币期货", "美元指"), ("黑色金属", "铁矿FE"), ("农副", "育肥牛")] {
            assert!(names(&first, tab)[0].starts_with(product), "{tab}");
        }
        assert!(names("芝加哥CBOT", "KC小麦").iter().all(|name| name.starts_with("KC小麦")));
        let months = quote_contracts("外盘", &first, "股指期货");
        assert_eq!(months.iter().filter(|row| row.name.starts_with("恒指") && is_main_month(row)).count(), 1);
        // One contract per product, products in folder order.
        let main: Vec<String> = names("外盘主力合约", "")
            .iter()
            .take(6)
            .map(|name| name.trim_end_matches(|ch: char| ch.is_ascii_digit()).to_owned())
            .collect();
        assert_eq!(main, ["恒指", "H股指", "小恒指", "小H股指", "恒生科技", "A50指"]);
    }

    #[test]
    fn foreign_and_option_folders_list_local_contracts() {
        let _guard = code_table::test_guard();
        if code_table::load_catalog().unwrap_or(0) == 0 {
            return;
        }
        let pages = quote_pages("外盘");
        assert!(pages.iter().any(|page| page.contains("外盘") || page.contains("芝加哥") || page.contains("CBOT")));
        let tabs = quote_tabs("外盘", pages.first().map(String::as_str).unwrap_or(""));
        assert!(!tabs.is_empty());
        let cbot = quote_contracts("外盘", "芝加哥CBOT", "美豆");
        assert!(
            !cbot.is_empty(),
            "CBOT soybean folder should resolve local contracts, pages={pages:?}"
        );
        let option_pages = quote_pages("期权");
        assert_eq!(
            option_pages,
            [
                "我的关注",
                "上期所期权",
                "上期能源期权",
                "大商所期权",
                "郑商所期权",
                "广期所期权",
                "中金所期权",
                "上交所期权",
                "深交所期权",
                "期权主力合约",
                "平值期权",
                "期权条件筛选",
                "期权VIX指数",
                "标的排名",
            ]
        );
        assert!(quote_tabs("期权", "上期所期权").iter().any(|tab| tab == "沪铜"));
        let copper = quote_contracts("期权", "上期所期权", "沪铜");
        assert!(!copper.is_empty(), "沪铜 option chain should list local contracts");
        let calls = quote_contracts("期权", "中金所期权", "沪深300");
        assert!(
            calls.iter().any(|row| row.cp_flag == Some(0) && (row.name.contains("购") || row.name.contains("-C-"))),
            "CFFEX 沪深300 folder should list local calls, got {:?}",
            calls.iter().take(8).map(|row| row.name.clone()).collect::<Vec<_>>()
        );
        let atm = atm_option_contracts(8);
        assert!(!atm.is_empty(), "atTheMoneyOption.json should resolve local NameIDs");
        let vix = option_vix_contracts(8);
        assert!(
            vix.iter().any(|row| row.name.contains("VIX")),
            "optionMarket.ini VIX name ids should resolve local contracts, got {:?}",
            vix.iter().map(|row| row.name.clone()).collect::<Vec<_>>()
        );
        let underlyings = option_underlying_rank(8);
        assert!(
            !underlyings.is_empty(),
            "标的排名 should list local underlying futures"
        );
        assert_eq!(
            quote_pages("场外OTC"),
            ["外汇", "伦敦金", "上海黄金交易所"]
        );
        assert!(quote_tabs("场外OTC", "外汇").iter().any(|tab| tab == "人民币"));
        assert!(quote_tabs("场外OTC", "伦敦金").is_empty());
        let rmb = quote_contracts("场外OTC", "外汇", "人民币");
        assert_eq!(rmb.first().and_then(|row| row.code), Some(8188));
        assert_eq!(rmb.get(1).map(|row| row.name.as_str()), Some("欧元牌价"));
        assert_eq!(rmb.first().map(|row| row.symbol.as_str()), Some("美元牌价"));
        assert_eq!(crate::quote::normalize_symbol("美元牌价").ok().as_deref(), Some("美元牌价"));
        assert!(
            rmb.iter().any(|row| row.name == "欧元纽元"),
            "欧元纽元应按 GBK 名称显示, names={:?}",
            rmb.iter().map(|row| row.name.clone()).collect::<Vec<_>>()
        );
        assert_eq!(rmb.last().and_then(|row| row.code), Some(9064));
        let usd = quote_contracts("场外OTC", "外汇", "美元");
        assert!(
            !usd.is_empty() && usd.iter().any(|row| row.name == "美元指数"),
            "美元页应按 fx-my.dpg 列出本地合约, names={:?}",
            usd.iter().take(6).map(|row| row.name.clone()).collect::<Vec<_>>()
        );
        let london = quote_contracts("场外OTC", "伦敦金", "");
        assert!(
            london.iter().any(|row| row.name == "伦敦金"),
            "伦敦金页应列出本地黄金现货, names={:?}",
            london.iter().map(|row| row.name.clone()).collect::<Vec<_>>()
        );
        let sge = quote_contracts("场外OTC", "上海黄金交易所", "");
        assert!(
            sge.len() >= 10 && sge.iter().any(|row| row.name.contains("金")),
            "上海黄金交易所应按 sge.dpg 列出本地合约, names={:?}",
            sge.iter().map(|row| row.name.clone()).collect::<Vec<_>>()
        );
        let hk = quote_contracts("股票", "香港内资股", "全部");
        assert!(!hk.is_empty(), "香港股票全部页应按 MarketID 23 列出本地合约");
        let pages = quote_pages("股票");
        assert_eq!(
            pages,
            ["全球股票指数", "国内股票", "香港股票", "美国股票"],
            "股票书签应按 folders_gp.bin 显示, pages={pages:?}"
        );
        let tabs = quote_tabs("股票", "国内股票");
        assert_eq!(tabs.first().map(String::as_str), Some("分类查找"));
        assert!(tabs.iter().any(|tab| tab == "行业板块"), "tabs={tabs:?}");
        assert!(
            quote_tab_items("股票", "国内股票", "分类查找")
                .iter()
                .any(|tab| tab == "沪深京")
        );
        assert!(
            quote_tab_items("股票", "国内股票", "指数板块")
                .iter()
                .any(|tab| tab == "沪深300")
        );
        let hsj = quote_contracts("股票", "国内股票", "沪深京");
        assert_eq!(hsj.first().and_then(|row| row.code), Some(600000));
        assert_eq!(hsj.first().map(|row| row.symbol.as_str()), Some("600000"));
        assert!(
            hsj.iter().any(|row| row.code == Some(600000)),
            "沪深京应按 sys/Class 成分列出 600000, got {}",
            hsj.len()
        );
        let csi = quote_contracts("股票", "国内股票", "沪深300");
        assert!(
            csi.len() >= 280,
            "沪深300 成分应按 index_component.json 列出已在本地代码表中的合约, got {}",
            csi.len()
        );
        let connect = quote_contracts("股票", "香港内资股", "沪港通");
        assert!(
            !connect.is_empty(),
            "沪港通应按 HKStock/sh_sz_hk.json 的 340 列出本地合约"
        );
        let south = quote_contracts("股票", "香港内资股", "深港通");
        assert!(
            !south.is_empty(),
            "深港通应按 HKStock/sh_sz_hk.json 的 339 列出本地合约"
        );
        assert!(
            quote_tab_items("股票", "国内股票", "行业板块")
                .iter()
                .any(|tab| tab == "化学原料"),
            "行业板块应按 industry.json SubID 1102 展开"
        );
        let us = quote_contracts("股票", "美国股票", "全部");
        assert!(!us.is_empty(), "美国股票全部页应按 MarketID 58 列出本地合约");
        assert!(
            quote_tab_items("股票", "美国股票", "行业")
                .iter()
                .any(|tab| tab == "保险"),
            "美国行业应按 industry_us.json SubID 2349 展开"
        );
        let main = quote_contracts("期货", "上期所", "主力");
        assert!(
            main.iter().any(|row| row.is_main_contract()),
            "上期所主力页应按 TabFilter 100 列出本地主力月, got {}",
            main.len()
        );
        let weighted = quote_contracts("期货", "上期所", "加权");
        assert!(
            weighted.iter().all(|row| row.series_bit() == 2) && !weighted.is_empty(),
            "上期所加权页应按 TabFilter 200 列出加权合约, got {}",
            weighted.len()
        );
        let continuous = quote_contracts("期货", "上期所", "主连");
        assert!(
            continuous.iter().all(|row| row.series_bit() == 8) && !continuous.is_empty(),
            "上期所主连页应按 TabFilter 300 列出主连合约, got {}",
            continuous.len()
        );
        assert_eq!(quote_pages("期货"), FUTURES_BOARD_PAGES);
        let night_main = quote_contracts("期货", "夜市", "主力");
        assert!(!night_main.is_empty(), "夜市主力应按同页 TabClass 市场列出主力月");
        let lme = quote_contracts("外盘", "伦敦LME", "Lme铜");
        assert!(
            !lme.is_empty() && lme.iter().all(|row| row.name.contains("铜") && !row.name.contains("铝合金")),
            "Lme铜应按本地市场 11/52 名称含铜的合约列出, got {:?}",
            lme.iter().take(6).map(|row| row.name.clone()).collect::<Vec<_>>()
        );
        let global = quote_contracts("股票", "全球股票指数", "全球股票指数");
        assert!(
            !global.is_empty(),
            "全球股票指数应按 MarketIndex 市场 15 列出本地合约, got {}",
            global.len()
        );
        let first: Vec<&str> = global.iter().take(11).map(|row| row.name.as_str()).collect();
        assert_eq!(
            first,
            ["上证指数", "深证成指", "北证50", "沪深300", "上证50", "中证500", "中证1000", "科创50", "中小100", "创业板指", "道琼工业"]
        );
        let cbot_main = quote_contracts("外盘", "芝加哥CBOT", "主力");
        assert!(
            !cbot_main.is_empty()
                && cbot_main.iter().all(|row| row.series_bit() == 1)
                && cbot_main.iter().any(|row| row.name.contains("美豆")),
            "芝加哥CBOT 主力页应按本地 Type 字节列出主力月, got {:?}",
            cbot_main.iter().take(8).map(|row| row.name.clone()).collect::<Vec<_>>()
        );
        // `Type` still marks an earlier month after a rollover; the 主连 row names the current one.
        let rebar = code_table::all_records().into_iter().find(|row| row.name == "螺纹钢主连").and_then(|row| {
            local_catalog::series_trade_contract(row.market_id, row.name_id?)
        });
        let shfe_main: Vec<String> = quote_contracts("期货", "上期所", "主力")
            .into_iter()
            .map(|row| row.symbol)
            .filter(|symbol| symbol.starts_with("RB"))
            .collect();
        assert_eq!(shfe_main, rebar.into_iter().collect::<Vec<_>>());
    }
}
