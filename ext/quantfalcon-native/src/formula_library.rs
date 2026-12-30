// SPDX-License-Identifier: GPL-3.0-only

use std::path::{Path, PathBuf};

const CATEGORY_ORDER: [&str; 9] = [
    "K线形态",
    "趋势分析",
    "摆动分析",
    "量仓分析",
    "编写示例",
    "其他",
    "自编",
    "红顶趋势",
    "测试",
];

/// Groups the program itself refers to by name. They are always listed and keep their name.
const FIXED_GROUPS: [&str; 7] = ["K线形态", "趋势分析", "摆动分析", "量仓分析", "编写示例", "其他", "自编"];
const FIXED_GROUP_ERROR: &str = "系统分组不能修改或删除。";

#[derive(Debug, Clone, PartialEq, Default)]
pub struct FormulaParam {
    pub name: String,
    pub min: f64,
    pub max: f64,
    pub default: f64,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct FormulaEntry {
    pub category: String,
    pub name: String,
    pub file: String,
    pub description: String,
    pub params: Vec<FormulaParam>,
    pub code: String,
    pub version: String,
    pub edit_time: String,
    pub encrypted: bool,
    /// `<PROPERTY>`: 1 draws on the main chart, 0 draws on a sub chart.
    pub property: i32,
}

/// The packed formulas, parsed once.
fn builtin_library() -> &'static [FormulaEntry] {
    static ENTRIES: std::sync::LazyLock<Vec<FormulaEntry>> = std::sync::LazyLock::new(|| {
        crate::builtin_formulas::FORMULAS
            .iter()
            .map(|(category, file, text)| parse_xtrd(category, file, text.as_bytes()))
            .collect()
    });
    &ENTRIES
}

pub(crate) fn decode_text(raw: &[u8]) -> String {
    if raw.starts_with(&[0xef, 0xbb, 0xbf]) {
        return String::from_utf8_lossy(&raw[3..]).into_owned();
    }
    match std::str::from_utf8(raw) {
        Ok(text) => text.to_owned(),
        Err(_) => encoding_rs::GBK.decode(raw).0.into_owned(),
    }
}

fn section(text: &str, tag: &str) -> Option<String> {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let start = text.find(&open)? + open.len();
    let rest = &text[start..];
    let end = rest.find(&close)?;
    Some(
        rest[..end]
            .trim_start_matches(['\r', '\n'])
            .trim_end_matches(['\r', '\n'])
            .to_owned(),
    )
}

fn parse_params(raw: &str) -> Vec<FormulaParam> {
    let mut out = Vec::new();
    for line in raw.lines() {
        let line = line.trim();
        let body = line
            .strip_prefix('[')
            .and_then(|rest| rest.strip_suffix(']'));
        let Some(body) = body else { continue };
        let parts: Vec<&str> = body.split(',').map(str::trim).collect();
        if parts.len() < 4 {
            continue;
        }
        let (Ok(min), Ok(max), Ok(default)) = (
            parts[1].parse::<f64>(),
            parts[2].parse::<f64>(),
            parts[3].parse::<f64>(),
        ) else {
            continue;
        };
        out.push(FormulaParam {
            name: parts[0].to_owned(),
            min,
            max,
            default,
        });
    }
    out
}

/// Parses one `.XTRD` file. Encrypted files carry no `<CODE>` section.
pub fn parse_xtrd(category: &str, file: &str, raw: &[u8]) -> FormulaEntry {
    let text = decode_text(raw);
    let name = file
        .strip_suffix(".XTRD")
        .or_else(|| file.strip_suffix(".xtrd"))
        .unwrap_or(file)
        .to_owned();
    let code = section(&text, "CODE").unwrap_or_default();
    let encrypted = code.trim().is_empty();
    FormulaEntry {
        category: category.to_owned(),
        name,
        file: file.to_owned(),
        description: section(&text, "DESCRIPTION").unwrap_or_default(),
        params: section(&text, "PARAM")
            .map(|raw| parse_params(&raw))
            .unwrap_or_default(),
        code,
        version: section(&text, "VERSION").unwrap_or_default(),
        edit_time: section(&text, "EDITTIME").unwrap_or_default(),
        encrypted,
        property: section(&text, "PROPERTY")
            .and_then(|value| value.trim().parse::<i32>().ok())
            .unwrap_or(0),
    }
}

fn ordered_files(dir: &Path) -> Vec<String> {
    let mut listed: Vec<String> = Vec::new();
    let order_path = dir.join("Order.ini");
    if let Ok(raw) = std::fs::read(&order_path) {
        let text = decode_text(&raw);
        for line in text.lines() {
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            if key.trim().to_ascii_uppercase().starts_with("ITEM") {
            let file = value.trim();
            if file.to_ascii_lowercase().ends_with(".xtrd")
                && !listed.iter().any(|item| item.eq_ignore_ascii_case(file))
            {
                listed.push(file.to_owned());
            }
            }
        }
    }

    let mut rest: Vec<String> = Vec::new();
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if !name.to_ascii_lowercase().ends_with(".xtrd") {
                continue;
            }
            if listed.iter().any(|item| item.eq_ignore_ascii_case(&name)) {
                continue;
            }
            rest.push(name);
        }
    }
    rest.sort_by(|a, b| a.to_lowercase().cmp(&b.to_lowercase()));
    listed.extend(rest);
    listed
}

fn category_rank(name: &str) -> usize {
    CATEGORY_ORDER
        .iter()
        .position(|item| *item == name)
        .unwrap_or(CATEGORY_ORDER.len())
}

pub fn user_types_dir() -> Option<PathBuf> {
    crate::storage::runtime_dir().map(|dir| dir.join("Formula").join("TYPES"))
}

fn user_common_index_path() -> Option<PathBuf> {
    crate::storage::runtime_dir().map(|dir| dir.join("Formula").join("CommonIndex.ini"))
}

/// GBK as the original client writes it. Text outside GBK (a Korean group name) becomes UTF-8 with a BOM.
pub(crate) fn encode_gbk(text: &str) -> Vec<u8> {
    let (raw, _, unmappable) = encoding_rs::GBK.encode(text);
    if unmappable {
        return [&[0xef, 0xbb, 0xbf], text.as_bytes()].concat();
    }
    raw.into_owned()
}

fn formula_name(file: &str) -> String {
    file.strip_suffix(".XTRD")
        .or_else(|| file.strip_suffix(".xtrd"))
        .unwrap_or(file)
        .to_owned()
}

pub(crate) fn parse_common_index(text: &str) -> Vec<(String, Vec<String>)> {
    let mut out: Vec<(String, Vec<String>)> = Vec::new();
    let mut current = String::new();
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') && line.ends_with(']') {
            current = line[1..line.len() - 1].to_owned();
            if !out.iter().any(|(name, _)| name == &current) {
                out.push((current.clone(), Vec::new()));
            }
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        if !key.trim().to_ascii_uppercase().starts_with("INDEX") || current.is_empty() {
            continue;
        }
        let name = formula_name(value.trim());
        if name.is_empty() {
            continue;
        }
        if let Some((_, names)) = out.iter_mut().find(|(item, _)| item == &current) {
            if !names.iter().any(|item| item == &name) {
                names.push(name);
            }
        }
    }
    out
}

pub(crate) fn format_common_index(rows: &[(String, Vec<String>)]) -> String {
    let mut text = String::new();
    for (category, names) in rows {
        text.push_str(&format!("[{category}]\r\nNum={}\r\n", names.len()));
        for (index, name) in names.iter().enumerate() {
            text.push_str(&format!("Index{index:04}={name}\r\n"));
        }
    }
    text
}

fn builtin_common(list: &[(&str, &str)]) -> Vec<(String, Vec<String>)> {
    CATEGORY_ORDER
        .iter()
        .map(|category| {
            let names = list.iter().filter(|(item, _)| item == category).map(|(_, name)| (*name).to_owned());
            ((*category).to_owned(), names.collect())
        })
        .collect()
}

/// Common indicator names of the Tick chart.
pub fn tick_common_index() -> Vec<(String, Vec<String>)> {
    builtin_common(crate::builtin_formulas::COMMON_TICK)
}

pub fn load_common_index() -> Vec<(String, Vec<String>)> {
    let Some(raw) = user_common_index_path().and_then(|path| std::fs::read(path).ok()) else {
        return builtin_common(crate::builtin_formulas::COMMON);
    };
    let mut rows = parse_common_index(&decode_text(&raw));
    for category in CATEGORY_ORDER {
        if !rows.iter().any(|(name, _)| name == category) {
            rows.push((category.to_owned(), Vec::new()));
        }
    }
    rows.sort_by(|a, b| category_rank(&a.0).cmp(&category_rank(&b.0)));
    rows
}

pub fn save_common_index(rows: &[(String, Vec<String>)]) -> Result<(), String> {
    let path = user_common_index_path().ok_or_else(|| "没有可写的本地公式目录".to_string())?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|err| err.to_string())?;
    }
    std::fs::write(path, encode_gbk(&format_common_index(rows))).map_err(|err| err.to_string())
}

fn merge_user_library(base: &mut Vec<FormulaEntry>, user_dir: &Path) {
    for entry in load_library_from(user_dir) {
        if let Some(existing) = base.iter_mut().find(|item| {
            item.category == entry.category && item.file.eq_ignore_ascii_case(&entry.file)
        }) {
            *existing = entry;
        } else {
            base.push(entry);
        }
    }
    base.sort_by(|a, b| {
        category_rank(&a.category)
            .cmp(&category_rank(&b.category))
            .then_with(|| a.category.cmp(&b.category))
    });
}

/// Every formula: the packed ones, and the user's over or beside them.
pub fn load_library() -> Vec<FormulaEntry> {
    let mut entries = builtin_library().to_vec();
    if let Some(user) = user_types_dir() {
        if user.is_dir() {
            merge_user_library(&mut entries, &user);
        }
    }
    let groups = load_groups();
    entries.sort_by_key(|entry| groups.iter().position(|name| *name == entry.category).unwrap_or(groups.len()));
    entries
}

/// The `ITEM` values of an `Order.ini`.
pub(crate) fn order_items(text: &str) -> Vec<String> {
    text.lines()
        .filter_map(|line| line.split_once('='))
        .filter(|(key, value)| key.trim().to_ascii_uppercase().starts_with("ITEM") && !value.trim().is_empty())
        .map(|(_, value)| value.trim().to_owned())
        .collect()
}

fn same_name(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

/// Every indicator group in display order: `TYPES\Order.ini` first, then the groups it does not list.
pub fn load_groups() -> Vec<String> {
    let mut known: Vec<String> = FIXED_GROUPS.iter().map(|name| (*name).to_owned()).collect();
    let mut listed = Vec::new();
    if let Some(root) = user_types_dir() {
        if let Ok(raw) = std::fs::read(root.join("Order.ini")) {
            listed = order_items(&decode_text(&raw));
        }
        if let Ok(entries) = std::fs::read_dir(&root) {
            let mut own: Vec<String> = entries
                .flatten()
                .filter(|entry| entry.path().is_dir())
                .map(|entry| entry.file_name().to_string_lossy().into_owned())
                .filter(|name| !name.starts_with('.') && !known.iter().any(|item| same_name(item, name)))
                .collect();
            own.sort_by(|a, b| category_rank(a).cmp(&category_rank(b)).then_with(|| a.cmp(b)));
            known.extend(own);
        }
    }
    let mut out: Vec<String> = Vec::new();
    for name in listed.iter().chain(known.iter()) {
        let Some(found) = known.iter().find(|item| same_name(item, name)) else { continue };
        if !out.contains(found) {
            out.push(found.clone());
        }
    }
    out
}

/// The trimmed group name, or why it cannot be one. The rules are the original client's.
pub(crate) fn check_group_name(name: &str) -> Result<String, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("您输入的分组名称不能为空，请重新输入！".into());
    }
    if name.chars().count() > 31 {
        return Err("您输入的分组名称大于31个字符，请重新输入！".into());
    }
    if name.contains(['\\', '/', ':', '*', '?', '？', '<', '>', '|', '"', '.']) || name.contains(char::is_control) {
        return Err("您输入的分组名称不能含有无效字符 \\ / : * ? < > | \" .，请重新输入！".into());
    }
    Ok(name.to_owned())
}

fn formula_root() -> Result<PathBuf, String> {
    let root = user_types_dir().ok_or_else(|| "没有可写的本地公式目录".to_string())?;
    std::fs::create_dir_all(&root).map_err(|err| err.to_string())?;
    Ok(root)
}

pub fn create_group(name: &str) -> Result<String, String> {
    let name = check_group_name(name)?;
    let mut groups = load_groups();
    if groups.iter().any(|item| same_name(item, &name)) {
        return Err("指标分组名称重复，请重新输入！".into());
    }
    let root = formula_root()?;
    std::fs::create_dir_all(root.join(&name)).map_err(|err| err.to_string())?;
    groups.push(name.clone());
    write_order(&root, &groups)?;
    Ok(name)
}

/// Applies a changed group name (`None`: deleted) to the user's `CommonIndex.ini`, when there is one.
fn update_common_group(group: &str, renamed: Option<&str>) -> Result<(), String> {
    if !user_common_index_path().is_some_and(|path| path.is_file()) {
        return Ok(());
    }
    let mut rows = load_common_index();
    match renamed {
        Some(name) => rows.iter_mut().filter(|row| row.0 == group).for_each(|row| row.0 = name.to_owned()),
        None => rows.retain(|row| row.0 != group),
    }
    save_common_index(&rows)
}

pub fn rename_group(from: &str, to: &str) -> Result<String, String> {
    if FIXED_GROUPS.contains(&from) {
        return Err(FIXED_GROUP_ERROR.into());
    }
    let mut groups = load_groups();
    let Some(index) = groups.iter().position(|item| item == from) else {
        return Err("请选择要修改的指标分组！".into());
    };
    let to = check_group_name(to)?;
    if to == from {
        return Ok(to);
    }
    if groups.iter().enumerate().any(|(at, item)| at != index && same_name(item, &to)) {
        return Err("指标分组名称重复，请重新输入！".into());
    }
    let root = formula_root()?;
    std::fs::rename(root.join(from), root.join(&to)).map_err(|err| err.to_string())?;
    groups[index] = to.clone();
    write_order(&root, &groups)?;
    update_common_group(from, Some(&to))?;
    Ok(to)
}

/// Deletes a group of the user's with every formula in it.
pub fn delete_group(name: &str) -> Result<(), String> {
    if FIXED_GROUPS.contains(&name) {
        return Err(FIXED_GROUP_ERROR.into());
    }
    let mut groups = load_groups();
    if !groups.iter().any(|item| item == name) {
        return Err("请选择要删除的指标分组！".into());
    }
    let root = formula_root()?;
    std::fs::remove_dir_all(root.join(name)).map_err(|_| "删除指标分组失败！".to_string())?;
    groups.retain(|item| item != name);
    write_order(&root, &groups)?;
    update_common_group(name, None)
}

/// Saves the display order. Unknown names are ignored and groups left out stay at the end.
pub fn save_group_order(names: &[String]) -> Result<(), String> {
    let current = load_groups();
    let mut ordered: Vec<String> = Vec::new();
    for name in names.iter().chain(current.iter()) {
        if current.contains(name) && !ordered.contains(name) {
            ordered.push(name.clone());
        }
    }
    write_order(&formula_root()?, &ordered)
}

/// The bytes of a formula as a file holds them; encrypted ones stay encrypted.
pub(crate) fn raw_entry(category: &str, file: &str) -> Option<Vec<u8>> {
    if !safe_component(category) || !safe_component(file) {
        return None;
    }
    if let Some(raw) = user_types_dir().and_then(|root| std::fs::read(root.join(category).join(file)).ok()) {
        return Some(raw);
    }
    crate::builtin_formulas::FORMULAS
        .iter()
        .find(|(group, name, _)| *group == category && name.eq_ignore_ascii_case(file))
        .map(|(_, _, text)| encode_gbk(text))
}

/// Writes a formula file as it is into the user's library.
pub(crate) fn write_raw_entry(category: &str, file: &str, raw: &[u8]) -> Result<(), String> {
    let dir = formula_root()?.join(category);
    std::fs::create_dir_all(&dir).map_err(|err| err.to_string())?;
    let mut files = ordered_files(&dir);
    std::fs::write(dir.join(file), raw).map_err(|err| err.to_string())?;
    if !files.iter().any(|item| item.eq_ignore_ascii_case(file)) {
        files.push(file.to_owned());
        write_order(&dir, &files)?;
    }
    Ok(())
}

pub fn load_library_from(types_dir: &Path) -> Vec<FormulaEntry> {
    let Ok(entries) = std::fs::read_dir(types_dir) else {
        return Vec::new();
    };
    let mut categories: Vec<(String, PathBuf)> = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') {
            continue;
        }
        categories.push((name, path));
    }
    categories.sort_by(|a, b| {
        category_rank(&a.0)
            .cmp(&category_rank(&b.0))
            .then_with(|| a.0.cmp(&b.0))
    });

    let mut out = Vec::new();
    for (category, dir) in categories {
        for file in ordered_files(&dir) {
            let path = dir.join(&file);
            match std::fs::read(&path) {
                Ok(raw) => out.push(parse_xtrd(&category, &file, &raw)),
                Err(_) => continue,
            }
        }
    }
    out
}

pub(crate) fn safe_component(value: &str) -> bool {
    !value.is_empty()
        && value != "."
        && value != ".."
        && !value.contains(['/', '\\', '\0'])
}

pub(crate) fn order_text(files: &[String]) -> String {
    let mut text = format!("[FILES]\r\nNum={}\r\n", files.len());
    for (index, file) in files.iter().enumerate() {
        text.push_str(&format!("ITEM{index:04}={file}\r\n"));
    }
    text
}

pub(crate) fn write_order(dir: &Path, files: &[String]) -> Result<(), String> {
    std::fs::write(dir.join("Order.ini"), encode_gbk(&order_text(files))).map_err(|err| err.to_string())
}

fn format_xtrd(entry: &FormulaEntry) -> String {
    let mut params = String::new();
    for param in &entry.params {
        params.push_str(&format!(
            "[{},{},{},{}]\r\n",
            param.name, param.min, param.max, param.default
        ));
    }
    format!(
        "<DESCRIPTION>\r\n{}\r\n</DESCRIPTION>\r\n<PARAM>\r\n{}</PARAM>\r\n<CODE>\r\n{}\r\n</CODE>\r\n<VERSION>\r\n{}\r\n</VERSION>\r\n<EDITTIME>\r\n{}\r\n</EDITTIME>\r\n<PROPERTY>\r\n{}\r\n</PROPERTY>\r\n",
        entry.description,
        params,
        entry.code,
        if entry.version.is_empty() { "130112" } else { &entry.version },
        entry.edit_time,
        entry.property
    )
}

pub fn save_entry(entry: &FormulaEntry) -> Result<FormulaEntry, String> {
    if !safe_component(&entry.category) || !safe_component(&entry.file) {
        return Err("公式分类或文件名无效".into());
    }
    if entry.encrypted || entry.code.trim().is_empty() {
        return Err("加密公式不能写入".into());
    }
    let root = user_types_dir().ok_or_else(|| "没有可写的本地公式目录".to_string())?;
    let dir = root.join(&entry.category);
    std::fs::create_dir_all(&dir).map_err(|err| err.to_string())?;
    let file = if entry.file.to_ascii_lowercase().ends_with(".xtrd") {
        entry.file.clone()
    } else {
        format!("{}.XTRD", entry.file)
    };
    let mut saved = entry.clone();
    saved.file = file.clone();
    saved.name = formula_name(&file);
    saved.encrypted = false;
    std::fs::write(dir.join(&file), encode_gbk(&format_xtrd(&saved))).map_err(|err| err.to_string())?;
    let mut files = ordered_files(&dir);
    if !files.iter().any(|item| item.eq_ignore_ascii_case(&file)) {
        files.push(file);
        write_order(&dir, &files)?;
    }
    Ok(saved)
}

pub fn delete_user_entry(category: &str, file: &str) -> Result<bool, String> {
    if !safe_component(category) || !safe_component(file) {
        return Err("公式分类或文件名无效".into());
    }
    let Some(root) = user_types_dir() else {
        return Ok(false);
    };
    let path = root.join(category).join(file);
    if !path.is_file() {
        return Ok(false);
    }
    std::fs::remove_file(&path).map_err(|err| err.to_string())?;
    Ok(true)
}

pub fn install_entry_exists(category: &str, file: &str) -> bool {
    safe_component(category)
        && safe_component(file)
        && builtin_library().iter().any(|entry| entry.category == category && entry.file == file)
}

pub fn export_entry(category: &str, file: &str, dest: &Path) -> Result<(), String> {
    let entry = load_entry(category, file).ok_or_else(|| "未找到该公式".to_string())?;
    if entry.encrypted {
        return Err("加密公式不能导出源码".into());
    }
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent).map_err(|err| err.to_string())?;
    }
    std::fs::write(dest, encode_gbk(&format_xtrd(&entry))).map_err(|err| err.to_string())
}

pub fn import_entry(category: &str, source: &Path) -> Result<FormulaEntry, String> {
    if !safe_component(category) {
        return Err("公式分类无效".into());
    }
    let file = source
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| "导入文件名无效".to_string())?
        .to_owned();
    if !file.to_ascii_lowercase().ends_with(".xtrd") {
        return Err("只能导入 .XTRD 公式".into());
    }
    let raw = std::fs::read(source).map_err(|err| err.to_string())?;
    let entry = parse_xtrd(category, &file, &raw);
    if entry.encrypted {
        return Err("加密公式不能导入为可编辑公式".into());
    }
    save_entry(&entry)
}

fn copy_dir(from: &Path, to: &Path) -> Result<(), String> {
    std::fs::create_dir_all(to).map_err(|err| err.to_string())?;
    let Ok(entries) = std::fs::read_dir(from) else {
        return Ok(());
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let dest = to.join(entry.file_name());
        if path.is_dir() {
            copy_dir(&path, &dest)?;
        } else {
            std::fs::copy(&path, &dest).map_err(|err| err.to_string())?;
        }
    }
    Ok(())
}

pub fn backup_user_formulas() -> Result<String, String> {
    let root = user_types_dir().ok_or_else(|| "没有可写的本地公式目录".to_string())?;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|value| value.as_secs())
        .unwrap_or(0);
    let dest = root
        .parent()
        .unwrap_or(&root)
        .join("Backup")
        .join(format!("formula-{stamp}"));
    if root.is_dir() {
        copy_dir(&root, &dest)?;
    } else {
        std::fs::create_dir_all(&dest).map_err(|err| err.to_string())?;
    }
    if let Some(common) = user_common_index_path().filter(|path| path.is_file()) {
        if let Some(parent) = dest.parent() {
            let _ = std::fs::copy(common, parent.join(format!("CommonIndex-{stamp}.ini")));
        }
    }
    Ok(dest.display().to_string())
}

pub fn restore_latest_backup() -> Result<String, String> {
    let root = user_types_dir().ok_or_else(|| "没有可写的本地公式目录".to_string())?;
    let backup_root = root.parent().unwrap_or(&root).join("Backup");
    let mut latest: Option<PathBuf> = None;
    if let Ok(entries) = std::fs::read_dir(&backup_root) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir()
                && path
                    .file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(|name| name.starts_with("formula-"))
            {
                if latest.as_ref().is_none_or(|current| path > *current) {
                    latest = Some(path);
                }
            }
        }
    }
    let Some(source) = latest else {
        return Err("没有本地指标备份".into());
    };
    if root.is_dir() {
        std::fs::remove_dir_all(&root).map_err(|err| err.to_string())?;
    }
    copy_dir(&source, &root)?;
    Ok(source.display().to_string())
}

/// Loads one entry's full description/code by category directory and file name.
pub fn load_entry(category: &str, file: &str) -> Option<FormulaEntry> {
    if let Some(user) = user_types_dir() {
        if let Some(entry) = load_entry_from(&user, category, file) {
            return Some(entry);
        }
    }
    builtin_library().iter().find(|entry| entry.category == category && entry.file == file).cloned()
}

pub fn load_entry_from(types_dir: &Path, category: &str, file: &str) -> Option<FormulaEntry> {
    if !safe_component(category) || !safe_component(file) {
        return None;
    }
    let path = types_dir.join(category).join(file);
    let raw = std::fs::read(path).ok()?;
    Some(parse_xtrd(category, file, &raw))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "<DESCRIPTION>\r\n原理：\r\n  BOLL由支撑线组成\r\n</DESCRIPTION>\r\n<PARAM>\r\n[N,5.000000,300.000000,26.000000]\r\n[P,1.000000,10.000000,2.000000]\r\n</PARAM>\r\n<CODE>\r\nMID:MA(CLOSE,N);\r\nTOP:MID+P*STD(CLOSE,N);\r\n</CODE>\r\n<VERSION>\r\n130112\r\n</VERSION>\r\n<EDITTIME>\r\n2022年04月08日11:00:00\r\n</EDITTIME>\r\n";

    #[test]
    fn parses_plain_xtrd_sections() {
        let entry = parse_xtrd("趋势分析", "BOLL.XTRD", SAMPLE.as_bytes());
        assert_eq!(entry.name, "BOLL");
        assert_eq!(entry.category, "趋势分析");
        assert!(!entry.encrypted);
        assert!(entry.description.contains("支撑线"));
        assert_eq!(entry.params.len(), 2);
        assert_eq!(entry.params[0].name, "N");
        assert_eq!(entry.params[0].default, 26.0);
        assert_eq!(entry.params[1].max, 10.0);
        assert_eq!(entry.code, "MID:MA(CLOSE,N);\r\nTOP:MID+P*STD(CLOSE,N);");
        assert_eq!(entry.version, "130112");
    }

    #[test]
    fn binary_file_without_code_is_marked_encrypted() {
        let raw = [
            0x4au8, 0x6d, 0x38, 0x00, b'A', b'n', b't', b'i', b'-', b'D', b'e', b'c', 0xff, 0xfe,
        ];
        let entry = parse_xtrd("红顶趋势", "红顶趋势主图.XTRD", &raw);
        assert!(entry.encrypted);
        assert!(entry.code.is_empty());
        assert_eq!(entry.name, "红顶趋势主图");
    }

    #[test]
    fn gbk_description_decodes() {
        // GBK bytes for "测试" are B2 E2 CA D4.
        let mut raw = Vec::new();
        raw.extend_from_slice(b"<DESCRIPTION>\r\n");
        raw.extend_from_slice(&[0xb2, 0xe2, 0xca, 0xd4]);
        raw.extend_from_slice(b"\r\n</DESCRIPTION>\r\n<CODE>\r\nA:CLOSE;\r\n</CODE>\r\n");
        let entry = parse_xtrd("其他", "T.XTRD", &raw);
        assert_eq!(entry.description, "测试");
        assert_eq!(entry.code, "A:CLOSE;");
    }

    #[test]
    fn reads_directory_and_respects_order_ini() {
        let dir = std::env::temp_dir().join(format!(
            "quantfalcon-formula-lib-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let cat = dir.join("趋势分析");
        std::fs::create_dir_all(&cat).unwrap();
        std::fs::write(cat.join("Order.ini"), "[FILES]\r\nNum=2\r\nITEM0000=B.XTRD\r\nITEM0001=A.XTRD\r\n").unwrap();
        std::fs::write(cat.join("A.XTRD"), SAMPLE).unwrap();
        std::fs::write(cat.join("B.XTRD"), SAMPLE).unwrap();
        std::fs::write(cat.join("C.XTRD"), SAMPLE).unwrap();
        let lib = load_library_from(&dir);
        let files: Vec<&str> = lib.iter().map(|item| item.file.as_str()).collect();
        assert_eq!(files, vec!["B.XTRD", "A.XTRD", "C.XTRD"]);
        let entry = load_entry_from(&dir, "趋势分析", "B.XTRD").unwrap();
        assert_eq!(entry.name, "B");
        assert!(load_entry_from(&dir, "..", "B.XTRD").is_none());
        assert!(load_entry_from(&dir, "趋势分析", "../A.XTRD").is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn common_index_roundtrip_keeps_category_order() {
        let text = "[趋势分析]\r\nNum=2\r\nIndex0000=MA组合\r\nIndex0001=BOLL\r\n[测试]\r\nNum=0\r\n";
        let rows = parse_common_index(text);
        assert_eq!(rows[0].0, "趋势分析");
        assert_eq!(rows[0].1, vec!["MA组合", "BOLL"]);
        assert!(rows[1].1.is_empty());
        let again = parse_common_index(&format_common_index(&rows));
        assert_eq!(again, rows);
    }

    #[test]
    fn packed_library_holds_the_original_indicators_only() {
        let lib = builtin_library();
        assert_eq!(lib.len(), 90);
        assert!(lib.iter().all(|entry| !entry.encrypted && !entry.name.contains("五浪")));
        for (category, name) in crate::builtin_formulas::COMMON.iter().chain(crate::builtin_formulas::COMMON_TICK) {
            assert!(lib.iter().any(|entry| entry.category == *category && entry.name == *name), "{category} {name}");
        }
        assert!(install_entry_exists("趋势分析", "BOLL.XTRD"));
        assert!(!install_entry_exists("自编", "仓连.XTRD"));
    }

    #[test]
    fn groups_are_created_renamed_ordered_and_deleted() {
        let _guard = crate::storage::test_guard();
        let dir = std::env::temp_dir().join(format!("quantfalcon-formula-groups-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        crate::storage::use_dir_for_tests(dir.clone());

        assert_eq!(load_groups(), FIXED_GROUPS);
        assert_eq!(create_group(" 波段 ").unwrap(), "波段");
        assert_eq!(create_group("한국 Group").unwrap(), "한국 Group");
        assert_eq!(load_groups()[7..], ["波段", "한국 Group"]);
        assert!(create_group("波段").unwrap_err().contains("重复"));
        assert!(create_group("한국 group").unwrap_err().contains("重复"));
        assert!(create_group("").unwrap_err().contains("不能为空"));
        assert!(create_group(&"长".repeat(32)).unwrap_err().contains("31"));
        for bad in ["a/b", "..", "a:b", "a.b", "a?b"] {
            assert!(create_group(bad).unwrap_err().contains("无效字符"), "{bad}");
        }

        write_raw_entry("波段", "A.XTRD", SAMPLE.as_bytes()).unwrap();
        save_common_index(&[("波段".into(), vec!["A".into()])]).unwrap();
        assert_eq!(rename_group("波段", "趋势二").unwrap(), "趋势二");
        assert!(load_entry("趋势二", "A.XTRD").is_some());
        assert!(load_common_index().contains(&("趋势二".to_string(), vec!["A".to_string()])));
        assert!(rename_group("趋势二", "自编").unwrap_err().contains("重复"));
        assert_eq!(rename_group("自编", "别的").unwrap_err(), FIXED_GROUP_ERROR);
        assert_eq!(delete_group("趋势分析").unwrap_err(), FIXED_GROUP_ERROR);

        save_group_order(&["趋势二".into(), "没有".into(), "自编".into()]).unwrap();
        assert_eq!(load_groups()[..3], ["趋势二", "自编", "K线形态"]);
        assert_eq!(load_library()[0].category, "趋势二");

        delete_group("趋势二").unwrap();
        assert!(!load_groups().contains(&"趋势二".to_string()));
        assert!(load_entry("趋势二", "A.XTRD").is_none());
        assert!(!load_common_index().iter().any(|row| row.0 == "趋势二"));
        crate::storage::reset_for_tests();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn user_overlay_save_does_not_need_install_write() {
        let _guard = crate::storage::test_guard();
        let dir = std::env::temp_dir().join(format!("quantfalcon-formula-user-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        crate::storage::use_dir_for_tests(dir.clone());
        let saved = save_entry(&FormulaEntry {
            category: "自编".into(),
            name: "仓连".into(),
            file: "仓连.XTRD".into(),
            description: "增仓".into(),
            params: vec![],
            code: "A:CLOSE;".into(),
            version: "130112".into(),
            edit_time: "2026".into(),
            encrypted: false,
            property: 0,
        })
        .unwrap();
        assert_eq!(saved.name, "仓连");
        let loaded = load_entry("自编", "仓连.XTRD").unwrap();
        assert_eq!(loaded.code.trim(), "A:CLOSE;");
        assert!(delete_user_entry("自编", "仓连.XTRD").unwrap());
        crate::storage::reset_for_tests();
        let _ = std::fs::remove_dir_all(&dir);
    }
}
