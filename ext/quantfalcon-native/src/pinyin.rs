
use std::path::PathBuf;
use std::sync::LazyLock;

use encoding_rs::GBK;

use crate::pinyin_data::{INITIALS, RANGE_START};

/// Polyphone corrections shipped with QuantFalcon, used when `sys/mulpy.ini` is unreadable.
const BUILTIN_MULPY: &[(&str, &str, &str)] = &[
    ("银行", "yx", "yh"),
    ("央行", "yx", "yh"),
    ("重庆", "zq", "cq"),
    ("西藏", "xc", "xz"),
    ("藏格", "cg", "zg"),
    ("商行", "sx", "sh"),
    ("太行", "tx", "th"),
    ("成长", "cc", "cz"),
    ("空调", "kd", "kt"),
    ("东阿阿胶", "daaj", "deej"),
    ("会稽山", "hjs", "kjs"),
    ("张家港行", "zjgx", "zjgh"),
    ("浙江广厦", "zjgx", "zjgs"),
    ("奇正藏药", "qzcy", "qzzy"),
    ("调价", "dj", "tj"),
    ("大参林", "dcl", "dsl"),
    ("华致酒行", "hzjx", "hzjh"),
    ("行业", "xy", "hy"),
    ("大参转债", "dczz", "dszz"),
];

pub struct MulpyRule {
    pub word: String,
    pub wrong: String,
    pub right: String,
}

pub fn is_cjk(ch: char) -> bool {
    ('\u{4e00}'..='\u{9fff}').contains(&ch)
}

pub fn initial(ch: char) -> Option<char> {
    let offset = (ch as u32).checked_sub(RANGE_START)? as usize;
    let value = *INITIALS.as_bytes().get(offset)?;
    (value != b'.').then(|| value as char)
}

/// `true` for names made only of Hanzi: 招商银行, 贵州茅台. `阿里巴巴-W` and `20号胶` are not.
pub fn is_pure_cjk(name: &str) -> bool {
    !name.is_empty() && name.chars().all(is_cjk)
}

pub fn cjk_count(name: &str) -> usize {
    name.chars().filter(|ch| is_cjk(*ch)).count()
}

/// Uppercase initials without the polyphone corrections.
pub fn raw_initials(name: &str) -> String {
    let mut out = String::new();
    for ch in name.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_uppercase());
        } else if let Some(letter) = initial(ch) {
            out.push(letter.to_ascii_uppercase());
        }
    }
    out
}

fn sys_dir() -> PathBuf {
    if let Ok(path) = std::env::var(crate::local_values::ENV_SYS_DIR) {
        return PathBuf::from(path);
    }
    PathBuf::from(crate::local_values::path_sys())
}

fn parse_mulpy(text: &str) -> Vec<MulpyRule> {
    let mut out = Vec::new();
    for raw in text.lines() {
        let Some((_, rest)) = raw.split_once('=') else {
            continue;
        };
        let value = rest.trim().trim_matches('"');
        let mut parts = value.split(':');
        let (Some(word), Some(wrong), Some(right)) = (parts.next(), parts.next(), parts.next()) else {
            continue;
        };
        if word.is_empty() || wrong.is_empty() || right.is_empty() {
            continue;
        }
        out.push(MulpyRule {
            word: word.to_owned(),
            wrong: wrong.to_ascii_uppercase(),
            right: right.to_ascii_uppercase(),
        });
    }
    out
}

fn mulpy_rules() -> &'static Vec<MulpyRule> {
    static RULES: LazyLock<Vec<MulpyRule>> = LazyLock::new(|| {
        let bytes = std::fs::read(sys_dir().join("mulpy.ini")).unwrap_or_default();
        let (text, _, _) = GBK.decode(&bytes);
        let parsed = parse_mulpy(&text);
        if parsed.is_empty() {
            BUILTIN_MULPY
                .iter()
                .map(|(word, wrong, right)| MulpyRule {
                    word: (*word).to_owned(),
                    wrong: (*wrong).to_owned(),
                    right: (*right).to_owned(),
                })
                .collect()
        } else {
            parsed
        }
    });
    &RULES
}

/// Pinyin initials with `mulpy.ini` polyphone fixes applied (招商银行 → ZSYH).
pub fn pinyin_code(name: &str) -> String {
    let mut code = raw_initials(name);
    for rule in mulpy_rules() {
        let mut from = 0;
        while let Some(found) = name[from..].find(rule.word.as_str()) {
            let at = from + found;
            let start = raw_initials(&name[..at]).len();
            let end = start + rule.wrong.len();
            if code.len() >= end && code.is_char_boundary(start) && code.is_char_boundary(end) && code[start..end] == rule.wrong {
                code.replace_range(start..end, &rule.right);
            }
            from = at + rule.word.len();
        }
    }
    code
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn product_names_become_the_codes_the_original_lists() {
        assert_eq!(pinyin_code("焦炭加权"), "JTJQ");
        assert_eq!(pinyin_code("焦炭主连"), "JTZL");
        assert_eq!(pinyin_code("焦炭2701"), "JT2701");
        assert_eq!(pinyin_code("沪银加权"), "HYJQ");
        assert_eq!(pinyin_code("螺纹钢2701"), "LWG2701");
        assert_eq!(pinyin_code("早籼稻加权"), "ZXDJQ");
        assert_eq!(pinyin_code("纯碱2701"), "CJ2701");
        assert_eq!(pinyin_code("20号胶2701"), "20HJ2701");
        assert_eq!(pinyin_code("BR橡胶2701"), "BRXJ2701");
        assert_eq!(pinyin_code("50股指当月"), "50GZDY");
        assert_eq!(pinyin_code("二年债下季"), "ENZXJ");
        assert_eq!(pinyin_code("碳酸锂2701"), "TSL2701");
    }

    #[cfg(quantfalcon_local_settings)]
    #[test]
    fn polyphone_words_follow_mulpy_ini() {
        assert_eq!(pinyin_code("招商银行"), "ZSYH");
        assert_eq!(pinyin_code("平安银行"), "PAYH");
        assert_eq!(pinyin_code("重庆啤酒"), "CQPJ");
        assert_eq!(pinyin_code("沪公司债"), "HGSZ");
        assert!(is_pure_cjk("贵州茅台"));
        assert!(!is_pure_cjk("阿里巴巴-W"));
        assert_eq!(cjk_count("阿里巴巴-W"), 4);
    }
}
