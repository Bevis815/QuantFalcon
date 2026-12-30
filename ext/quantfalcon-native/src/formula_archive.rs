// SPDX-License-Identifier: GPL-3.0-only
//! Indicator formulas as `.XTRD` files and `.zip` packages, laid out like the original client's
//! `Formula` folder (`TYPES\<group>\<name>.XTRD`, `TYPES\Order.ini`, `TYPES\CommonIndex.ini`).
//!
//! Encrypted formulas are carried byte for byte and never decoded. A damaged, encrypted or
//! oversized package is refused before anything is written.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::Path;

use crate::formula_library as library;

const MAX_UNPACKED: u64 = 64 << 20;
const DAMAGED: &str = "压缩包已损坏，无法读取。";
const NOT_FORMULAS: &str = "不是指标文件，请确认您选择了正确的文件！";
const UTF8_NAME: u16 = 0x0800;

/// What to do with a formula that is already there with other content.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Existing {
    /// Write nothing and report the names.
    Ask,
    Keep,
    Replace,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ImportReport {
    pub written: u32,
    pub unchanged: u32,
    pub unreadable: u32,
    pub conflicts: Vec<String>,
}

fn put16(out: &mut Vec<u8>, value: u16) {
    out.extend_from_slice(&value.to_le_bytes());
}

fn put32(out: &mut Vec<u8>, value: u32) {
    out.extend_from_slice(&value.to_le_bytes());
}

fn get16(raw: &[u8], at: usize) -> Option<usize> {
    Some(u16::from_le_bytes(raw.get(at..at + 2)?.try_into().ok()?) as usize)
}

fn get32(raw: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(raw.get(at..at + 4)?.try_into().ok()?))
}

fn dos_time() -> (u16, u16) {
    use chrono::{Datelike, Timelike};
    let now = chrono::Local::now();
    let time = (now.hour() << 11) | (now.minute() << 5) | (now.second() / 2);
    let date = ((now.year().clamp(1980, 2107) as u32 - 1980) << 9) | (now.month() << 5) | now.day();
    (time as u16, date as u16)
}

fn crc32(raw: &[u8]) -> u32 {
    let mut crc = flate2::Crc::new();
    crc.update(raw);
    crc.sum()
}

fn zip(files: &[(String, Vec<u8>)]) -> Result<Vec<u8>, String> {
    let (time, date) = dos_time();
    let mut out = Vec::new();
    let mut directory = Vec::new();
    for (name, raw) in files {
        // The original client reads GBK names, so UTF-8 is used only where GBK cannot hold the name.
        let (gbk, _, unmappable) = encoding_rs::GBK.encode(name);
        let (name, flags) = if unmappable { (name.as_bytes(), UTF8_NAME) } else { (gbk.as_ref(), 0) };
        let mut encoder = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());
        encoder.write_all(raw).map_err(|err| err.to_string())?;
        let packed = encoder.finish().map_err(|err| err.to_string())?;

        let mut header = Vec::new();
        put16(&mut header, 20);
        put16(&mut header, flags);
        put16(&mut header, 8);
        put16(&mut header, time);
        put16(&mut header, date);
        put32(&mut header, crc32(raw));
        put32(&mut header, packed.len() as u32);
        put32(&mut header, raw.len() as u32);
        put16(&mut header, name.len() as u16);
        put16(&mut header, 0);

        let offset = out.len() as u32;
        put32(&mut out, 0x0403_4b50);
        out.extend_from_slice(&header);
        out.extend_from_slice(name);
        out.extend_from_slice(&packed);

        put32(&mut directory, 0x0201_4b50);
        put16(&mut directory, 20);
        directory.extend_from_slice(&header);
        directory.extend_from_slice(&[0; 10]);
        put32(&mut directory, offset);
        directory.extend_from_slice(name);
    }
    let offset = out.len() as u32;
    out.extend_from_slice(&directory);
    put32(&mut out, 0x0605_4b50);
    put32(&mut out, 0);
    put16(&mut out, files.len() as u16);
    put16(&mut out, files.len() as u16);
    put32(&mut out, directory.len() as u32);
    put32(&mut out, offset);
    put16(&mut out, 0);
    Ok(out)
}

fn unzip(raw: &[u8]) -> Result<Vec<(String, Vec<u8>)>, String> {
    let damaged = || DAMAGED.to_string();
    let end = raw.windows(4).rposition(|four| four == b"PK\x05\x06").ok_or_else(damaged)?;
    let count = get16(raw, end + 10).ok_or_else(damaged)?;
    let mut at = get32(raw, end + 16).ok_or_else(damaged)? as usize;
    let mut left = MAX_UNPACKED;
    let mut out = Vec::new();
    for _ in 0..count {
        if get32(raw, at) != Some(0x0201_4b50) {
            return Err(damaged());
        }
        let field16 = |offset: usize| get16(raw, at + offset).ok_or_else(damaged);
        let field32 = |offset: usize| get32(raw, at + offset).ok_or_else(damaged);
        let (flags, method, name_len) = (field16(8)?, field16(10)?, field16(28)?);
        let (crc, packed_len, local) = (field32(16)?, field32(20)? as usize, field32(42)? as usize);
        let name = raw.get(at + 46..at + 46 + name_len).ok_or_else(damaged)?;
        let name = library::decode_text(name);
        at += 46 + name_len + field16(30)? + field16(32)?;
        if name.ends_with(['/', '\\']) {
            continue;
        }
        if flags & 1 != 0 {
            return Err("压缩包设有密码，无法读取。".into());
        }
        let start = local + 30 + get16(raw, local + 26).ok_or_else(damaged)? + get16(raw, local + 28).ok_or_else(damaged)?;
        let packed = start.checked_add(packed_len).and_then(|stop| raw.get(start..stop)).ok_or_else(damaged)?;
        let mut data = Vec::new();
        // One byte over the limit tells a full package from one that was cut off.
        match method {
            0 => packed.take(left + 1).read_to_end(&mut data),
            8 => flate2::read::DeflateDecoder::new(packed).take(left + 1).read_to_end(&mut data),
            _ => return Err(damaged()),
        }
        .map_err(|_| damaged())?;
        left = left.checked_sub(data.len() as u64).ok_or_else(|| "压缩包内容过大，无法读取。".to_string())?;
        if crc32(&data) != crc {
            return Err(damaged());
        }
        out.push((name, data));
    }
    Ok(out)
}

/// Plain formulas have a `<CODE>` section; encrypted ones start with a fixed mark.
fn is_formula(file: &str, raw: &[u8]) -> bool {
    raw.starts_with(b"Jm8\0") || !library::parse_xtrd("", file, raw).encrypted
}

fn same_formula(a: &[u8], b: &[u8]) -> bool {
    let plain = |raw: &[u8]| library::decode_text(raw).replace('\r', "").trim_end().to_owned();
    a == b || plain(a) == plain(b)
}

fn valid_file(file: &str) -> bool {
    library::safe_component(file)
        && file.to_ascii_lowercase().ends_with(".xtrd")
        && !file.contains([':', '*', '?', '<', '>', '|', '"'])
        && !file.contains(char::is_control)
}

#[derive(Default)]
struct Package {
    formulas: Vec<(String, String, Vec<u8>)>,
    groups: Vec<String>,
    orders: HashMap<String, Vec<String>>,
    common: Option<Vec<(String, Vec<String>)>>,
    unreadable: u32,
}

/// Sorts a package's files. Those in no folder go to `category`.
fn read_package(category: &str, files: Vec<(String, Vec<u8>)>) -> Package {
    let is_types = |part: &str| part.trim_matches(['[', ']']).eq_ignore_ascii_case("TYPES");
    let mut package = Package::default();
    for (path, raw) in files {
        let parts: Vec<&str> = path.split(['/', '\\']).filter(|part| !part.is_empty()).collect();
        let Some((file, folders)) = parts.split_last() else { continue };
        let folder = match folders.iter().rposition(|part| is_types(part)) {
            Some(at) => folders.get(at + 1),
            None => folders.last(),
        };
        let folder = folder.map(|name| library::check_group_name(name));
        if file.eq_ignore_ascii_case("Order.ini") {
            let items = library::order_items(&library::decode_text(&raw));
            match folder {
                None => package.groups = items,
                Some(Ok(group)) => {
                    package.orders.insert(group, items);
                }
                Some(Err(_)) => {}
            }
        } else if file.eq_ignore_ascii_case("CommonIndex.ini") {
            package.common = Some(library::parse_common_index(&library::decode_text(&raw)));
        } else if file.to_ascii_lowercase().ends_with(".xtrd") {
            let group = folder.unwrap_or_else(|| Ok(category.to_owned()));
            match group {
                Ok(group) if valid_file(file) && is_formula(file, &raw) => package.formulas.push((group, (*file).to_owned(), raw)),
                _ => package.unreadable += 1,
            }
        }
    }
    package
}

/// Imports a `.XTRD` file into `category`, or a `.zip` into the groups it names. `restore` also takes
/// over the package's group order and common indicators, after a copy of the present formulas.
pub fn import(category: &str, name: &str, raw: &[u8], existing: Existing, restore: bool) -> Result<ImportReport, String> {
    let category = library::check_group_name(category)?;
    let files = if raw.starts_with(b"PK") {
        unzip(raw)?
    } else if restore {
        return Err(NOT_FORMULAS.into());
    } else {
        vec![(name.to_owned(), raw.to_vec())]
    };
    let package = read_package(&category, files);
    if package.formulas.is_empty() {
        return Err(NOT_FORMULAS.into());
    }

    let mut report = ImportReport { unreadable: package.unreadable, ..Default::default() };
    let mut pending = Vec::new();
    for (group, file, raw) in &package.formulas {
        match library::raw_entry(group, file) {
            Some(old) if same_formula(&old, raw) => report.unchanged += 1,
            Some(_) => {
                report.conflicts.push(format!("{group}\\{file}"));
                if existing == Existing::Replace {
                    pending.push((group, file, raw));
                }
            }
            None => pending.push((group, file, raw)),
        }
    }
    if existing == Existing::Ask && !report.conflicts.is_empty() {
        return Ok(report);
    }

    let root = library::user_types_dir().ok_or_else(|| "没有可写的本地公式目录".to_string())?;
    if restore && root.is_dir() {
        library::backup_user_formulas()?;
    }
    let before = library::load_groups();
    for (group, file, raw) in pending {
        library::write_raw_entry(group, file, raw)?;
        report.written += 1;
    }
    for (group, items) in &package.orders {
        let dir = root.join(group);
        if !before.contains(group) && dir.is_dir() {
            library::write_order(&dir, items)?;
        }
    }
    if restore {
        for group in &package.groups {
            if let Ok(group) = library::check_group_name(group) {
                if !library::load_groups().contains(&group) {
                    library::create_group(&group)?;
                }
            }
        }
        library::save_group_order(&package.groups)?;
        if let Some(rows) = &package.common {
            library::save_common_index(rows)?;
        }
    }
    Ok(report)
}

fn packed_formulas(wanted: impl Fn(&library::FormulaEntry) -> bool) -> Vec<(String, Vec<u8>)> {
    library::load_library()
        .iter()
        .filter(|entry| wanted(entry))
        .filter_map(|entry| Some((format!("TYPES/{}/{}", entry.category, entry.file), library::raw_entry(&entry.category, &entry.file)?)))
        .collect()
}

/// Packs one formula, or with an empty `file` the whole group.
pub fn export(category: &str, file: &str, dest: &Path) -> Result<u32, String> {
    let files = packed_formulas(|entry| entry.category == category && (file.is_empty() || entry.file == file));
    if files.is_empty() {
        return Err("请选择要导出的指标！".into());
    }
    std::fs::write(dest, zip(&files)?).map_err(|err| err.to_string())?;
    Ok(files.len() as u32)
}

/// Packs every group, its formulas, the group order and the common indicators.
pub fn backup(dest: &Path) -> Result<u32, String> {
    let groups = library::load_groups();
    let entries = library::load_library();
    let mut files = vec![
        ("TYPES/Order.ini".to_string(), library::encode_gbk(&library::order_text(&groups))),
        (
            "TYPES/CommonIndex.ini".to_string(),
            library::encode_gbk(&library::format_common_index(&library::load_common_index())),
        ),
    ];
    for group in &groups {
        let names: Vec<String> = entries.iter().filter(|entry| entry.category == *group).map(|entry| entry.file.clone()).collect();
        files.push((format!("TYPES/{group}/Order.ini"), library::encode_gbk(&library::order_text(&names))));
    }
    let formulas = packed_formulas(|_| true);
    let count = formulas.len() as u32;
    files.extend(formulas);
    std::fs::write(dest, zip(&files)?).map_err(|err| err.to_string())?;
    Ok(count)
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLAIN: &[u8] = b"<CODE>\r\nA:CLOSE;\r\n</CODE>\r\n";
    const OTHER: &[u8] = b"<CODE>\r\nA:OPEN;\r\n</CODE>\r\n";
    const SEALED: &[u8] = b"Jm8\0\0\0\0\0Anti-Dec\xff\xfe\x01";

    fn in_dir(name: &str, run: impl FnOnce(&Path)) {
        let _guard = crate::storage::test_guard();
        let dir = std::env::temp_dir().join(format!("quantfalcon-archive-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        crate::storage::use_dir_for_tests(dir.clone());
        run(&dir);
        crate::storage::reset_for_tests();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn zip_round_trip_keeps_names_and_bytes() {
        let files = vec![
            ("TYPES/自编/仓连.XTRD".to_string(), PLAIN.to_vec()),
            ("TYPES/한국/A.XTRD".to_string(), SEALED.to_vec()),
            ("empty.txt".to_string(), Vec::new()),
        ];
        let raw = zip(&files).unwrap();
        assert_eq!(unzip(&raw).unwrap(), files);
        assert_eq!(unzip(&raw[..raw.len() / 2]).unwrap_err(), DAMAGED);
        let mut broken = raw.clone();
        // Inside the first file's packed data, behind its 30 byte header and GBK name.
        broken[30 + 20 + 4] ^= 0xff;
        assert!(unzip(&broken).is_err());
    }

    #[test]
    fn a_single_formula_goes_to_the_chosen_group_and_asks_before_replacing() {
        in_dir("single", |_| {
            let first = import("自编", "A.XTRD", PLAIN, Existing::Ask, false).unwrap();
            assert_eq!((first.written, first.conflicts.len()), (1, 0));
            assert_eq!(import("自编", "A.XTRD", PLAIN, Existing::Ask, false).unwrap().unchanged, 1);

            let asked = import("自编", "A.XTRD", OTHER, Existing::Ask, false).unwrap();
            assert_eq!((asked.written, asked.conflicts), (0, vec!["自编\\A.XTRD".to_string()]));
            assert_eq!(library::raw_entry("自编", "A.XTRD").unwrap(), PLAIN);
            assert_eq!(import("自编", "A.XTRD", OTHER, Existing::Keep, false).unwrap().written, 0);
            assert_eq!(import("自编", "A.XTRD", OTHER, Existing::Replace, false).unwrap().written, 1);
            assert_eq!(library::raw_entry("自编", "A.XTRD").unwrap(), OTHER);

            assert_eq!(import("自编", "A.XTRD", b"junk", Existing::Ask, false).unwrap_err(), NOT_FORMULAS);
            assert_eq!(import("自编", "a.txt", PLAIN, Existing::Ask, false).unwrap_err(), NOT_FORMULAS);
        });
    }

    #[test]
    fn package_paths_cannot_leave_the_library() {
        in_dir("paths", |dir| {
            let raw = zip(&[
                ("../../evil.XTRD".to_string(), PLAIN.to_vec()),
                ("TYPES\\C:\\evil.XTRD".to_string(), PLAIN.to_vec()),
                ("TYPES/好/C:evil.XTRD".to_string(), PLAIN.to_vec()),
                ("flat.XTRD".to_string(), PLAIN.to_vec()),
                ("[TYPES]/好/B.XTRD".to_string(), PLAIN.to_vec()),
            ])
            .unwrap();
            let report = import("自编", "x.zip", &raw, Existing::Ask, false).unwrap();
            assert_eq!((report.written, report.unreadable), (2, 3));
            assert!(library::raw_entry("自编", "flat.XTRD").is_some());
            assert!(library::raw_entry("好", "B.XTRD").is_some());
            assert!(!dir.join("evil.XTRD").exists() && !dir.join("Formula").join("evil.XTRD").exists());
        });
    }

    #[test]
    fn backup_restores_groups_order_common_and_encrypted_formulas() {
        in_dir("backup", |dir| {
            library::create_group("空组").unwrap();
            library::create_group("波段").unwrap();
            library::write_raw_entry("波段", "B.XTRD", PLAIN).unwrap();
            library::write_raw_entry("波段", "A.XTRD", SEALED).unwrap();
            library::save_group_order(&["波段".into()]).unwrap();
            library::save_common_index(&[("波段".into(), vec!["B".into()])]).unwrap();
            let groups = library::load_groups();
            let dest = dir.join("backup.zip");
            assert_eq!(backup(&dest).unwrap(), 92);
            let raw = std::fs::read(&dest).unwrap();

            std::fs::remove_dir_all(dir.join("Formula")).unwrap();
            let report = import("自编", "backup.zip", &raw, Existing::Ask, true).unwrap();
            // The packed formulas are the program's own, so only the user's two are written.
            assert_eq!((report.written, report.unchanged, report.conflicts.len()), (2, 90, 0));
            assert_eq!(library::load_groups(), groups);
            assert_eq!(library::raw_entry("波段", "A.XTRD").unwrap(), SEALED);
            let files: Vec<String> =
                library::load_library().into_iter().filter(|entry| entry.category == "波段").map(|entry| entry.file).collect();
            assert_eq!(files, ["B.XTRD", "A.XTRD"]);
            assert!(library::load_common_index().contains(&("波段".to_string(), vec!["B".to_string()])));
            assert_eq!(import("自编", "a.XTRD", PLAIN, Existing::Ask, true).unwrap_err(), NOT_FORMULAS);
        });
    }

    #[test]
    fn export_packs_one_formula_or_the_group() {
        in_dir("export", |dir| {
            library::create_group("波段").unwrap();
            let dest = dir.join("out.zip");
            assert!(export("波段", "", &dest).is_err());
            library::write_raw_entry("波段", "A.XTRD", PLAIN).unwrap();
            library::write_raw_entry("波段", "B.XTRD", SEALED).unwrap();
            assert_eq!(export("波段", "A.XTRD", &dest).unwrap(), 1);
            assert_eq!(export("波段", "", &dest).unwrap(), 2);
            let names: Vec<String> = unzip(&std::fs::read(&dest).unwrap()).unwrap().into_iter().map(|file| file.0).collect();
            assert_eq!(names, ["TYPES/波段/A.XTRD", "TYPES/波段/B.XTRD"]);
        });
    }
}
