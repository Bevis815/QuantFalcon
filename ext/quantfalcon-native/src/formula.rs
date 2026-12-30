// SPDX-License-Identifier: GPL-3.0-only
//! Mai language subset. Assignment is `:=` or `:`. Execution reads local bars only.
//! Live quote fields, settlement and average price stay refused.

use crate::code_table;
use crate::error::CoreError;
use crate::formula_ext;
use crate::indicator;
use crate::kline::{Bar, Period};

#[derive(Debug, Clone, PartialEq)]
pub enum Token {
    Ident(String),
    Number(f64),
    Text(String),
    Assign,
    Colon,
    Plus,
    Minus,
    Star,
    Slash,
    LParen,
    RParen,
    Comma,
    Semi,
    Gt,
    Lt,
    Ge,
    Le,
    Ne,
    Eq,
}

#[derive(Debug, Clone)]
enum Expr {
    Number(f64),
    Text(String),
    Series(String),
    Unary(Box<Expr>),
    Binary(char, Box<Expr>, Box<Expr>),
    Compare(Token, Box<Expr>, Box<Expr>),
    And(Box<Expr>, Box<Expr>),
    Or(Box<Expr>, Box<Expr>),
    Not(Box<Expr>),
    Call(String, Vec<Expr>),
}

impl Expr {
    fn series_name(&self) -> Option<&str> {
        match self {
            Expr::Series(name) => Some(name),
            _ => None,
        }
    }
}

#[derive(Debug, Clone)]
struct Statement {
    name: Option<String>,
    /// `:=` is an intermediate variable. `:` is a chart output.
    assign: bool,
    expr: Expr,
    styles: Vec<String>,
}

/// One named formula line. Warmup values are absent.
#[derive(Debug, Clone, PartialEq)]
pub struct FormulaLine {
    pub name: String,
    pub values: Vec<Option<f64>>,
    pub texts: Vec<Option<String>>,
    pub color: String,
    pub style: String,
    pub width: u32,
    pub nodraw: bool,
    /// `:` chart output. `:=` intermediates stay false.
    pub output: bool,
    /// `STICKLINE` / `FILLRGN` lower end. Empty when the line is not a stick.
    pub stick_from: Vec<Option<f64>>,
    /// `STICKLINE` / `FILLRGN` upper end. Empty when the line is not a stick.
    pub stick_to: Vec<Option<f64>>,
    /// Per-bar colors for `DRAWCOLORLINE`. Empty when the line uses one color.
    pub colors: Vec<String>,
    /// `DRAWLINE` segments as `(x1, y1, x2, y2)`.
    pub segments: Vec<(usize, f64, usize, f64)>,
}

fn ident_start(c: char) -> bool {
    c.is_ascii_alphabetic() || c == '_' || ('\u{4e00}'..='\u{9fff}').contains(&c)
}

fn ident_continue(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_' || ('\u{4e00}'..='\u{9fff}').contains(&c)
}

pub fn tokenize(source: &str) -> Result<Vec<Token>, CoreError> {
    let chars: Vec<char> = source.chars().collect();
    let mut i = 0;
    let mut tokens = Vec::new();
    while i < chars.len() {
        let c = chars[i];
        if c.is_whitespace() {
            i += 1;
            continue;
        }
        if c == '/' && i + 1 < chars.len() && chars[i + 1] == '/' {
            i += 2;
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
            }
            continue;
        }
        if c == '/' && i + 1 < chars.len() && chars[i + 1] == '*' {
            i += 2;
            while i + 1 < chars.len() && !(chars[i] == '*' && chars[i + 1] == '/') {
                i += 1;
            }
            if i + 1 >= chars.len() {
                return Err(CoreError::invalid("formula", "注释没有结束"));
            }
            i += 2;
            continue;
        }
        if c == '\'' || c == '"' {
            let quote = c;
            i += 1;
            let start = i;
            while i < chars.len() && chars[i] != quote {
                i += 1;
            }
            if i >= chars.len() {
                return Err(CoreError::invalid("formula", "字符串没有结束"));
            }
            tokens.push(Token::Text(chars[start..i].iter().collect()));
            i += 1;
            continue;
        }
        if c == '&' && i + 1 < chars.len() && chars[i + 1] == '&' {
            tokens.push(Token::Ident("AND".into()));
            i += 2;
            continue;
        }
        if c == '|' && i + 1 < chars.len() && chars[i + 1] == '|' {
            tokens.push(Token::Ident("OR".into()));
            i += 2;
            continue;
        }
        if ident_start(c) {
            let start = i;
            i += 1;
            while i < chars.len() && ident_continue(chars[i]) {
                i += 1;
            }
            tokens.push(Token::Ident(chars[start..i].iter().collect()));
            continue;
        }
        if c.is_ascii_digit() || (c == '.' && i + 1 < chars.len() && chars[i + 1].is_ascii_digit()) {
            let start = i;
            i += 1;
            while i < chars.len() && (chars[i].is_ascii_digit() || chars[i] == '.') {
                i += 1;
            }
            let text: String = chars[start..i].iter().collect();
            let value = text.parse::<f64>().map_err(|_| {
                CoreError::invalid("formula", format!("invalid number {text}"))
            })?;
            tokens.push(Token::Number(value));
            continue;
        }
        if c == ':' && i + 1 < chars.len() && chars[i + 1] == '=' {
            tokens.push(Token::Assign);
            i += 2;
            continue;
        }
        if c == ':' {
            tokens.push(Token::Colon);
            i += 1;
            continue;
        }
        if c == '>' && i + 1 < chars.len() && chars[i + 1] == '=' {
            tokens.push(Token::Ge);
            i += 2;
            continue;
        }
        if c == '<' && i + 1 < chars.len() && chars[i + 1] == '=' {
            tokens.push(Token::Le);
            i += 2;
            continue;
        }
        if c == '<' && i + 1 < chars.len() && chars[i + 1] == '>' {
            tokens.push(Token::Ne);
            i += 2;
            continue;
        }
        let token = match c {
            '+' => Token::Plus,
            '-' => Token::Minus,
            '*' => Token::Star,
            '/' => Token::Slash,
            '(' => Token::LParen,
            ')' => Token::RParen,
            ',' => Token::Comma,
            ';' => Token::Semi,
            '>' => Token::Gt,
            '<' => Token::Lt,
            '=' => Token::Eq,
            other => {
                return Err(CoreError::invalid(
                    "formula",
                    format!("unsupported character {other}"),
                ));
            }
        };
        tokens.push(token);
        i += 1;
    }
    Ok(tokens)
}

/// Parses and evaluates a formula against already loaded local bars.
pub fn execute_on_bars(source: &str, bars: &[Bar]) -> Result<Vec<FormulaLine>, CoreError> {
    execute_on_bars_period(source, bars, Period::Day, "")
}

pub fn execute_on_bars_period(
    source: &str,
    bars: &[Bar],
    period: Period,
    symbol: &str,
) -> Result<Vec<FormulaLine>, CoreError> {
    execute_on_bars_params(source, bars, period, symbol, &[])
}

/// Binds `.XTRD` parameter defaults before the formula body runs.
pub fn execute_on_bars_params(
    source: &str,
    bars: &[Bar],
    period: Period,
    symbol: &str,
    params: &[(String, f64)],
) -> Result<Vec<FormulaLine>, CoreError> {
    execute_inner(source, bars, period, symbol, params, Vec::new())
}

/// Runs a formula on ticks together with the five-level book of each tick.
pub fn execute_on_ticks(
    source: &str,
    bars: &[Bar],
    symbol: &str,
    params: &[(String, f64)],
    books: Vec<Option<crate::tick_book::Book>>,
) -> Result<Vec<FormulaLine>, CoreError> {
    execute_inner(source, bars, Period::Tick, symbol, params, books)
}

fn execute_inner(
    source: &str,
    bars: &[Bar],
    period: Period,
    symbol: &str,
    params: &[(String, f64)],
    books: Vec<Option<crate::tick_book::Book>>,
) -> Result<Vec<FormulaLine>, CoreError> {
    if bars.is_empty() {
        return Err(CoreError::not_connected(
            "formula",
            "公式执行需要已读取的本地K线。",
        ));
    }
    let tokens = tokenize(source)?;
    let statements = parse(&tokens)?;
    if statements.is_empty() {
        return Err(CoreError::invalid("formula", "公式为空"));
    }
    let mut env = SeriesEnv::from_bars(bars, period, symbol);
    env.books = books;
    for (name, value) in params {
        let series = vec![Some(*value); env.len];
        env.vars.insert(name.to_ascii_uppercase(), series.clone());
        env.vars.insert(name.clone(), series);
    }
    let mut lines = Vec::new();
    for statement in statements {
        let stick = stick_output(&statement.expr, &env)?;
        let values = if let Some((from, to, _)) = &stick {
            from.iter()
                .zip(to)
                .map(|(from, to)| match (from, to) {
                    (Some(from), Some(to)) => Some(from.max(*to)),
                    _ => None,
                })
                .collect()
        } else {
            eval(&statement.expr, &env)?
        };
        let mut texts = drawing_texts(&statement.expr, &values, &env)?;
        let mut values = values;
        if let Some(icon_style) = statement.styles.iter().find(|style| {
            style.starts_with("ICON(") || style.starts_with("DRAWICON(")
        }) {
            let icon = icon_style
                .rsplit_once(',')
                .map(|(_, icon)| icon.trim_end_matches(')').trim().trim_matches('\'').to_string())
                .unwrap_or_else(|| "ICO1".into());
            let icon = if !icon.is_empty() && icon.chars().all(|c| c.is_ascii_digit()) {
                format!("ICO{icon}")
            } else if icon.to_ascii_uppercase().starts_with("ICO") {
                icon.to_ascii_uppercase()
            } else {
                icon
            };
            let kind = icon_style
                .split('(')
                .nth(1)
                .and_then(|rest| rest.split(',').next())
                .and_then(|value| value.trim().parse::<f64>().ok())
                .unwrap_or(0.0);
            texts = values
                .iter()
                .map(|value| match value {
                    Some(flag) if *flag != 0.0 => Some(icon.clone()),
                    _ => None,
                })
                .collect();
            values = values
                .iter()
                .zip(env.bars.iter())
                .map(|(flag, bar)| match flag {
                    Some(flag) if *flag != 0.0 => Some(if kind == 1.0 { bar.high } else { bar.low }),
                    _ => None,
                })
                .collect();
        }
        let name = statement.name.clone().unwrap_or_else(|| "输出".into());
        env.vars.insert(name.clone(), values.clone());
        let mut drawn = line_style(&statement.styles);
        if statement.assign {
            drawn.nodraw = true;
        }
        if let Expr::Call(func, _) = &statement.expr {
            let upper = func.to_ascii_uppercase();
            if matches!(
                upper.as_str(),
                "DRAWTEXT"
                    | "DRAWLASTBARTEXT"
                    | "KTEXT"
                    | "WORD"
                    | "DRAWICON"
                    | "DRAWLASTBARICON"
                    | "ICON"
                    | "DRAWNUMBER"
                    | "DRAWNUMBER1"
                    | "DRAWLASTBARNUMBER"
                    |                 "DRAWSHIFTNUMBER"
            ) {
                drawn.nodraw = true;
            }
        }
        if statement.styles.iter().any(|style| {
            style.starts_with("ICON(") || style.starts_with("DRAWICON(") || style.starts_with("WORD(")
        }) {
            drawn.nodraw = true;
        }
        // `条件,SOUND('A')`: the chart plays the sound when the condition holds on the last bar.
        if let Some(sound) = statement.styles.iter().find_map(|style| {
            style.strip_prefix("SOUND(").or_else(|| style.strip_prefix("PLAYSOUND("))
        }) {
            drawn.style = format!("SOUND:{}", sound.trim_end_matches(')').trim_matches('\''));
            drawn.nodraw = true;
        }
        if drawn.style.is_empty() {
            if let Expr::Call(func, _) = &statement.expr {
                if func.eq_ignore_ascii_case("CJLVOL") {
                    drawn.style = "CJLVOL".into();
                }
            }
        }
        if statement
            .expr
            .series_name()
            .is_some_and(|name| name.eq_ignore_ascii_case("TOWER"))
            && drawn.style.is_empty()
        {
            drawn.style = "TOWER".into();
            drawn.nodraw = true;
        }
        let (stick_from, stick_to) = if let Some((from, to, color)) = stick {
            if drawn.color.is_empty() {
                drawn.color = color;
            }
            if drawn.style.is_empty() {
                drawn.style = "STICKLINE".into();
            }
            (from, to)
        } else {
            (Vec::new(), Vec::new())
        };
        let mut stick_from = stick_from;
        if let Expr::Call(func, args) = &statement.expr {
            let upper = func.to_ascii_uppercase();
            if matches!(
                upper.as_str(),
                "DRAWLINE" | "DRAWLINE1" | "DRAWLINE3" | "DRAWLASTBARLINE"
            ) {
                drawn.style = "DRAWLINE".into();
                drawn.nodraw = true;
            } else if matches!(upper.as_str(), "DRAWSL" | "DRAWSL1") {
                drawn.style = "DRAWSL".into();
                drawn.nodraw = true;
            } else if upper == "DRAWCOLORKLINE" {
                drawn.style = "DRAWCOLORKLINE".into();
                drawn.nodraw = true;
            } else if drawn.style.is_empty() && upper == "DRAWCOLORLINE" {
                drawn.style = "DRAWCOLORLINE".into();
            } else if drawn.style.is_empty() && matches!(upper.as_str(), "VERTLINE" | "VERTLINE1") {
                drawn.style = "VERTLINE".into();
            }
            if upper == "DRAWCOLORKLINE" && args.len() >= 3 {
                stick_from = eval(&args[2], &env)?;
            }
        }
        let mut colors = drawing_colors(&statement.expr, &env)?;
        let segments = drawing_segments(&statement.expr, &env)?;
        if let Expr::Call(func, args) = &statement.expr {
            let upper = func.to_ascii_uppercase();
            if drawn.color.is_empty() && upper == "DRAWLINE" {
                if let Some(color) = args.get(4) {
                    drawn.color = color_arg(color);
                }
            }
            if drawn.color.is_empty() && upper == "DRAWSL" {
                if let Some(color) = args.get(5) {
                    drawn.color = color_arg(color);
                }
            }
            if upper == "DRAWCOLORKLINE" {
                if let Some(color) = args.get(1) {
                    drawn.color = color_arg(color);
                }
                let paint = drawn.color.clone();
                colors = values
                    .iter()
                    .map(|flag| {
                        if flag_on(*flag) {
                            paint.clone()
                        } else {
                            String::new()
                        }
                    })
                    .collect();
            }
        }
        lines.push(FormulaLine {
            name: name.clone(),
            values,
            texts,
            color: drawn.color.clone(),
            style: drawn.style,
            width: drawn.width,
            nodraw: drawn.nodraw,
            output: !statement.assign,
            stick_from,
            stick_to,
            colors,
            segments,
        });
        if name == "REFLINE" {
            for style in &statement.styles {
                let Some(level) = style
                    .strip_prefix("REFLINELEVEL(")
                    .and_then(|rest| rest.strip_suffix(')'))
                    .and_then(|value| value.parse::<f64>().ok())
                else {
                    continue;
                };
                lines.push(FormulaLine {
                    name: format!("REFLINE{level}"),
                    values: vec![Some(level); env.len],
                    texts: vec![None; env.len],
                    color: drawn.color.clone(),
                    style: String::new(),
                    width: 1,
                    nodraw: false,
                    output: true,
                    stick_from: Vec::new(),
                    stick_to: Vec::new(),
                    colors: Vec::new(),
                    segments: Vec::new(),
                });
            }
        }
    }
    Ok(lines)
}

/// Syntax check used by 麦语言公式编辑器. Does not need bars.
pub fn check_syntax(source: &str) -> Result<u32, CoreError> {
    let tokens = tokenize(source)?;
    let statements = parse(&tokens)?;
    if statements.is_empty() {
        return Err(CoreError::invalid("formula", "公式为空"));
    }
    Ok(statements.len() as u32)
}

/// Formula execution without bars stays closed. Tokenizing still runs first.
pub fn execute(source: &str) -> Result<(), CoreError> {
    tokenize(source)?;
    Err(CoreError::not_connected(
        "formula",
        "公式执行需要已读取的本地K线。",
    ))
}

pub(crate) struct SeriesEnv {
    pub(crate) len: usize,
    close: Vec<f64>,
    open: Vec<f64>,
    high: Vec<f64>,
    low: Vec<f64>,
    volume: Vec<f64>,
    open_interest: Vec<f64>,
    pub(crate) time_unix: Vec<i64>,
    pub(crate) period: Period,
    pub(crate) symbol: String,
    pub(crate) bars: Vec<Bar>,
    vars: std::collections::HashMap<String, Vec<Option<f64>>>,
    books: Vec<Option<crate::tick_book::Book>>,
}

impl SeriesEnv {
    fn from_bars(bars: &[Bar], period: Period, symbol: &str) -> Self {
        Self {
            len: bars.len(),
            close: bars.iter().map(|bar| bar.close).collect(),
            open: bars.iter().map(|bar| bar.open).collect(),
            high: bars.iter().map(|bar| bar.high).collect(),
            low: bars.iter().map(|bar| bar.low).collect(),
            volume: bars.iter().map(|bar| bar.volume).collect(),
            open_interest: bars.iter().map(|bar| bar.open_interest).collect(),
            time_unix: bars.iter().map(|bar| bar.time_unix).collect(),
            period,
            symbol: symbol.to_ascii_uppercase(),
            bars: bars.to_vec(),
            vars: std::collections::HashMap::new(),
            books: Vec::new(),
        }
    }

    fn named(&self, name: &str) -> Result<Option<Vec<Option<f64>>>, CoreError> {
        let upper = name.to_ascii_uppercase();
        let raw = match upper.as_str() {
            "CLOSE" | "C" => Some(&self.close),
            "OPEN" | "O" => Some(&self.open),
            "HIGH" | "H" => Some(&self.high),
            "LOW" | "L" => Some(&self.low),
            "VOL" | "V" | "VOLUME" => Some(&self.volume),
            "OPI" | "CCL" => Some(&self.open_interest),
            "TOWER" => Some(&self.close),
            "SETTLE" | "AVPRICE" | "SCALE" => {
                return Err(formula_ext::refuse(
                    "SETTLE、AVPRICE、SCALE 没有稳定的本地字段，保持拒绝",
                ));
            }
            _ => None,
        };
        if let Some(values) = raw {
            return Ok(Some(values.iter().copied().map(Some).collect()));
        }
        if let Some(values) = self.builtin_series(&upper)? {
            return Ok(Some(values));
        }
        Ok(self
            .vars
            .get(&upper)
            .cloned()
            .or_else(|| self.vars.get(name).cloned()))
    }

    fn builtin_series(&self, name: &str) -> Result<Option<Vec<Option<f64>>>, CoreError> {
        let day_or_above = matches!(self.period, Period::Day | Period::Week | Period::Month);
        let values = match name {
            "BARPOS" => (1..=self.len).map(|index| Some(index as f64)).collect(),
            "DATACOUNT" => vec![Some(self.len as f64); self.len],
            "ISUP" => self
                .close
                .iter()
                .zip(&self.open)
                .map(|(close, open)| Some(if close > open { 1.0 } else { 0.0 }))
                .collect(),
            "ISDOWN" => self
                .close
                .iter()
                .zip(&self.open)
                .map(|(close, open)| Some(if close < open { 1.0 } else { 0.0 }))
                .collect(),
            "ISEQUAL" => self
                .close
                .iter()
                .zip(&self.open)
                .map(|(close, open)| Some(if close == open { 1.0 } else { 0.0 }))
                .collect(),
            "ISLASTBAR" => (0..self.len)
                .map(|index| Some(if index + 1 == self.len { 1.0 } else { 0.0 }))
                .collect(),
            "YEAR" | "MONTH" | "DAY" | "HOUR" | "MINUTE" | "DATE" | "DATE1" | "TIME" => self
                .time_unix
                .iter()
                .map(|time| Some(time_part(*time, name, day_or_above)))
                .collect(),
            "PERIOD" => {
                let code = period_code(self.period)?;
                vec![Some(code); self.len]
            }
            "WEEKDAY" => self
                .time_unix
                .iter()
                .map(|time| Some(weekday_value(*time, self.period)))
                .collect(),
            "BARSTATUS" => (0..self.len)
                .map(|index| {
                    Some(if index == 0 {
                        1.0
                    } else if index + 1 == self.len {
                        2.0
                    } else {
                        0.0
                    })
                })
                .collect(),
            "BARTYPE" => {
                let code = bar_type(self.period)?;
                vec![Some(code); self.len]
            }
            "BARINTERVAL" => vec![Some(1.0); self.len],
            "NULL" => vec![None; self.len],
            "QUARTER" => self
                .time_unix
                .iter()
                .map(|time| {
                    let (_, month, _, _, _, _) = beijing_parts(*time);
                    Some(((month - 1) / 3 + 1) as f64)
                })
                .collect(),
            "TIME0" => self
                .time_unix
                .iter()
                .map(|time| Some(formula_ext::seconds_of_day(*time)))
                .collect(),
            "CURRENTDATE" => {
                let value = formula_ext::current_date_value(formula_ext::beijing_now());
                vec![Some(value); self.len]
            }
            "CURRENTTIME" => {
                let value = formula_ext::current_time_value(formula_ext::beijing_now());
                vec![Some(value); self.len]
            }
            "ISWEEKEND" => formula_ext::weekend_flags(&self.time_unix),
            crate::local_values::VALUE_PLATFORM_FLAG => vec![Some(0.0); self.len],
            "MARKET_TYPE" => {
                let _ = code_table::load_catalog();
                let Some(record) = code_table::lookup(&self.symbol) else {
                    return Err(formula_ext::refuse(
                        "当前合约不在本地 CodeTable 中，MARKET_TYPE 保持拒绝",
                    ));
                };
                let Some(kind) = crate::quote_board::market_type(record.market_id) else {
                    return Err(formula_ext::refuse(
                        "MarketIndex.json 没有该市场的 MarketType，MARKET_TYPE 保持拒绝",
                    ));
                };
                vec![Some(f64::from(kind)); self.len]
            }
            "MINPRICE" | "UNIT" | "PRICEPRECISION" | "STKTYPE" => {
                return self.contract_series(name);
            }
            "ASK1" | "ASK2" | "ASK3" | "ASK4" | "ASK5" | "ASK1VOL" | "ASK2VOL" | "ASK3VOL"
            | "ASK4VOL" | "ASK5VOL" | "BID1" | "BID2" | "BID3" | "BID4" | "BID5" | "BID1VOL"
            | "BID2VOL" | "BID3VOL" | "BID4VOL" | "BID5VOL" | "NEW" | "RISING" | "TICK_OPI"
            | "TICK_SCALE" | "TICK_VOL" => {
                if self.period != Period::Tick {
                    vec![None; self.len]
                } else {
                    // Without a delivered five-level book the values stay empty, and WTD shows its middle line alone.
                    if name == "NEW" {
                        self.close.iter().copied().map(Some).collect()
                    } else if let Some(field) = crate::tick_book::field_index(name) {
                        (0..self.len)
                            .map(|index| self.books.get(index).copied().flatten().map(|book| book[field]))
                            .collect()
                    } else {
                        vec![None; self.len]
                    }
                }
            }
            "ISNEARHOLIDAY" => {
                let _ = code_table::load_catalog();
                let Some(record) = code_table::lookup(&self.symbol) else {
                    return Err(formula_ext::refuse(
                        "当前合约不在本地 CodeTable 中，ISNEARHOLIDAY 保持拒绝",
                    ));
                };
                return crate::holiday::near_holiday_flags(&self.time_unix, record.market_id)
                    .map(Some);
            }
            "EXPIREDATE" | "DAYSTOEXPIRED" | "HISEXPDATE" | "HISEXPDAYS" | "OPTIONCALLPUT"
            | "OPTIONEXERCISEPRICE" | "UNDERLYING" => {
                return expire_series(name, "", self).map(Some);
            }
            "CLOSEMINUTE" | "HISTORICALVOLATILITY" | "IMPLIEDVOLATILITY" | "DUALVOLUME"
            | "GETPRICE1" | "ISMARGINSTOCKS" | "ISRECORDDAY" | "DIVIDEND" | "DIVIDENDBARS"
            | "SPLIT" | "SPLITBARS" => {
                return Err(formula_ext::refuse(
                    "该函数缺少本地可核对数据，保持拒绝",
                ));
            }
            "DAYBARPOS" => {
                if matches!(
                    self.period,
                    Period::Day | Period::Week | Period::Month | Period::Tick
                ) {
                    vec![None; self.len]
                } else {
                    let mut out = Vec::with_capacity(self.len);
                    let mut count = 0.0;
                    let mut prev = None;
                    for time in &self.time_unix {
                        let day = trading_days(*time);
                        if prev != Some(day) {
                            count = 1.0;
                            prev = Some(day);
                        } else {
                            count += 1.0;
                        }
                        out.push(Some(count));
                    }
                    out
                }
            }
            _ => return Ok(None),
        };
        Ok(Some(values))
    }

    fn contract_series(&self, name: &str) -> Result<Option<Vec<Option<f64>>>, CoreError> {
        let _ = code_table::load_catalog();
        let Some(record) = code_table::lookup(&self.symbol) else {
            return Err(CoreError::invalid(
                "formula",
                "当前合约不在本地 CodeTable 中",
            ));
        };
        let value = match name {
            "MINPRICE" => record
                .min_price
                .map(f64::from)
                .ok_or_else(|| CoreError::invalid("formula", "本地合约没有最小变动价位"))?,
            "UNIT" => record
                .unit
                .map(f64::from)
                .ok_or_else(|| CoreError::invalid("formula", "本地合约没有交易单位"))?,
            "PRICEPRECISION" => f64::from(record.decimal),
            "STKTYPE" => {
                if record.cp_flag.is_some() || code_table::is_option_market(record.market_id) {
                    8.0
                } else {
                    formula_ext::stk_type(record.market_id, &record.symbol)
                }
            }
            _ => 0.0,
        };
        Ok(Some(vec![Some(value); self.len]))
    }
}

fn expire_above_day(period: Period) -> bool {
    matches!(period, Period::Week | Period::Month)
}

fn expire_series(name: &str, code: &str, env: &SeriesEnv) -> Result<Vec<Option<f64>>, CoreError> {
    if expire_above_day(env.period) {
        return Ok(vec![Some(0.0); env.len]);
    }
    let record = crate::expire::resolve_record(code, &env.symbol)?;
    match name {
        "OPTIONCALLPUT" => {
            let Some(flag) = record.cp_flag else {
                return Err(formula_ext::refuse("非期权合约加载时 OPTIONCALLPUT 返回无效值"));
            };
            // Local SSE pair: Code 10013063 is the call and stores CPFlag 0.
            let value = if flag == 0 { 1.0 } else { 0.0 };
            Ok(vec![Some(value); env.len])
        }
        "OPTIONEXERCISEPRICE" => {
            let Some(strike) = record.strike else {
                return Err(formula_ext::refuse(
                    "非期权合约加载时 OPTIONEXERCISEPRICE 返回无效值",
                ));
            };
            Ok(vec![Some(f64::from(strike)); env.len])
        }
        "UNDERLYING" => {
            let market = record.underlying_market.ok_or_else(|| {
                formula_ext::refuse("当前合约没有本地期权标的")
            })?;
            let name_id = record.underlying_name_id.ok_or_else(|| {
                formula_ext::refuse("当前合约没有本地期权标的")
            })?;
            let underlying = code_table::lookup_name_id(market, name_id).ok_or_else(|| {
                formula_ext::refuse("期权标的不在本地 CodeTable 中")
            })?;
            let code = underlying.code.ok_or_else(|| {
                formula_ext::refuse("期权标的没有本地合约代码")
            })?;
            Ok(vec![Some(f64::from(code)); env.len])
        }
        "EXPIREDATE" | "HISEXPDATE" | "DAYSTOEXPIRED" | "HISEXPDAYS" => {
            let Some(date) = crate::expire::last_trade_yyyymmdd(&record) else {
                return Err(formula_ext::refuse(
                    "本地最后交易日表没有该合约，保持拒绝",
                ));
            };
            if name == "EXPIREDATE" || name == "HISEXPDATE" {
                return Ok(vec![Some(crate::expire::yymmdd(date)); env.len]);
            }
            let Some((year, month, day)) = crate::expire::ymd_parts(date) else {
                return Err(formula_ext::refuse("最后交易日无法换算"));
            };
            let Some(expire_days) = crate::expire::days_from_ymd(year, month, day) else {
                return Err(formula_ext::refuse("最后交易日无法换算"));
            };
            Ok(env
                .time_unix
                .iter()
                .map(|time| {
                    let left = expire_days - trading_days(*time) + 1;
                    Some(if left < 0 { 0.0 } else { left as f64 })
                })
                .collect())
        }
        _ => Err(formula_ext::refuse("未接入的到期函数")),
    }
}

fn beijing_parts(time_unix: i64) -> (i32, u32, u32, u32, u32, i64) {
    let local = time_unix + 8 * 3600;
    let days = local.div_euclid(86_400);
    let secs = local.rem_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    let hour = (secs / 3600) as u32;
    let minute = ((secs % 3600) / 60) as u32;
    (year, month, day, hour, minute, days)
}

fn civil_from_days(days: i64) -> (i32, u32, u32) {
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

fn weekday_sun0(days: i64) -> i64 {
    (days + 4).rem_euclid(7)
}

fn trading_days(time_unix: i64) -> i64 {
    let (_, _, _, hour, _, mut days) = beijing_parts(time_unix);
    if hour >= 21 {
        days += 1;
    }
    while matches!(weekday_sun0(days), 0 | 6) {
        days += 1;
    }
    days
}

/// Sunday = 0. Weekly bars stay 5 because QuantFalcon weekly WEEKDAY is always 5.
fn weekday_value(time_unix: i64, period: Period) -> f64 {
    if matches!(period, Period::Week) {
        return 5.0;
    }
    let (_, _, _, _, _, days) = beijing_parts(time_unix);
    weekday_sun0(days) as f64
}

fn bar_type(period: Period) -> Result<f64, CoreError> {
    Ok(match period {
        Period::Day => 0.0,
        Period::Min1
        | Period::Min3
        | Period::Min5
        | Period::Min10
        | Period::Min15
        | Period::Min30
        | Period::Sec5
        | Period::Sec10
        | Period::Sec15
        | Period::Sec30
        | Period::TimeShare => 1.0,
        Period::Min60 | Period::Hour2 | Period::Hour3 | Period::Hour4 => 2.0,
        Period::Week => 4.0,
        Period::Month => 5.0,
        Period::Tick => 9.0,
    })
}

/// QuantFalcon `PERIOD` codes from `funcDes.json`. Timeshare is not in that table.
fn period_code(period: Period) -> Result<f64, CoreError> {
    Ok(match period {
        Period::Min1 => 1.0,
        Period::Min3 => 2.0,
        Period::Min5 => 3.0,
        Period::Min10 => 4.0,
        Period::Min15 => 5.0,
        Period::Min30 => 6.0,
        Period::Min60 => 7.0,
        Period::Day => 8.0,
        Period::Week => 9.0,
        Period::Month => 10.0,
        Period::Hour2 => 12.0,
        Period::Hour3 => 13.0,
        Period::Hour4 => 14.0,
        Period::Tick => 16.0,
        Period::Sec5 => 17.0,
        Period::Sec10 => 18.0,
        Period::Sec15 => 19.0,
        Period::Sec30 => 20.0,
        Period::TimeShare => {
            return Err(CoreError::not_implemented(
                "formula",
                "该周期不在已核对的 PERIOD 编码表中",
            ));
        }
    })
}

fn time_part(time_unix: i64, name: &str, day_or_above: bool) -> f64 {
    let (year, month, day, hour, minute, _) = beijing_parts(time_unix);
    match name {
        "YEAR" => f64::from(year),
        "MONTH" => f64::from(month),
        "DAY" => f64::from(day),
        "HOUR" => f64::from(hour),
        "MINUTE" => f64::from(minute),
        "TIME" => {
            if day_or_above {
                1500.0
            } else {
                f64::from(hour * 100 + minute)
            }
        }
        "DATE" | "DATE1" => {
            let (ty, tm, td) = civil_from_days(trading_days(time_unix));
            let yymmdd = (ty % 100) as u32 * 10_000 + tm * 100 + td;
            if name == "DATE1" && ty >= 2000 {
                f64::from(1_000_000 + yymmdd)
            } else {
                f64::from(yymmdd)
            }
        }
        _ => 0.0,
    }
}

fn parse(tokens: &[Token]) -> Result<Vec<Statement>, CoreError> {
    let mut parser = Parser { tokens, index: 0 };
    let mut statements = Vec::new();
    while !parser.done() {
        if parser.peek_semi() {
            parser.index += 1;
            continue;
        }
        let statement = if matches!(parser.peek(), Some(Token::Ident(_)))
            && matches!(parser.peek_n(1), Some(Token::Assign | Token::Colon))
        {
            let name = match parser.next() {
                Some(Token::Ident(name)) => name.to_ascii_uppercase(),
                _ => unreachable!(),
            };
            let assign = matches!(parser.peek(), Some(Token::Assign));
            parser.index += 1;
            let expr = parser.parse_statement_expr()?;
            let mut styles = parser.take_styles();
            if name == "REFLINE" {
                styles.extend(parser.take_refline_levels());
            }
            Statement {
                name: Some(name),
                assign,
                expr,
                styles,
            }
        } else {
            let expr = parser.parse_statement_expr()?;
            let styles = parser.take_styles();
            Statement {
                name: None,
                assign: false,
                expr,
                styles,
            }
        };
        if parser.peek_semi() {
            parser.index += 1;
        } else if !parser.done() {
            return Err(CoreError::invalid("formula", "语句之间需要分号"));
        }
        statements.push(statement);
    }
    Ok(statements)
}

struct Parser<'a> {
    tokens: &'a [Token],
    index: usize,
}

impl Parser<'_> {
    fn done(&self) -> bool {
        self.index >= self.tokens.len()
    }

    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.index)
    }

    fn peek_n(&self, offset: usize) -> Option<&Token> {
        self.tokens.get(self.index + offset)
    }

    fn peek_semi(&self) -> bool {
        matches!(self.peek(), Some(Token::Semi))
    }

    fn next(&mut self) -> Option<Token> {
        let token = self.tokens.get(self.index).cloned();
        if token.is_some() {
            self.index += 1;
        }
        token
    }

    fn parse_statement_expr(&mut self) -> Result<Expr, CoreError> {
        let mut expr = self.parse_or()?;
        loop {
            let op = match self.peek() {
                Some(Token::Plus) => '+',
                Some(Token::Minus) => '-',
                Some(Token::Star) => '*',
                Some(Token::Slash) => '/',
                _ => break,
            };
            self.index += 1;
            let right = if op == '+' || op == '-' {
                self.parse_mul()?
            } else {
                self.parse_unary()?
            };
            expr = Expr::Binary(op, Box::new(expr), Box::new(right));
        }
        Ok(expr)
    }

    fn parse_or(&mut self) -> Result<Expr, CoreError> {
        let mut left = self.parse_and()?;
        while self.keyword("OR") {
            self.index += 1;
            let right = self.parse_and()?;
            left = Expr::Or(Box::new(left), Box::new(right));
        }
        Ok(left)
    }

    fn parse_and(&mut self) -> Result<Expr, CoreError> {
        let mut left = self.parse_not()?;
        while self.keyword("AND") {
            self.index += 1;
            let right = self.parse_not()?;
            left = Expr::And(Box::new(left), Box::new(right));
        }
        Ok(left)
    }

    fn parse_not(&mut self) -> Result<Expr, CoreError> {
        if self.keyword("NOT") {
            self.index += 1;
            return Ok(Expr::Not(Box::new(self.parse_not()?)));
        }
        self.parse_compare()
    }

    fn parse_compare(&mut self) -> Result<Expr, CoreError> {
        let left = self.parse_add()?;
        let op = match self.peek() {
            Some(Token::Gt) => Some(Token::Gt),
            Some(Token::Lt) => Some(Token::Lt),
            Some(Token::Ge) => Some(Token::Ge),
            Some(Token::Le) => Some(Token::Le),
            Some(Token::Ne) => Some(Token::Ne),
            Some(Token::Eq) => Some(Token::Eq),
            _ => None,
        };
        if let Some(op) = op {
            self.index += 1;
            let right = self.parse_add()?;
            return Ok(Expr::Compare(op, Box::new(left), Box::new(right)));
        }
        Ok(left)
    }

    fn parse_add(&mut self) -> Result<Expr, CoreError> {
        let mut left = self.parse_mul()?;
        loop {
            let op = match self.peek() {
                Some(Token::Plus) => '+',
                Some(Token::Minus) => '-',
                _ => break,
            };
            self.index += 1;
            let right = self.parse_mul()?;
            left = Expr::Binary(op, Box::new(left), Box::new(right));
        }
        Ok(left)
    }

    fn parse_mul(&mut self) -> Result<Expr, CoreError> {
        let mut left = self.parse_unary()?;
        loop {
            let op = match self.peek() {
                Some(Token::Star) => '*',
                Some(Token::Slash) => '/',
                _ => break,
            };
            self.index += 1;
            let right = self.parse_unary()?;
            left = Expr::Binary(op, Box::new(left), Box::new(right));
        }
        Ok(left)
    }

    fn parse_unary(&mut self) -> Result<Expr, CoreError> {
        if matches!(self.peek(), Some(Token::Minus)) {
            self.index += 1;
            return Ok(Expr::Unary(Box::new(self.parse_unary()?)));
        }
        self.parse_primary()
    }

    fn parse_primary(&mut self) -> Result<Expr, CoreError> {
        match self.next() {
            Some(Token::Number(value)) => Ok(Expr::Number(value)),
            Some(Token::Text(text)) => Ok(Expr::Text(text)),
            Some(Token::Ident(name)) => {
                if matches!(self.peek(), Some(Token::LParen)) {
                    self.index += 1;
                    let mut args = Vec::new();
                    if !matches!(self.peek(), Some(Token::RParen)) {
                        loop {
                            args.push(self.parse_or()?);
                            if matches!(self.peek(), Some(Token::Comma)) {
                                self.index += 1;
                                continue;
                            }
                            break;
                        }
                    }
                    if !matches!(self.next(), Some(Token::RParen)) {
                        return Err(CoreError::invalid("formula", "函数调用缺少右括号"));
                    }
                    Ok(Expr::Call(name.to_ascii_uppercase(), args))
                } else {
                    Ok(Expr::Series(name))
                }
            }
            Some(Token::LParen) => {
                let expr = self.parse_or()?;
                if !matches!(self.next(), Some(Token::RParen)) {
                    return Err(CoreError::invalid("formula", "缺少右括号"));
                }
                Ok(expr)
            }
            _ => Err(CoreError::invalid("formula", "公式语法不完整")),
        }
    }

    fn keyword(&self, word: &str) -> bool {
        matches!(self.peek(), Some(Token::Ident(name)) if name.eq_ignore_ascii_case(word))
    }

    fn take_refline_levels(&mut self) -> Vec<String> {
        let mut levels = Vec::new();
        while matches!(self.peek(), Some(Token::Comma)) {
            match (self.peek_n(1).cloned(), self.peek_n(2).cloned()) {
                (Some(Token::Number(value)), _) => {
                    self.index += 2;
                    levels.push(format!("REFLINELEVEL({value})"));
                }
                (Some(Token::Minus), Some(Token::Number(value))) => {
                    self.index += 3;
                    levels.push(format!("REFLINELEVEL({})", -value));
                }
                _ => break,
            }
        }
        levels
    }

    fn take_styles(&mut self) -> Vec<String> {
        let mut styles = Vec::new();
        while matches!(self.peek(), Some(Token::Comma)) {
            let Some(Token::Ident(name)) = self.peek_n(1) else {
                break;
            };
            let upper = name.to_ascii_uppercase();
            if !formula_ext::is_style_word(name)
                && !matches!(
                    upper.as_str(),
                    "SETSTYLECOLOR" | "SOUND" | "PLAYSOUND" | "ICON" | "DRAWICON"
                )
            {
                break;
            }
            let mut word = name.to_ascii_uppercase();
            self.index += 2;
            if matches!(self.peek(), Some(Token::LParen)) {
                self.index += 1;
                let mut depth = 1;
                let mut args = String::new();
                while depth > 0 {
                    match self.next() {
                        Some(Token::LParen) => {
                            depth += 1;
                            args.push('(');
                        }
                        Some(Token::RParen) => {
                            depth -= 1;
                            if depth > 0 {
                                args.push(')');
                            }
                        }
                        Some(Token::Number(value)) => args.push_str(&value.to_string()),
                        Some(Token::Ident(part)) => args.push_str(&part),
                        Some(Token::Text(part)) => {
                            args.push('\'');
                            args.push_str(&part);
                            args.push('\'');
                        }
                        Some(Token::Comma) => args.push(','),
                        None => break,
                        _ => {}
                    }
                }
                if !args.is_empty() {
                    word.push('(');
                    word.push_str(&args);
                    word.push(')');
                }
            }
            styles.push(word);
        }
        styles
    }
}

struct LineStyle {
    color: String,
    style: String,
    width: u32,
    nodraw: bool,
}

fn line_style(styles: &[String]) -> LineStyle {
    let mut drawn = LineStyle {
        color: String::new(),
        style: String::new(),
        width: 1,
        nodraw: false,
    };
    for raw in styles {
        let word = raw.split('(').next().unwrap_or(raw);
        match word {
            "NODRAW" => drawn.nodraw = true,
            "DOT" | "POINTDOT" | "DASH" | "DASHDOT" | "DASHDOTDOT" | "CIRCLEDOT" | "CROSSDOT"
            | "STICK" | "COLORSTICK" | "VOLSTICK" | "VOLUMESTICK" | "CENTERSTICK" | "OPISTICK"
            | "BAMBOOLINE" | "TRENDLINE" | "CJLVOL" => drawn.style = word.to_string(),
            "LINETHICK" => {
                if let Some(args) = raw.strip_prefix("LINETHICK(").and_then(|rest| rest.strip_suffix(')')) {
                    if let Ok(width) = args.parse::<f64>() {
                        drawn.width = width.max(1.0).round() as u32;
                    }
                }
            }
            _ if word.starts_with("LINETHICK") => {
                if let Ok(width) = word.trim_start_matches("LINETHICK").parse::<u32>() {
                    drawn.width = width.max(1);
                }
            }
            _ if word.starts_with("COLOR") => {
                drawn.color = formula_color(word);
            }
            _ if word.starts_with("SETSTYLECOLOR") => {
                for part in word
                    .trim_start_matches("SETSTYLECOLOR")
                    .trim_matches(|ch| ch == '(' || ch == ')')
                    .split(',')
                {
                    let part = part.trim();
                    if part.starts_with("COLOR") {
                        drawn.color = formula_color(part);
                    } else if let Some(width) = part.strip_prefix("LINETHICK") {
                        if let Ok(width) = width.parse::<u32>() {
                            drawn.width = width.max(1);
                        }
                    }
                }
            }
            _ => {}
        }
    }
    drawn
}

fn stick_output(
    expr: &Expr,
    env: &SeriesEnv,
) -> Result<Option<(Vec<Option<f64>>, Vec<Option<f64>>, String)>, CoreError> {
    match expr {
        Expr::Call(name, args)
            if matches!(
                name.as_str(),
                "STICKLINE" | "STICKLINE1" | "FILLRGN" | "FILLRGN1"
            ) =>
        {
            Ok(Some(stick_parts(args, env)?))
        }
        _ => Ok(None),
    }
}

fn stick_parts(
    args: &[Expr],
    env: &SeriesEnv,
) -> Result<(Vec<Option<f64>>, Vec<Option<f64>>, String), CoreError> {
    if args.len() < 3 {
        return Err(CoreError::invalid("formula", "STICKLINE 参数不足"));
    }
    let cond = eval(&args[0], env)?;
    let high = eval(&args[1], env)?;
    let low = eval(&args[2], env)?;
    let mut color = String::new();
    for arg in args.iter().skip(3) {
        if let Expr::Series(name) = arg {
            let painted = formula_color(&name.to_ascii_uppercase());
            if !painted.is_empty() {
                color = painted;
            }
        }
    }
    let mut from = Vec::with_capacity(env.len);
    let mut to = Vec::with_capacity(env.len);
    for index in 0..env.len {
        match (cond.get(index), high.get(index), low.get(index)) {
            (Some(Some(flag)), Some(Some(high)), Some(Some(low))) if *flag != 0.0 => {
                from.push(Some(high.min(*low)));
                to.push(Some(high.max(*low)));
            }
            _ => {
                from.push(None);
                to.push(None);
            }
        }
    }
    Ok((from, to, color))
}

fn formula_color(word: &str) -> String {
    match word {
        "COLORRED" => "#ff3030".into(),
        "COLORGREEN" => "#00e000".into(),
        "COLORBLUE" => "#3a7bff".into(),
        "COLORYELLOW" => "#ffff00".into(),
        "COLORMAGENTA" => "#ff00ff".into(),
        "COLORCYAN" => "#00c8c8".into(),
        "COLORWHITE" => "#f2f2f2".into(),
        "COLORBLACK" => "#202020".into(),
        "COLORGRAY" | "COLORGREY" => "#a0a0a0".into(),
        "COLORBROWN" => "#c08040".into(),
        _ if word.starts_with("COLOR") && word.len() == 11 => {
            let hex = &word[5..];
            if hex.chars().all(|ch| ch.is_ascii_hexdigit()) {
                format!("#{hex}")
            } else {
                String::new()
            }
        }
        _ => String::new(),
    }
}

fn eval(expr: &Expr, env: &SeriesEnv) -> Result<Vec<Option<f64>>, CoreError> {
    match expr {
        Expr::Number(value) => Ok(vec![Some(*value); env.len]),
        Expr::Text(text) => {
            if text.contains('$') {
                formula_ext::resolve_cross(text, &env.bars, env.period, &env.symbol)
            } else {
                Err(CoreError::invalid("formula", "字符串只能用于跨合约、跨周期或函数参数"))
            }
        }
        Expr::Series(name) => env.named(name)?.ok_or_else(|| {
            CoreError::invalid("formula", format!("未知序列 {name}"))
        }),
        Expr::Unary(inner) => Ok(eval(inner, env)?
            .into_iter()
            .map(|value| value.map(|item| -item))
            .collect()),
        Expr::Binary(op, left, right) => {
            let left = eval(left, env)?;
            let right = eval(right, env)?;
            zip_map(&left, &right, |a, b| match op {
                '+' => Some(a + b),
                '-' => Some(a - b),
                '*' => Some(a * b),
                '/' if b != 0.0 => Some(a / b),
                '/' => None,
                _ => None,
            })
        }
        Expr::Compare(op, left, right) => {
            let left = eval(left, env)?;
            let right = eval(right, env)?;
            zip_map(&left, &right, |a, b| {
                let pass = match op {
                    Token::Gt => a > b,
                    Token::Lt => a < b,
                    Token::Ge => a >= b,
                    Token::Le => a <= b,
                    Token::Ne => a != b,
                    Token::Eq => a == b,
                    _ => false,
                };
                Some(if pass { 1.0 } else { 0.0 })
            })
        }
        Expr::And(left, right) => {
            let left = eval(left, env)?;
            let right = eval(right, env)?;
            zip_map(&left, &right, |a, b| Some(if a != 0.0 && b != 0.0 { 1.0 } else { 0.0 }))
        }
        Expr::Or(left, right) => {
            let left = eval(left, env)?;
            let right = eval(right, env)?;
            zip_map(&left, &right, |a, b| Some(if a != 0.0 || b != 0.0 { 1.0 } else { 0.0 }))
        }
        Expr::Not(inner) => Ok(eval(inner, env)?
            .into_iter()
            .map(|value| value.map(|item| if item == 0.0 { 1.0 } else { 0.0 }))
            .collect()),
        Expr::Call(name, args) => eval_call(name, args, env),
    }
}

fn zip_map(
    left: &[Option<f64>],
    right: &[Option<f64>],
    f: impl Fn(f64, f64) -> Option<f64>,
) -> Result<Vec<Option<f64>>, CoreError> {
    if left.len() != right.len() {
        return Err(CoreError::invalid("formula", "序列长度不一致"));
    }
    Ok(left
        .iter()
        .zip(right)
        .map(|(a, b)| match (a, b) {
            (Some(a), Some(b)) => f(*a, *b),
            _ => None,
        })
        .collect())
}

fn eval_local_call(
    name: &str,
    args: &[Expr],
    env: &SeriesEnv,
) -> Result<Option<Vec<Option<f64>>>, CoreError> {
    let values = match name {
        "ADMA" => {
            if args.len() != 4 {
                return Err(CoreError::invalid("formula", "ADMA 需要四个参数"));
            }
            let series = eval(&args[0], env)?;
            let period = const_period(&args[1], env)?;
            let fast = const_number(&args[2], env)?;
            let slow = const_number(&args[3], env)?;
            formula_ext::adma(&series, period, fast, slow)
        }
        "REFX1" => {
            if args.len() != 2 {
                return Err(CoreError::invalid("formula", "REFX1 需要两个参数"));
            }
            formula_ext::refx1(&eval(&args[0], env)?, const_period(&args[1], env)?)
        }
        "NEWHBARS1" | "NEWLBARS1" => {
            if args.len() != 3 {
                return Err(CoreError::invalid("formula", format!("{name} 需要三个参数")));
            }
            formula_ext::new_bars1(
                &eval(&args[0], env)?,
                &eval(&args[1], env)?,
                const_period(&args[2], env)?,
                name == "NEWHBARS1",
            )
        }
        "NORMPDF" => {
            if args.len() != 3 {
                return Err(CoreError::invalid("formula", "NORMPDF 需要三个参数"));
            }
            let x = eval(&args[0], env)?;
            let mu = eval(&args[1], env)?;
            let sigma = eval(&args[2], env)?;
            x.into_iter()
                .zip(mu)
                .zip(sigma)
                .map(|((x, mu), sigma)| match (x, mu, sigma) {
                    (Some(x), Some(mu), Some(sigma)) => formula_ext::normpdf(x, mu, sigma),
                    _ => None,
                })
                .collect()
        }
        "NUMPOW" => {
            if args.len() != 3 {
                return Err(CoreError::invalid("formula", "NUMPOW 需要三个参数"));
            }
            formula_ext::numpow(
                &eval(&args[0], env)?,
                const_period(&args[1], env)?,
                const_number(&args[2], env)?,
            )
        }
        "RAND" => {
            if args.len() != 2 {
                return Err(CoreError::invalid("formula", "RAND 需要两个参数"));
            }
            let left = eval(&args[0], env)?;
            let right = eval(&args[1], env)?;
            left.into_iter()
                .zip(right)
                .enumerate()
                .map(|(index, (low, high))| match (low, high) {
                    (Some(low), Some(high)) => {
                        formula_ext::rand_int(low, high, (index as u64 + 1) * 1_000_003)
                    }
                    _ => None,
                })
                .collect()
        }
        "SORT" | "SORTPOS" => {
            if args.len() < 4 {
                return Err(CoreError::invalid("formula", format!("{name} 参数不足")));
            }
            let kind = const_number(&args[0], env)?;
            let pos = const_period(&args[1], env)?;
            let mut cols = Vec::new();
            for arg in &args[2..] {
                cols.push(eval(arg, env)?);
            }
            (0..env.len)
                .map(|index| {
                    if name == "SORT" {
                        formula_ext::sort_pick(kind, pos, &cols, index)
                    } else {
                        formula_ext::sort_pos(kind, pos, &cols, index)
                    }
                })
                .collect()
        }
        "T0TOTIME" => {
            if args.len() != 1 {
                return Err(CoreError::invalid("formula", "T0TOTIME 需要一个参数"));
            }
            eval(&args[0], env)?
                .into_iter()
                .map(|value| value.and_then(formula_ext::t0_to_time))
                .collect()
        }
        "TIMETOT0" => {
            if args.len() != 1 {
                return Err(CoreError::invalid("formula", "TIMETOT0 需要一个参数"));
            }
            eval(&args[0], env)?
                .into_iter()
                .map(|value| value.and_then(formula_ext::time_to_t0))
                .collect()
        }
        "WAVEPEAK" | "WAVEVALLEY" => {
            if args.len() != 1 {
                return Err(CoreError::invalid("formula", format!("{name} 需要一个参数")));
            }
            let span = const_period(&args[0], env)?;
            let series = if name == "WAVEPEAK" {
                env.bars.iter().map(|bar| Some(bar.high)).collect::<Vec<_>>()
            } else {
                env.bars.iter().map(|bar| Some(bar.low)).collect::<Vec<_>>()
            };
            (0..env.len)
                .map(|index| formula_ext::wave_extreme(&series, index, span, name == "WAVEPEAK"))
                .collect()
        }
        "WAVEPEAK1" | "WAVEVALLEY1" => {
            if args.len() != 2 {
                return Err(CoreError::invalid("formula", format!("{name} 需要两个参数")));
            }
            let series = eval(&args[0], env)?;
            let span = const_period(&args[1], env)?;
            (0..env.len)
                .map(|index| formula_ext::wave_extreme(&series, index, span, name == "WAVEPEAK1"))
                .collect()
        }
        "CONDBARS" => {
            if args.len() != 2 {
                return Err(CoreError::invalid("formula", "CONDBARS 需要两个参数"));
            }
            formula_ext::cond_bars(&eval(&args[0], env)?, &eval(&args[1], env)?)
        }
        "DIVERGENCE" => {
            if args.len() != 5 {
                return Err(CoreError::invalid("formula", "DIVERGENCE 需要五个参数"));
            }
            let side = const_period(&args[2], env)?;
            let span = const_period(&args[3], env)?;
            let hl = const_number(&args[4], env)?;
            formula_ext::divergence(
                &eval(&args[0], env)?,
                &eval(&args[1], env)?,
                side,
                span,
                hl >= 0.0,
            )
        }
        "HORIZONTALLINE" | "DRAWHORIZONTALLINE" => {
            if args.len() < 2 {
                return Err(CoreError::invalid("formula", format!("{name} 需要条件与价格")));
            }
            formula_ext::horizontal_line(&eval(&args[0], env)?, &eval(&args[1], env)?)
        }
        "TRENDLINES" | "DRAWTRENDLINE" => {
            if args.len() < 4 {
                return Err(CoreError::invalid("formula", format!("{name} 需要四个锚点参数")));
            }
            formula_ext::trend_line(
                &eval(&args[0], env)?,
                &eval(&args[1], env)?,
                &eval(&args[2], env)?,
                &eval(&args[3], env)?,
            )
        }
        "GOLDENLINE" | "DRAWGOLDENLINE" => {
            if args.len() < 5 {
                return Err(CoreError::invalid("formula", format!("{name} 需要比例参数")));
            }
            formula_ext::golden_line(
                &eval(&args[0], env)?,
                &eval(&args[1], env)?,
                &eval(&args[2], env)?,
                &eval(&args[3], env)?,
                const_number(&args[4], env)?,
            )
        }
        "ANGLELINE" | "DRAWANGLELINE" => {
            if args.len() < 5 {
                return Err(CoreError::invalid("formula", format!("{name} 需要比例参数")));
            }
            formula_ext::angle_line(
                &eval(&args[0], env)?,
                &eval(&args[1], env)?,
                &eval(&args[2], env)?,
                &eval(&args[3], env)?,
                const_number(&args[4], env)?,
            )
        }
        "WAVERULER" | "DRAWWAVERULER" => {
            if args.len() < 7 {
                return Err(CoreError::invalid("formula", format!("{name} 需要三个条件点")));
            }
            formula_ext::wave_ruler(
                &eval(&args[0], env)?,
                &eval(&args[1], env)?,
                &eval(&args[2], env)?,
                &eval(&args[3], env)?,
                &eval(&args[4], env)?,
                &eval(&args[5], env)?,
                const_number(&args[6], env)?,
            )
        }
        "K_STATE1" | "K_STATE2" | "K_STATE3" | "K_STATE4" => {
            let need = match name {
                "K_STATE1" => 2,
                "K_STATE2" => 3,
                "K_STATE3" => 4,
                _ => 5,
            };
            if args.len() != need {
                return Err(CoreError::invalid("formula", format!("{name} 参数个数不对")));
            }
            let needle = text_arg(&args[need - 1])?;
            let mut params = Vec::new();
            for arg in &args[..need - 1] {
                params.push(const_number(arg, env)?);
            }
            (0..env.len)
                .map(|index| {
                    formula_ext::k_state_n(&env.bars, index, &needle, &params).ok_or_else(|| {
                        CoreError::invalid("formula", format!("未收录的K线形态 {needle}"))
                    })
                })
                .collect::<Result<Vec<_>, _>>()?
                .into_iter()
                .map(Some)
                .collect()
        }
        "CODELIKE" | "NAMELIKE" | "ISCONTRACT" | "K_STATE" => {
            if args.len() != 1 {
                return Err(CoreError::invalid("formula", format!("{name} 需要一个字符串参数")));
            }
            let needle = text_arg(&args[0])?;
            if name == "K_STATE" {
                (0..env.len)
                    .map(|index| {
                        formula_ext::k_state(&env.bars, index, &needle).ok_or_else(|| {
                            CoreError::invalid("formula", format!("未收录的K线形态 {needle}"))
                        })
                    })
                    .collect::<Result<Vec<_>, _>>()?
                    .into_iter()
                    .map(Some)
                    .collect()
            } else {
                let _ = code_table::load_catalog();
                let record = code_table::lookup(&env.symbol);
                let hit = match (name, record.as_ref()) {
                    ("CODELIKE", Some(record)) => record.symbol.starts_with(&needle.to_ascii_uppercase()),
                    ("NAMELIKE", Some(record)) => record
                        .name
                        .to_ascii_uppercase()
                        .contains(&needle.to_ascii_uppercase()),
                    ("ISCONTRACT", Some(record)) => {
                        record.symbol.eq_ignore_ascii_case(&needle)
                            || record.name == needle
                            || record.code.map(|code| code.to_string()) == Some(needle.clone())
                    }
                    _ => false,
                };
                formula_ext::const_series(env.len, if hit { 1.0 } else { 0.0 })
            }
        }
        "EXPIREDATE" | "DAYSTOEXPIRED" | "HISEXPDATE" | "HISEXPDAYS" => {
            let code = match args.len() {
                0 => "",
                1 => "",
                _ => {
                    return Err(CoreError::invalid("formula", format!("{name} 参数过多")));
                }
            };
            let code = if args.len() == 1 {
                text_arg(&args[0])?
            } else {
                code.to_string()
            };
            return expire_series(name, &code, env).map(Some);
        }
        "GETPRICE" | "GETSTOCKPRICE" => {
            let (code, field) = match args.len() {
                1 => (env.symbol.clone(), text_arg(&args[0])?),
                2 => (text_arg(&args[0])?, text_arg(&args[1])?),
                _ => {
                    return Err(CoreError::invalid("formula", format!("{name} 需要合约与字段")));
                }
            };
            if name == "GETSTOCKPRICE" {
                return Err(formula_ext::refuse("股票报价函数不用于期货本地K线"));
            }
            let bars = if code.is_empty() || code.eq_ignore_ascii_case(&env.symbol) {
                env.bars.clone()
            } else {
                let _ = code_table::load_catalog();
                let record = code_table::lookup_code(&code).ok_or_else(|| {
                    CoreError::invalid("formula", format!("本地合约表没有 {code}"))
                })?;
                formula_ext::load_symbol_bars(&record.symbol, env.period)?
            };
            if field.eq_ignore_ascii_case("YCLOSE") {
                let value = bars
                    .len()
                    .checked_sub(2)
                    .and_then(|index| bars.get(index))
                    .map(|bar| bar.close)
                    .ok_or_else(|| CoreError::invalid("formula", "本地K线不足两根，没有昨收"))?;
                formula_ext::const_series(env.len, value)
            } else {
                let bar = bars
                    .last()
                    .ok_or_else(|| CoreError::invalid("formula", "本地K线为空"))?;
                formula_ext::const_series(env.len, formula_ext::price_field(bar, &field)?)
            }
        }
        "DRAWTEXT" | "DRAWLASTBARTEXT" | "KTEXT" | "WORD" | "DRAWICON" | "ICON"
        | "DRAWLASTBARICON" => {
            let price = match name {
                "DRAWLASTBARTEXT" | "DRAWLASTBARICON" => eval(&args[0], env)?,
                "ICON" | "WORD" => {
                    let kind = const_number(&args[0], env)?;
                    env.bars
                        .iter()
                        .map(|bar| Some(if kind == 1.0 { bar.high } else { bar.low }))
                        .collect()
                }
                "KTEXT" => eval(&args[2], env)?,
                _ => eval(&args[1], env)?,
            };
            let cond = if matches!(name, "DRAWLASTBARTEXT" | "DRAWLASTBARICON") {
                let mut flags = vec![Some(0.0); env.len];
                if let Some(last) = flags.last_mut() {
                    *last = Some(1.0);
                }
                flags
            } else if matches!(name, "ICON" | "WORD") {
                vec![Some(1.0); env.len]
            } else {
                eval(&args[0], env)?
            };
            cond.into_iter()
                .zip(price)
                .map(|(flag, price)| match flag {
                    Some(value) if value != 0.0 => price,
                    Some(_) => None,
                    None => None,
                })
                .collect()
        }
        "DRAWNUMBER" | "DRAWNUMBER1" | "DRAWLASTBARNUMBER" | "DRAWSHIFTNUMBER" => {
            let price = if name == "DRAWLASTBARNUMBER" {
                eval(&args[0], env)?
            } else {
                eval(&args[1], env)?
            };
            let cond = if name == "DRAWLASTBARNUMBER" {
                let mut flags = vec![Some(0.0); env.len];
                if let Some(last) = flags.last_mut() {
                    *last = Some(1.0);
                }
                flags
            } else {
                eval(&args[0], env)?
            };
            cond.into_iter()
                .zip(price)
                .map(|(flag, price)| match flag {
                    Some(value) if value != 0.0 => price,
                    _ => None,
                })
                .collect()
        }
        "STICKLINE" | "STICKLINE1" | "FILLRGN" | "FILLRGN1" => {
            let (from, to, _) = stick_parts(args, env)?;
            from.into_iter()
                .zip(to)
                .map(|(from, to)| match (from, to) {
                    (Some(from), Some(to)) => Some(from.max(to)),
                    _ => None,
                })
                .collect()
        }
        "POLYLINE" | "POLYLINE1" | "PARTLINE" | "PARTLINE1" => {
            if args.len() < 2 {
                return Err(CoreError::invalid("formula", format!("{name} 需要条件和数据")));
            }
            let cond = eval(&args[0], env)?;
            let data = eval(&args[1], env)?;
            cond.into_iter()
                .zip(data)
                .map(|(flag, data)| match flag {
                    Some(value) if value != 0.0 => data,
                    _ => None,
                })
                .collect()
        }
        "DRAWCOLORLINE" => {
            if args.len() < 2 {
                return Err(CoreError::invalid("formula", "DRAWCOLORLINE 需要条件和数据"));
            }
            eval(&args[1], env)?
        }
        "VERTLINE" | "VERTLINE1" => {
            if args.is_empty() {
                return Err(CoreError::invalid("formula", format!("{name} 需要条件")));
            }
            eval(&args[0], env)?
        }
        "DRAWLINE" | "DRAWLINE1" | "DRAWLINE3" | "DRAWLASTBARLINE" | "DRAWSL" | "DRAWSL1" => {
            if args.len() < 4 {
                return Err(CoreError::invalid("formula", format!("{name} 参数不足")));
            }
            // Local numeric result is the second anchor price when both conditions hold.
            let c1 = eval(&args[0], env)?;
            let p2 = eval(&args[3], env)?;
            c1.into_iter()
                .zip(p2)
                .map(|(flag, price)| match flag {
                    Some(value) if value != 0.0 => price,
                    _ => None,
                })
                .collect()
        }
        "CJLVOL" => env.volume.iter().copied().map(Some).collect(),
        "RISING" => {
            let (series, period) = match args.len() {
                1 => (
                    env.close.iter().copied().map(Some).collect::<Vec<_>>(),
                    const_period(&args[0], env)?,
                ),
                2 => (eval(&args[0], env)?, const_period(&args[1], env)?),
                _ => return Err(CoreError::invalid("formula", "RISING 需要周期")),
            };
            let mut out = vec![None; env.len];
            for index in period..env.len {
                let mut rising = true;
                for offset in 0..period {
                    match (series[index - offset], series[index - offset - 1]) {
                        (Some(now), Some(prev)) if now > prev => {}
                        _ => {
                            rising = false;
                            break;
                        }
                    }
                }
                out[index] = Some(if rising { 1.0 } else { 0.0 });
            }
            out
        }
        "DRAWKLINE1" | "DRAWBARLINE" | "DRAWCOLORKLINE" | "DRAWCOLUMNCHART"
        | "BACKGROUNDSTYLE" | "DRAWGBK" | "DRAWGBK1" | "DRAWBMP" | "DRAWBKBMP" | "REFLINE"
        | "REFLINE1" | "SETSTYLECOLOR" | "PLAYSOUND" | "SOUND" => {
            // Style and sound statements produce no price series. Returning empty keeps the
            // formula runnable without inventing quote or audio side effects.
            if name == "SOUND" || name == "PLAYSOUND" {
                formula_ext::const_series(env.len, 0.0)
            } else if !args.is_empty() && name == "DRAWKLINE1" {
                eval(&args[3], env)?
            } else if !args.is_empty() {
                eval(&args[0], env).unwrap_or_else(|_| formula_ext::empty_series(env.len))
            } else {
                formula_ext::empty_series(env.len)
            }
        }
        _ => return Ok(None),
    };
    Ok(Some(values))
}

fn drawing_texts(
    expr: &Expr,
    values: &[Option<f64>],
    env: &SeriesEnv,
) -> Result<Vec<Option<String>>, CoreError> {
    let empty = vec![None; values.len()];
    let Expr::Call(name, args) = expr else {
        return Ok(empty);
    };
    let (cond, text) = match name.as_str() {
        "DRAWTEXT" if args.len() >= 3 => (eval(&args[0], env)?, text_arg(&args[2])?),
        "DRAWLASTBARTEXT" if args.len() >= 2 => {
            let mut flags = vec![Some(0.0); env.len];
            if let Some(last) = flags.last_mut() {
                *last = Some(1.0);
            }
            (flags, text_arg(&args[1])?)
        }
        "KTEXT" if args.len() >= 6 => (eval(&args[0], env)?, text_arg(&args[5])?),
        "WORD" if args.len() >= 2 => (vec![Some(1.0); env.len], text_arg(&args[1])?),
        "DRAWICON" if args.len() >= 3 => (eval(&args[0], env)?, icon_label(&args[2])?),
        "DRAWLASTBARICON" if args.len() >= 2 => {
            let mut flags = vec![Some(0.0); env.len];
            if let Some(last) = flags.last_mut() {
                *last = Some(1.0);
            }
            (flags, icon_label(&args[1])?)
        }
        "ICON" if args.len() >= 2 => (vec![Some(1.0); env.len], icon_label(&args[1])?),
        "DRAWNUMBER" | "DRAWNUMBER1" | "DRAWSHIFTNUMBER" if args.len() >= 3 => {
            return number_texts(&eval(&args[0], env)?, &eval(&args[2], env)?, values);
        }
        "DRAWLASTBARNUMBER" if args.len() >= 2 => {
            let mut flags = vec![Some(0.0); env.len];
            if let Some(last) = flags.last_mut() {
                *last = Some(1.0);
            }
            return number_texts(&flags, &eval(&args[1], env)?, values);
        }
        _ => return Ok(empty),
    };
    Ok(cond
        .into_iter()
        .zip(values.iter())
        .map(|(flag, price)| match (flag, price) {
            (Some(value), Some(_)) if value != 0.0 => Some(text.clone()),
            _ => None,
        })
        .collect())
}

fn number_texts(
    cond: &[Option<f64>],
    numbers: &[Option<f64>],
    values: &[Option<f64>],
) -> Result<Vec<Option<String>>, CoreError> {
    Ok(cond
        .iter()
        .zip(numbers.iter())
        .zip(values.iter())
        .map(|((flag, number), price)| match (flag, number, price) {
            (Some(flag), Some(number), Some(_)) if *flag != 0.0 => Some(format_formula_number(*number)),
            _ => None,
        })
        .collect())
}

fn format_formula_number(value: f64) -> String {
    if (value - value.round()).abs() < 1e-6 {
        format!("{}", value.round() as i64)
    } else {
        format!("{value:.2}")
    }
}

fn icon_label(expr: &Expr) -> Result<String, CoreError> {
    match expr {
        Expr::Number(value) => Ok(format!("ICO{}", *value as i64)),
        other => {
            let text = text_arg(other)?;
            Ok(if text.to_ascii_uppercase().starts_with("ICO") { text.to_ascii_uppercase() } else { text })
        }
    }
}

fn color_arg(expr: &Expr) -> String {
    match expr {
        Expr::Series(name) => formula_color(&name.to_ascii_uppercase()),
        Expr::Text(name) => formula_color(&name.to_ascii_uppercase()),
        _ => String::new(),
    }
}

fn flag_on(flag: Option<f64>) -> bool {
    matches!(flag, Some(value) if value != 0.0)
}

fn drawing_colors(expr: &Expr, env: &SeriesEnv) -> Result<Vec<String>, CoreError> {
    let Expr::Call(name, args) = expr else {
        return Ok(Vec::new());
    };
    if !name.eq_ignore_ascii_case("DRAWCOLORLINE") || args.len() < 4 {
        return Ok(Vec::new());
    }
    let cond = eval(&args[0], env)?;
    let yes = color_arg(&args[2]);
    let no = color_arg(&args[3]);
    let mut last = String::new();
    Ok(cond
        .into_iter()
        .map(|flag| {
            let color = match flag {
                Some(value) if value != 0.0 => yes.clone(),
                Some(_) => no.clone(),
                None => last.clone(),
            };
            if !color.is_empty() {
                last = color.clone();
            }
            color
        })
        .collect())
}

fn drawing_segments(expr: &Expr, env: &SeriesEnv) -> Result<Vec<(usize, f64, usize, f64)>, CoreError> {
    let Expr::Call(name, args) = expr else {
        return Ok(Vec::new());
    };
    let upper = name.to_ascii_uppercase();
    if upper == "DRAWSL" || upper == "DRAWSL1" {
        return drawsl_segments(&upper, args, env);
    }
    if !matches!(
        upper.as_str(),
        "DRAWLINE" | "DRAWLINE1" | "DRAWLINE3" | "DRAWLASTBARLINE"
    ) {
        return Ok(Vec::new());
    }
    if upper == "DRAWLINE3" || upper == "DRAWLASTBARLINE" {
        if args.len() < 6 {
            return Err(CoreError::invalid("formula", format!("{upper} 参数不足")));
        }
        let mut cond1 = eval(&args[0], env)?;
        let price1 = eval(&args[1], env)?;
        let back1 = eval(&args[2], env)?;
        let mut cond2 = eval(&args[3], env)?;
        let price2 = eval(&args[4], env)?;
        let back2 = eval(&args[5], env)?;
        if upper == "DRAWLASTBARLINE" {
            for index in 0..env.len.saturating_sub(1) {
                cond1[index] = Some(0.0);
                cond2[index] = Some(0.0);
            }
        }
        let expand = args.get(6).map(|arg| const_number(arg, env)).transpose()?.unwrap_or(0.0) != 0.0;
        return Ok(connect_offset_segments(
            env.len, &cond1, &price1, &back1, &cond2, &price2, &back2, expand,
        ));
    }
    if args.len() < 4 {
        return Err(CoreError::invalid("formula", format!("{upper} 参数不足")));
    }
    let cond1 = eval(&args[0], env)?;
    let price1 = eval(&args[1], env)?;
    let cond2 = eval(&args[2], env)?;
    let price2 = eval(&args[3], env)?;
    if upper == "DRAWLINE" {
        let mut segments = Vec::new();
        for index in 0..env.len {
            if !flag_on(cond1.get(index).copied().flatten()) || !flag_on(cond2.get(index).copied().flatten()) {
                continue;
            }
            let (Some(y1), Some(y2)) = (
                price1.get(index).copied().flatten(),
                price2.get(index).copied().flatten(),
            ) else {
                continue;
            };
            segments.push((index, y1, index, y2));
        }
        return Ok(segments);
    }
    let expand = args
        .get(4)
        .map(|arg| const_number(arg, env))
        .transpose()?
        .unwrap_or(0.0)
        != 0.0;
    Ok(connect_segments(
        env.len, &cond1, &price1, 0, &cond2, &price2, 0, expand, false,
    ))
}

fn drawsl_segments(
    name: &str,
    args: &[Expr],
    env: &SeriesEnv,
) -> Result<Vec<(usize, f64, usize, f64)>, CoreError> {
    if args.len() < 5 {
        return Err(CoreError::invalid("formula", format!("{name} 参数不足")));
    }
    let cond = eval(&args[0], env)?;
    let data = eval(&args[1], env)?;
    let slope = eval(&args[2], env)?;
    let len = eval(&args[3], env)?;
    let expand = const_number(&args[4], env).unwrap_or(0.0).round() as i32;
    let last = env.len.saturating_sub(1);
    let mut segments = Vec::new();
    for index in 0..env.len {
        if !flag_on(cond.get(index).copied().flatten()) {
            continue;
        }
        let (Some(price), Some(step), Some(span)) = (
            data.get(index).copied().flatten(),
            slope.get(index).copied().flatten(),
            len.get(index).copied().flatten(),
        ) else {
            continue;
        };
        if !price.is_finite() || !step.is_finite() || !span.is_finite() {
            continue;
        }
        let bars = span.round() as i32;
        let (left, right) = if name == "DRAWSL1" {
            if bars <= 0 {
                match expand {
                    1 => (0, index),
                    2 => (0, last),
                    _ => (index, last),
                }
            } else {
                match expand {
                    1 => (index.saturating_sub(bars as usize), index),
                    2 => (
                        index.saturating_sub(bars as usize),
                        (index + bars as usize).min(last),
                    ),
                    _ => (index, (index + bars as usize).min(last)),
                }
            }
        } else if bars <= 0 {
            continue;
        } else {
            let reach = bars as usize;
            match expand {
                1 => (index.saturating_sub(reach), index),
                2 => (index, (index + reach).min(last)),
                3 => (
                    index.saturating_sub(reach),
                    (index + reach).min(last),
                ),
                _ => (index, (index + reach).min(last)),
            }
        };
        if left == right {
            continue;
        }
        let y_at = |bar: usize| price + step * (bar as f64 - index as f64);
        segments.push((left, y_at(left), right, y_at(right)));
    }
    Ok(segments)
}

fn offset_at(series: &[Option<f64>], index: usize) -> Option<usize> {
    let value = series.get(index).copied().flatten()?;
    if !value.is_finite() || value < 0.0 {
        return None;
    }
    Some(value.round() as usize)
}

fn connect_offset_segments(
    len: usize,
    cond1: &[Option<f64>],
    price1: &[Option<f64>],
    back1: &[Option<f64>],
    cond2: &[Option<f64>],
    price2: &[Option<f64>],
    back2: &[Option<f64>],
    expand: bool,
) -> Vec<(usize, f64, usize, f64)> {
    let mut segments = Vec::new();
    let mut index = 0;
    while index < len {
        if !flag_on(cond1.get(index).copied().flatten()) {
            index += 1;
            continue;
        }
        let Some(back) = offset_at(back1, index) else {
            index += 1;
            continue;
        };
        let Some(start) = index.checked_sub(back) else {
            index += 1;
            continue;
        };
        let Some(y1) = price1.get(index).copied().flatten() else {
            index += 1;
            continue;
        };
        let mut next = index;
        while next < len && !flag_on(cond2.get(next).copied().flatten()) {
            next += 1;
        }
        if next >= len {
            break;
        }
        let Some(back_end) = offset_at(back2, next) else {
            index = next + 1;
            continue;
        };
        let Some(end) = next.checked_sub(back_end) else {
            index = next + 1;
            continue;
        };
        let Some(y2) = price2.get(next).copied().flatten() else {
            index = next + 1;
            continue;
        };
        if expand && end < len.saturating_sub(1) && end != start {
            let slope = (y2 - y1) / (end as isize - start as isize) as f64;
            let last = len - 1;
            segments.push((start, y1, last, y1 + slope * (last as isize - start as isize) as f64));
        } else {
            segments.push((start, y1, end, y2));
        }
        index = next + 1;
    }
    segments
}

fn connect_segments(
    len: usize,
    cond1: &[Option<f64>],
    price1: &[Option<f64>],
    back1: usize,
    cond2: &[Option<f64>],
    price2: &[Option<f64>],
    back2: usize,
    expand: bool,
    same_bar: bool,
) -> Vec<(usize, f64, usize, f64)> {
    let mut segments = Vec::new();
    let mut index = 0;
    while index < len {
        if !flag_on(cond1.get(index).copied().flatten()) {
            index += 1;
            continue;
        }
        let Some(start) = index.checked_sub(back1) else {
            index += 1;
            continue;
        };
        let Some(y1) = price1.get(index).copied().flatten() else {
            index += 1;
            continue;
        };
        let mut next = if same_bar { index } else { index + 1 };
        while next < len && !flag_on(cond2.get(next).copied().flatten()) {
            next += 1;
        }
        if next >= len {
            break;
        }
        let Some(end) = next.checked_sub(back2) else {
            index = next;
            continue;
        };
        let Some(y2) = price2.get(next).copied().flatten() else {
            index = next;
            continue;
        };
        if expand && end < len.saturating_sub(1) && end > start {
            let slope = (y2 - y1) / (end - start) as f64;
            let last = len - 1;
            segments.push((start, y1, last, y1 + slope * (last - start) as f64));
        } else {
            segments.push((start, y1, end, y2));
        }
        index = next;
    }
    segments
}

fn text_arg(expr: &Expr) -> Result<String, CoreError> {
    match expr {
        Expr::Text(text) => Ok(text.clone()),
        Expr::Number(value) => Ok(format!("{}", *value as i64)),
        Expr::Series(name) => Ok(name.clone()),
        _ => Err(CoreError::invalid("formula", "该参数需要字符串或代码")),
    }
}

fn eval_call(name: &str, args: &[Expr], env: &SeriesEnv) -> Result<Vec<Option<f64>>, CoreError> {
    if let Some(values) = eval_local_call(name, args, env)? {
        return Ok(values);
    }
    match name {
        "MA" | "EMA" | "HHV" | "LLV" | "REF" | "REFX" | "SUM" | "STD" | "STDP" | "AVEDEV"
        | "VAR" | "VARP" | "DEVSQ" | "HHVBARS" | "LLVBARS" => {
            if args.len() != 2 {
                return Err(CoreError::invalid("formula", format!("{name} 需要两个参数")));
            }
            let series = eval(&args[0], env)?;
            window_call_expr(name, &series, &args[1], env, true)
        }
        "SMA" => {
            if args.len() != 3 {
                return Err(CoreError::invalid("formula", "SMA 需要三个参数 (X,N,M)"));
            }
            let series = eval(&args[0], env)?;
            let period = const_period(&args[1], env)?;
            let weight = const_number(&args[2], env)?;
            indicator::sma_cn_option(&series, period, weight)
        }
        "CEILING" if args.len() == 2 => {
            let left = eval(&args[0], env)?;
            let right = eval(&args[1], env)?;
            zip_map(&left, &right, formula_ext::ceiling_xy)
        }
        "ABS" | "SQRT" | "LN" | "LOG10" | "EXP" | "SIN" | "COS" | "TAN" | "ASIN" | "ACOS"
        | "ATAN" | "FLOOR" | "CEILING" | "INTPART" | "FRACPART" | "SGN" | "SQUARE" | "CUBE" | "REVERSE"
        | "NOT" => {
            if args.len() != 1 {
                return Err(CoreError::invalid("formula", format!("{name} 需要一个参数")));
            }
            Ok(map_unary(name, &eval(&args[0], env)?))
        }
        "LOG" | "POW" | "MOD" => {
            if args.len() != 2 {
                return Err(CoreError::invalid("formula", format!("{name} 需要两个参数")));
            }
            let left = eval(&args[0], env)?;
            let right = eval(&args[1], env)?;
            zip_map(&left, &right, |a, b| map_binary(name, a, b))
        }
        "MAX" | "MIN" => {
            if args.len() != 2 {
                return Err(CoreError::invalid("formula", format!("{name} 需要两个参数")));
            }
            let left = eval(&args[0], env)?;
            let right = eval(&args[1], env)?;
            zip_map(&left, &right, |a, b| {
                Some(if name == "MAX" { a.max(b) } else { a.min(b) })
            })
        }
        "CROSS" | "CROSSUP" => cross_series(args, env, true),
        "CROSSDOWN" => cross_series(args, env, false),
        "IF" | "IFELSE" => {
            if args.len() != 3 {
                return Err(CoreError::invalid("formula", format!("{name} 需要三个参数")));
            }
            let cond = eval(&args[0], env)?;
            let yes = eval(&args[1], env)?;
            let no = eval(&args[2], env)?;
            Ok(cond
                .into_iter()
                .zip(yes)
                .zip(no)
                .map(|((cond, yes), no)| match cond {
                    Some(value) if value != 0.0 => yes,
                    Some(_) => no,
                    None => None,
                })
                .collect())
        }
        "BETWEEN" => {
            if args.len() != 3 {
                return Err(CoreError::invalid("formula", "BETWEEN 需要三个参数"));
            }
            let value = eval(&args[0], env)?;
            let low = eval(&args[1], env)?;
            let high = eval(&args[2], env)?;
            Ok(value
                .into_iter()
                .zip(low)
                .zip(high)
                .map(|((value, low), high)| match (value, low, high) {
                    (Some(v), Some(a), Some(b)) => {
                        let lo = a.min(b);
                        let hi = a.max(b);
                        Some(if (lo..=hi).contains(&v) { 1.0 } else { 0.0 })
                    }
                    _ => None,
                })
                .collect())
        }
        "COUNT" | "EXIST" | "EVERY" => {
            if args.len() != 2 {
                return Err(CoreError::invalid("formula", format!("{name} 需要两个参数")));
            }
            let cond = eval(&args[0], env)?;
            let periods = eval(&args[1], env)?;
            if let Some(period) = constant_period(&periods, true) {
                Ok(window_condition(name, &cond, period))
            } else {
                Ok(window_condition_var(name, &cond, &periods))
            }
        }
        "BARSLAST" => {
            if args.len() != 1 {
                return Err(CoreError::invalid("formula", "BARSLAST 需要一个参数"));
            }
            Ok(bars_last(&eval(&args[0], env)?))
        }
        "VALUEWHEN" => {
            if args.len() != 2 {
                return Err(CoreError::invalid("formula", "VALUEWHEN 需要两个参数"));
            }
            let cond = eval(&args[0], env)?;
            let values = eval(&args[1], env)?;
            Ok(value_when(&cond, &values))
        }
        "ISNULL" => {
            if args.len() != 1 {
                return Err(CoreError::invalid("formula", "ISNULL 需要一个参数"));
            }
            Ok(eval(&args[0], env)?
                .into_iter()
                .map(|value| Some(if value.is_none() { 1.0 } else { 0.0 }))
                .collect())
        }
        "BARSCOUNT" | "BARSLASTCOUNT" | "BARSSINCE" => {
            if args.len() != 1 {
                return Err(CoreError::invalid("formula", format!("{name} 需要一个参数")));
            }
            Ok(count_condition(name, &eval(&args[0], env)?))
        }
        "ROUND" => {
            if args.len() != 2 {
                return Err(CoreError::invalid("formula", "ROUND 需要两个参数"));
            }
            let series = eval(&args[0], env)?;
            let digits = const_number(&args[1], env)?;
            Ok(series
                .into_iter()
                .map(|value| value.map(|item| round_digits(item, digits)))
                .collect())
        }
        "RANGE" => {
            if args.len() != 3 {
                return Err(CoreError::invalid("formula", "RANGE 需要三个参数"));
            }
            let value = eval(&args[0], env)?;
            let low = eval(&args[1], env)?;
            let high = eval(&args[2], env)?;
            Ok(value
                .into_iter()
                .zip(low)
                .zip(high)
                .map(|((value, low), high)| match (value, low, high) {
                    (Some(x), Some(y), Some(z)) => Some(if x > y && x < z { 1.0 } else { 0.0 }),
                    _ => None,
                })
                .collect())
        }
        "LAST" => {
            if args.len() != 3 {
                return Err(CoreError::invalid("formula", "LAST 需要三个参数"));
            }
            let cond = eval(&args[0], env)?;
            let n1 = const_period(&args[1], env)?;
            let n2 = const_period(&args[2], env)?;
            Ok(last_condition(&cond, n1, n2))
        }
        "FILTER" => {
            if args.len() != 2 {
                return Err(CoreError::invalid("formula", "FILTER 需要两个参数"));
            }
            let cond = eval(&args[0], env)?;
            let period = const_period(&args[1], env)?;
            Ok(filter_condition(&cond, period))
        }
        "LONGCROSS" => {
            if args.len() != 3 {
                return Err(CoreError::invalid("formula", "LONGCROSS 需要三个参数"));
            }
            let left = eval(&args[0], env)?;
            let right = eval(&args[1], env)?;
            let period = const_period(&args[2], env)?;
            Ok(long_cross(&left, &right, period))
        }
        "DMA" => {
            if args.len() != 2 {
                return Err(CoreError::invalid("formula", "DMA 需要两个参数"));
            }
            Ok(dma_series(&eval(&args[0], env)?, &eval(&args[1], env)?))
        }
        "SLOPE" | "FORCAST" => {
            if args.len() != 2 {
                return Err(CoreError::invalid("formula", format!("{name} 需要两个参数")));
            }
            let series = eval(&args[0], env)?;
            let period = const_period(&args[1], env)?;
            Ok(linear_window(name, &series, period))
        }
        "TRMA" => {
            if args.len() != 2 {
                return Err(CoreError::invalid("formula", "TRMA 需要两个参数"));
            }
            let series = eval(&args[0], env)?;
            let period = const_period(&args[1], env)?;
            Ok(trma_series(&series, period)?)
        }
        "SUMBARS" => {
            if args.len() != 2 {
                return Err(CoreError::invalid("formula", "SUMBARS 需要两个参数"));
            }
            Ok(sum_bars(&eval(&args[0], env)?, &eval(&args[1], env)?))
        }
        "BACKSET" => {
            if args.len() != 2 {
                return Err(CoreError::invalid("formula", "BACKSET 需要两个参数"));
            }
            Ok(backset(&eval(&args[0], env)?, &eval(&args[1], env)?))
        }
        "SAR" => {
            if args.len() != 3 {
                return Err(CoreError::invalid("formula", "SAR 需要三个参数"));
            }
            let period = const_period(&args[0], env)?;
            let step = const_number(&args[1], env)?;
            let max = const_number(&args[2], env)?;
            Ok(sar_series(env, period, step, max))
        }
        "SAR1" => {
            if args.len() != 3 {
                return Err(CoreError::invalid("formula", "SAR1 需要三个参数"));
            }
            let period = const_period(&args[0], env)?;
            let step = const_number(&args[1], env)?;
            let max = const_number(&args[2], env)?;
            Ok(sar1_series(env, period, step, max))
        }
        "HV" | "LV" => {
            if args.len() != 2 {
                return Err(CoreError::invalid("formula", format!("{name} 需要两个参数")));
            }
            let series = eval(&args[0], env)?;
            let periods = eval(&args[1], env)?;
            if let Some(period) = constant_period(&periods, true) {
                Ok(prior_extreme(name, &series, period))
            } else {
                Ok(prior_extreme_var(name, &series, &periods))
            }
        }
        "HARMEAN" | "EMA2" | "TSMA" | "SMMA" | crate::local_values::VALUE_EMA_EXTENDED | "KURTOSIS" | "PERCENTILE" => {
            if name == "PERCENTILE" {
                if args.len() != 3 {
                    return Err(CoreError::invalid("formula", "PERCENTILE 需要三个参数"));
                }
                let series = eval(&args[0], env)?;
                let period = const_period(&args[1], env)?;
                let percent = const_number(&args[2], env)?;
                return Ok(percentile(&series, period, percent));
            }
            if args.len() != 2 {
                return Err(CoreError::invalid("formula", format!("{name} 需要两个参数")));
            }
            let series = eval(&args[0], env)?;
            let period = const_period(&args[1], env)?;
            Ok(match name {
                "HARMEAN" => harmean(&series, period),
                "EMA2" => ema2(&series, period),
                "TSMA" => tsma(&series, period),
                "SMMA" => smma(&series, period),
                crate::local_values::VALUE_EMA_EXTENDED => ema_extended(&series, period),
                _ => kurtosis(&series, period),
            })
        }
        "COVAR" | "COEFFICIENTR" | "CORRELATION" => {
            if args.len() != 3 {
                return Err(CoreError::invalid("formula", format!("{name} 需要三个参数")));
            }
            let left = eval(&args[0], env)?;
            let right = eval(&args[1], env)?;
            let period = const_period(&args[2], env)?;
            Ok(pair_stat(name, &left, &right, period))
        }
        crate::local_values::VALUE_REF_EXTENDED => {
            if args.len() != 2 {
                return Err(CoreError::invalid("formula", crate::local_values::VALUE_REF_EXTENDED_2));
            }
            Ok(ref_extended(&eval(&args[0], env)?, &eval(&args[1], env)?))
        }
        "NEWHBARS" | "NEWLBARS" => {
            if args.len() != 2 {
                return Err(CoreError::invalid("formula", format!("{name} 需要两个参数")));
            }
            let series = eval(&args[0], env)?;
            let nth = const_period(&args[1], env)?;
            Ok(new_bars(name, &series, nth))
        }
        "BARSSINCEN" => {
            if args.len() != 2 {
                return Err(CoreError::invalid("formula", "BARSSINCEN 需要两个参数"));
            }
            let cond = eval(&args[0], env)?;
            let period = const_period(&args[1], env)?;
            Ok(bars_since_n(&cond, period))
        }
        "MAX1" | "MIN1" | "MV" => {
            if !(2..=16).contains(&args.len()) {
                return Err(CoreError::invalid("formula", format!("{name} 需要 2 到 16 个参数")));
            }
            let mut cols = Vec::new();
            for arg in args {
                cols.push(eval(arg, env)?);
            }
            Ok(row_stat(name, &cols))
        }
        "WINNER" => {
            if args.len() != 1 {
                return Err(CoreError::invalid("formula", "WINNER 需要一个参数"));
            }
            if env.period != Period::Day {
                return Err(CoreError::not_implemented(
                    "formula",
                    "WINNER 仅对日线分析周期有效",
                ));
            }
            Ok(winner(env, &eval(&args[0], env)?))
        }
        "COST" => {
            if args.len() != 1 {
                return Err(CoreError::invalid("formula", "COST 需要一个参数"));
            }
            if env.period != Period::Day {
                return Err(CoreError::not_implemented(
                    "formula",
                    "COST 仅对日线分析周期有效",
                ));
            }
            Ok(cost(env, &eval(&args[0], env)?))
        }
        "ZIGZAG" => {
            if args.len() != 3 {
                return Err(CoreError::invalid("formula", "ZIGZAG 需要三个参数"));
            }
            let series = eval(&args[0], env)?;
            let threshold = const_number(&args[1], env)?;
            let kind = const_number(&args[2], env)?;
            Ok(zigzag_line(&series, threshold, kind != 0.0))
        }
        "PEAK" | "TROUGH" | "PEAKBARS" | "TROUGHBARS" => {
            if args.len() != 4 {
                return Err(CoreError::invalid("formula", format!("{name} 需要四个参数")));
            }
            let series = eval(&args[0], env)?;
            let threshold = const_number(&args[1], env)?;
            let which = const_period(&args[2], env)?;
            let kind = const_number(&args[3], env)?;
            let want_peak = name == "PEAK" || name == "PEAKBARS";
            let bars_mode = name == "PEAKBARS" || name == "TROUGHBARS";
            Ok(zigzag_pivot(&series, threshold, kind != 0.0, which, want_peak, bars_mode))
        }
        other => Err(CoreError::not_implemented(
            "formula",
            "该系统函数尚未按麦语言目录实现",
        )
        .with_name(other)),
    }
}

fn map_unary(name: &str, series: &[Option<f64>]) -> Vec<Option<f64>> {
    series
        .iter()
        .map(|value| {
            let Some(x) = *value else { return None };
            match name {
                "ABS" => Some(x.abs()),
                "REVERSE" => Some(-x),
                "SQUARE" => Some(x * x),
                "CUBE" => Some(x * x * x),
                "SGN" => Some(if x > 0.0 {
                    1.0
                } else if x < 0.0 {
                    -1.0
                } else {
                    0.0
                }),
                "SQRT" => if x >= 0.0 { Some(x.sqrt()) } else { None },
                "LN" => if x > 0.0 { Some(x.ln()) } else { None },
                "LOG10" => if x > 0.0 { Some(x.log10()) } else { None },
                "EXP" => {
                    let y = x.exp();
                    if y.is_finite() { Some(y) } else { None }
                }
                "SIN" => Some(x.sin()),
                "COS" => Some(x.cos()),
                "TAN" => {
                    let y = x.tan();
                    if y.is_finite() { Some(y) } else { None }
                }
                "ASIN" => if (-1.0..=1.0).contains(&x) {
                    Some(x.asin())
                } else {
                    None
                },
                "ACOS" => if (-1.0..=1.0).contains(&x) {
                    Some(x.acos())
                } else {
                    None
                },
                "ATAN" => Some(x.atan()),
                "FLOOR" => Some(x.floor()),
                "CEILING" => Some(x.ceil()),
                "INTPART" => Some(x.trunc()),
                "FRACPART" => Some(x - x.trunc()),
                "NOT" => Some(if x == 0.0 { 1.0 } else { 0.0 }),
                _ => None,
            }
        })
        .collect()
}

fn map_binary(name: &str, a: f64, b: f64) -> Option<f64> {
    match name {
        "LOG" => {
            if a > 0.0 && b > 0.0 && b != 1.0 {
                Some(a.log(b))
            } else {
                None
            }
        }
        "POW" => {
            let y = a.powf(b);
            if y.is_finite() { Some(y) } else { None }
        }
        "MOD" => {
            if b == 0.0 {
                None
            } else {
                Some(a % b)
            }
        }
        _ => None,
    }
}

fn cross_series(
    args: &[Expr],
    env: &SeriesEnv,
    up: bool,
) -> Result<Vec<Option<f64>>, CoreError> {
    if args.len() != 2 {
        return Err(CoreError::invalid(
            "formula",
            if up {
                "CROSS/CROSSUP 需要两个参数"
            } else {
                "CROSSDOWN 需要两个参数"
            },
        ));
    }
    let left = eval(&args[0], env)?;
    let right = eval(&args[1], env)?;
    let mut out = vec![None; left.len()];
    for index in 1..left.len() {
        if let (Some(prev_a), Some(prev_b), Some(a), Some(b)) =
            (left[index - 1], right[index - 1], left[index], right[index])
        {
            let hit = if up {
                prev_a <= prev_b && a > b
            } else {
                prev_a >= prev_b && a < b
            };
            out[index] = Some(if hit { 1.0 } else { 0.0 });
        }
    }
    Ok(out)
}

fn linear_window(name: &str, series: &[Option<f64>], period: usize) -> Vec<Option<f64>> {
    let mut out = vec![None; series.len()];
    if period == 0 {
        return out;
    }
    for index in 0..series.len() {
        if index + 1 < period {
            continue;
        }
        let window = &series[index + 1 - period..=index];
        if window.iter().any(|value| value.is_none()) {
            continue;
        }
        let n = period as f64;
        let mut sum_i = 0.0;
        let mut sum_y = 0.0;
        let mut sum_iy = 0.0;
        let mut sum_ii = 0.0;
        for (offset, value) in window.iter().enumerate() {
            let i = (offset + 1) as f64;
            let y = value.unwrap();
            sum_i += i;
            sum_y += y;
            sum_iy += i * y;
            sum_ii += i * i;
        }
        let denom = sum_ii - sum_i * sum_i / n;
        if denom == 0.0 {
            continue;
        }
        let slope = (sum_iy - sum_i * sum_y / n) / denom;
        if name == "SLOPE" {
            out[index] = Some(slope);
        } else {
            let intercept = sum_y / n - slope * (sum_i / n);
            out[index] = Some(intercept + slope * n);
        }
    }
    out
}

fn trma_series(series: &[Option<f64>], period: usize) -> Result<Vec<Option<f64>>, CoreError> {
    let (first, second) = if period % 2 == 0 {
        (period / 2, period / 2 + 1)
    } else {
        ((period + 1) / 2, (period + 1) / 2)
    };
    let inner = window_call("MA", series, first)?;
    window_call("MA", &inner, second)
}

fn sum_bars(series: &[Option<f64>], target: &[Option<f64>]) -> Vec<Option<f64>> {
    let mut out = vec![None; series.len()];
    for index in 0..series.len() {
        let Some(need) = target[index] else { continue };
        let mut total = 0.0;
        let mut count = 0.0;
        let mut found = false;
        for prev in (0..=index).rev() {
            let Some(value) = series[prev] else { break };
            total += value;
            count += 1.0;
            if total >= need {
                found = true;
                break;
            }
        }
        if found {
            out[index] = Some(count);
        }
    }
    out
}

fn backset(cond: &[Option<f64>], period: &[Option<f64>]) -> Vec<Option<f64>> {
    let mut out = vec![Some(0.0); cond.len()];
    for index in 0..cond.len() {
        let (Some(flag), Some(n)) = (cond[index], period[index]) else {
            continue;
        };
        if n <= 0.0 || n.fract() != 0.0 {
            continue;
        }
        if flag == 0.0 {
            continue;
        }
        let span = n as usize;
        let start = index + 1 - span.min(index + 1);
        for slot in start..=index {
            if out[slot].is_some() {
                out[slot] = Some(1.0);
            }
        }
    }
    out
}

fn sar_series(env: &SeriesEnv, period: usize, step: f64, max: f64) -> Vec<Option<f64>> {
    let mut out = vec![None; env.len];
    if period == 0 || env.len < period || !(step > 0.0 && max > 0.0) {
        return out;
    }
    let start = period - 1;
    let mut up = env.close[start] >= env.close[0];
    let mut sar = if up {
        env.low[..=start].iter().copied().fold(f64::INFINITY, f64::min)
    } else {
        env.high[..=start].iter().copied().fold(f64::NEG_INFINITY, f64::max)
    };
    let mut ep = if up {
        env.high[start]
    } else {
        env.low[start]
    };
    let mut af = step;
    out[start] = Some(if up { sar } else { -sar.abs() });
    for index in (start + 1)..env.len {
        sar += af * (ep - sar);
        if up {
            if env.low[index] < sar {
                up = false;
                sar = ep;
                ep = env.low[index];
                af = step;
            } else {
                if env.high[index] > ep {
                    ep = env.high[index];
                    af = (af + step).min(max);
                }
            }
        } else if env.high[index] > sar {
            up = true;
            sar = ep;
            ep = env.high[index];
            af = step;
        } else if env.low[index] < ep {
            ep = env.low[index];
            af = (af + step).min(max);
        }
        out[index] = Some(if up { sar.abs() } else { -sar.abs() });
    }
    out
}

fn filter_condition(cond: &[Option<f64>], period: usize) -> Vec<Option<f64>> {
    let mut out = vec![None; cond.len()];
    let mut suppress_until = None;
    for (index, value) in cond.iter().enumerate() {
        let Some(number) = *value else {
            continue;
        };
        if suppress_until.is_some_and(|until| index <= until) {
            out[index] = Some(0.0);
            continue;
        }
        if number != 0.0 {
            out[index] = Some(1.0);
            suppress_until = Some(index + period);
        } else {
            out[index] = Some(0.0);
        }
    }
    out
}

fn long_cross(left: &[Option<f64>], right: &[Option<f64>], period: usize) -> Vec<Option<f64>> {
    if left.len() != right.len() {
        return vec![None; left.len().max(right.len())];
    }
    let mut out = vec![None; left.len()];
    for index in period..left.len() {
        let mut ready = true;
        for prev in index - period..index {
            match (left[prev], right[prev]) {
                (Some(a), Some(b)) if a < b => {}
                (Some(_), Some(_)) => {
                    ready = false;
                    break;
                }
                _ => {
                    ready = false;
                    break;
                }
            }
        }
        if !ready {
            if (index - period..index).all(|prev| left[prev].is_some() && right[prev].is_some())
                && left[index].is_some()
                && right[index].is_some()
            {
                out[index] = Some(0.0);
            }
            continue;
        }
        if let (Some(a), Some(b)) = (left[index], right[index]) {
            out[index] = Some(if a > b { 1.0 } else { 0.0 });
        }
    }
    out
}

fn dma_series(series: &[Option<f64>], alpha: &[Option<f64>]) -> Vec<Option<f64>> {
    if series.len() != alpha.len() {
        return vec![None; series.len().max(alpha.len())];
    }
    let mut out = vec![None; series.len()];
    let mut prev = None;
    for index in 0..series.len() {
        let (Some(x), Some(a)) = (series[index], alpha[index]) else {
            prev = None;
            continue;
        };
        if !(a > 0.0 && a < 1.0) {
            prev = None;
            continue;
        }
        let value = match prev {
            Some(last) => last * (1.0 - a) + x * a,
            None => x,
        };
        out[index] = Some(value);
        prev = Some(value);
    }
    out
}

fn window_condition(name: &str, cond: &[Option<f64>], period: usize) -> Vec<Option<f64>> {
    condition_windows(name, cond, |_| Some(period))
}

/// `COUNT`, `EXIST` and `EVERY` over the window each bar asks for. A period of 0 starts at the first bar.
fn condition_windows(
    name: &str,
    cond: &[Option<f64>],
    period_at: impl Fn(usize) -> Option<usize>,
) -> Vec<Option<f64>> {
    // `held[i]` counts the bars before `i` on which the condition holds.
    let mut held = Vec::with_capacity(cond.len() + 1);
    let mut total = 0usize;
    held.push(total);
    for value in cond {
        total += usize::from(flag_on(*value));
        held.push(total);
    }
    (0..cond.len())
        .map(|index| {
            let period = period_at(index)?;
            let start = if period == 0 { 0 } else { (index + 1).checked_sub(period)? };
            let truths = held[index + 1] - held[start];
            let on = |pass: bool| if pass { 1.0 } else { 0.0 };
            Some(match name {
                "COUNT" => truths as f64,
                "EXIST" => on(truths > 0),
                "EVERY" => on(truths == index + 1 - start),
                _ => 0.0,
            })
        })
        .collect()
}

/// Highest or lowest value of any window in constant time, so that a window that grows with
/// the chart does not make a formula quadratic in the number of bars.
struct WindowExtremes {
    /// `levels[k][i]` covers the `2^k` bars from `i`.
    levels: Vec<Vec<f64>>,
    /// `gaps[i]` counts the missing values before `i`.
    gaps: Vec<usize>,
    pick: fn(f64, f64) -> f64,
}

impl WindowExtremes {
    fn new(series: &[Option<f64>], highest: bool) -> Self {
        let (pick, none): (fn(f64, f64) -> f64, f64) =
            if highest { (f64::max, f64::NEG_INFINITY) } else { (f64::min, f64::INFINITY) };
        let mut gaps = Vec::with_capacity(series.len() + 1);
        let mut missing = 0usize;
        gaps.push(missing);
        for value in series {
            missing += usize::from(value.is_none());
            gaps.push(missing);
        }
        let mut levels = vec![series.iter().map(|value| pick(none, value.unwrap_or(none))).collect::<Vec<f64>>()];
        let mut half = 1;
        while half * 2 <= series.len() {
            let below = &levels[levels.len() - 1];
            let next = (0..=series.len() - half * 2).map(|index| pick(below[index], below[index + half])).collect();
            levels.push(next);
            half *= 2;
        }
        Self { levels, gaps, pick }
    }

    /// The extreme of `start..end`. `None` when the window is empty or a value in it is missing.
    fn of(&self, start: usize, end: usize) -> Option<f64> {
        if start >= end || self.gaps[end] != self.gaps[start] {
            return None;
        }
        let level = (end - start).ilog2() as usize;
        let values = &self.levels[level];
        Some((self.pick)(values[start], values[end - (1 << level)]))
    }
}

fn count_condition(name: &str, cond: &[Option<f64>]) -> Vec<Option<f64>> {
    let mut first_valid = None;
    let mut first_true = None;
    let mut out = Vec::with_capacity(cond.len());
    for (index, value) in cond.iter().enumerate() {
        if first_valid.is_none() && value.is_some() {
            first_valid = Some(index);
        }
        let truth = matches!(value, Some(item) if *item != 0.0);
        if truth && first_true.is_none() {
            first_true = Some(index);
        }
        let item = match name {
            "BARSCOUNT" => first_valid.map(|start| (index - start) as f64),
            "BARSSINCE" => first_true.map(|start| (index - start) as f64),
            "BARSLASTCOUNT" => {
                if !truth {
                    Some(0.0)
                } else {
                    let mut count = 0.0;
                    for prev in (0..=index).rev() {
                        if matches!(cond[prev], Some(item) if item != 0.0) {
                            count += 1.0;
                        } else {
                            break;
                        }
                    }
                    Some(count)
                }
            }
            _ => None,
        };
        out.push(item);
    }
    out
}

fn last_condition(cond: &[Option<f64>], n1: usize, n2: usize) -> Vec<Option<f64>> {
    let (far, near) = if n1 >= n2 { (n1, n2) } else { (n2, n1) };
    (0..cond.len())
        .map(|index| {
            if index < far {
                return Some(0.0);
            }
            let start = index - far;
            let end = index - near;
            let ok = (start..=end).all(|slot| matches!(cond[slot], Some(value) if value != 0.0));
            Some(if ok { 1.0 } else { 0.0 })
        })
        .collect()
}

fn round_digits(value: f64, digits: f64) -> f64 {
    let digits = digits.trunc() as i32;
    let factor = 10f64.powi(digits);
    if !factor.is_finite() || factor == 0.0 {
        return value;
    }
    (value * factor).round() / factor
}

fn bars_last(cond: &[Option<f64>]) -> Vec<Option<f64>> {
    let mut out = vec![None; cond.len()];
    let mut last_true: Option<usize> = None;
    for (index, value) in cond.iter().enumerate() {
        if let Some(number) = value {
            if *number != 0.0 {
                last_true = Some(index);
                out[index] = Some(0.0);
            } else if let Some(hit) = last_true {
                out[index] = Some((index - hit) as f64);
            }
        }
    }
    out
}

fn value_when(cond: &[Option<f64>], values: &[Option<f64>]) -> Vec<Option<f64>> {
    let mut out = vec![None; cond.len()];
    let mut last: Option<f64> = None;
    for index in 0..cond.len() {
        if let (Some(flag), Some(value)) = (cond[index], values[index]) {
            if flag != 0.0 {
                last = Some(value);
            }
        }
        out[index] = last;
    }
    out
}

trait WithName {
    fn with_name(self, name: &str) -> Self;
}

impl WithName for CoreError {
    fn with_name(self, name: &str) -> Self {
        match self {
            CoreError::NotImplemented { module, .. } => CoreError::invalid(
                module,
                format!("系统函数 {name} 尚未实现"),
            ),
            other => other,
        }
    }
}

fn const_period(expr: &Expr, env: &SeriesEnv) -> Result<usize, CoreError> {
    let value = const_number(expr, env)?;
    if value < 1.0 || value.fract() != 0.0 {
        return Err(CoreError::invalid("formula", "周期必须是正整数常数"));
    }
    Ok(value as usize)
}

fn const_period_allow_zero(expr: &Expr, env: &SeriesEnv) -> Result<usize, CoreError> {
    let value = const_number(expr, env)?;
    if value < 0.0 || value.fract() != 0.0 {
        return Err(CoreError::invalid("formula", "周期必须是非负整数常数"));
    }
    Ok(value as usize)
}

fn const_number(expr: &Expr, env: &SeriesEnv) -> Result<f64, CoreError> {
    let values = eval(expr, env)?;
    let Some(Some(value)) = values.first().copied() else {
        return Err(CoreError::invalid("formula", "参数必须是常数"));
    };
    if values.iter().any(|item| *item != Some(value)) || !value.is_finite() {
        return Err(CoreError::invalid("formula", "参数必须是有限常数"));
    }
    Ok(value)
}

fn constant_period(values: &[Option<f64>], allow_zero: bool) -> Option<usize> {
    let first = values.iter().copied().flatten().next()?;
    if values.iter().any(|item| *item != Some(first)) || !first.is_finite() {
        return None;
    }
    if first.fract() != 0.0 {
        return None;
    }
    if allow_zero {
        if first < 0.0 {
            return None;
        }
    } else if first < 1.0 {
        return None;
    }
    Some(first as usize)
}

fn period_usize(value: Option<f64>, allow_zero: bool) -> Option<usize> {
    let value = value?;
    if !value.is_finite() || value.fract() != 0.0 {
        return None;
    }
    if allow_zero {
        if value < 0.0 {
            return None;
        }
    } else if value < 1.0 {
        return None;
    }
    Some(value as usize)
}

fn window_call_expr(
    name: &str,
    series: &[Option<f64>],
    period_expr: &Expr,
    env: &SeriesEnv,
    allow_zero: bool,
) -> Result<Vec<Option<f64>>, CoreError> {
    let periods = eval(period_expr, env)?;
    if let Some(period) = constant_period(&periods, allow_zero) {
        return window_call(name, series, period);
    }
    let extremes = matches!(name, "HHV" | "LLV").then(|| WindowExtremes::new(series, name == "HHV"));
    let from_first = matches!(name, "HHV" | "LLV" | "SUM").then(|| since_first(name, series));
    let mut out = vec![None; series.len()];
    for index in 0..series.len() {
        let Some(period) = period_usize(periods.get(index).copied().flatten(), allow_zero) else {
            continue;
        };
        if name == "REF" {
            if index >= period {
                out[index] = series[index - period];
            }
            continue;
        }
        if period == 0 {
            if let Some(values) = &from_first {
                out[index] = values[index];
            }
            continue;
        }
        if index + 1 < period {
            continue;
        }
        if let Some(extremes) = &extremes {
            out[index] = extremes.of(index + 1 - period, index + 1);
            continue;
        }
        let window = &series[index + 1 - period..=index];
        if window.iter().any(|value| value.is_none()) {
            continue;
        }
        let numbers: Vec<f64> = window.iter().map(|value| value.unwrap()).collect();
        out[index] = Some(match name {
            "MA" => numbers.iter().sum::<f64>() / period as f64,
            "SUM" => numbers.iter().sum(),
            _ => {
                let single = window_call(name, series, period)?;
                return Ok(single);
            }
        });
    }
    Ok(out)
}

fn window_condition_var(name: &str, cond: &[Option<f64>], periods: &[Option<f64>]) -> Vec<Option<f64>> {
    condition_windows(name, cond, |index| period_usize(periods.get(index).copied().flatten(), true))
}

fn prior_extreme_var(name: &str, series: &[Option<f64>], periods: &[Option<f64>]) -> Vec<Option<f64>> {
    prior_windows(name, series, |index| period_usize(periods.get(index).copied().flatten(), true))
}

/// `HV` and `LV`: the extreme of the bars before each bar. A period of 0 starts at the first bar.
fn prior_windows(
    name: &str,
    series: &[Option<f64>],
    period_at: impl Fn(usize) -> Option<usize>,
) -> Vec<Option<f64>> {
    let extremes = WindowExtremes::new(series, name == "HV");
    (0..series.len())
        .map(|index| {
            let period = period_at(index)?;
            extremes.of(if period == 0 { 0 } else { index.saturating_sub(period) }, index)
        })
        .collect()
}

/// `HHV`, `LLV` and `SUM` with N=0: each bar from the first valid value on.
fn since_first(name: &str, series: &[Option<f64>]) -> Vec<Option<f64>> {
    let mut acc: Option<f64> = None;
    series
        .iter()
        .map(|value| {
            let number = (*value)?;
            acc = Some(match (name, acc) {
                ("HHV", Some(prev)) => prev.max(number),
                ("LLV", Some(prev)) => prev.min(number),
                ("SUM", Some(prev)) => prev + number,
                _ => number,
            });
            acc
        })
        .collect()
}

fn window_call(name: &str, series: &[Option<f64>], period: usize) -> Result<Vec<Option<f64>>, CoreError> {
    if series.iter().any(|value| value.is_none()) && name != "REF" {
        // Warmup from an inner series stays missing until every window value exists.
    }
    if period == 0 {
        if matches!(name, "HHV" | "LLV" | "SUM") {
            return Ok(since_first(name, series));
        }
        return Ok(vec![None; series.len()]);
    }
    let mut out = vec![None; series.len()];
    match name {
        "HHV" | "LLV" => {
            let extremes = WindowExtremes::new(series, name == "HHV");
            for index in period - 1..series.len() {
                out[index] = extremes.of(index + 1 - period, index + 1);
            }
        }
        "MA" | "SUM" | "STD" | "STDP" | "AVEDEV" | "VAR" | "VARP" | "DEVSQ"
        | "HHVBARS" | "LLVBARS" => {
            if matches!(name, "STD" | "VAR") && period < 2 {
                return Err(CoreError::invalid("formula", format!("{name} 需要 N >= 2")));
            }
            for index in 0..series.len() {
                if index + 1 < period {
                    continue;
                }
                let window = &series[index + 1 - period..=index];
                if window.iter().any(|value| value.is_none()) {
                    continue;
                }
                let numbers: Vec<f64> = window.iter().map(|value| value.unwrap()).collect();
                out[index] = Some(match name {
                    "MA" => numbers.iter().sum::<f64>() / period as f64,
                    "SUM" => numbers.iter().sum(),
                    "STD" => {
                        let mean = numbers.iter().sum::<f64>() / period as f64;
                        let var = numbers
                            .iter()
                            .map(|value| {
                                let delta = *value - mean;
                                delta * delta
                            })
                            .sum::<f64>()
                            / (period as f64 - 1.0);
                        var.sqrt()
                    }
                    "STDP" => {
                        let mean = numbers.iter().sum::<f64>() / period as f64;
                        let var = numbers
                            .iter()
                            .map(|value| {
                                let delta = *value - mean;
                                delta * delta
                            })
                            .sum::<f64>()
                            / period as f64;
                        var.sqrt()
                    }
                    "VAR" => {
                        let mean = numbers.iter().sum::<f64>() / period as f64;
                        numbers
                            .iter()
                            .map(|value| {
                                let delta = *value - mean;
                                delta * delta
                            })
                            .sum::<f64>()
                            / (period as f64 - 1.0)
                    }
                    "VARP" => {
                        let mean = numbers.iter().sum::<f64>() / period as f64;
                        numbers
                            .iter()
                            .map(|value| {
                                let delta = *value - mean;
                                delta * delta
                            })
                            .sum::<f64>()
                            / period as f64
                    }
                    "DEVSQ" => {
                        let mean = numbers.iter().sum::<f64>() / period as f64;
                        numbers
                            .iter()
                            .map(|value| {
                                let delta = *value - mean;
                                delta * delta
                            })
                            .sum::<f64>()
                    }
                    "AVEDEV" => {
                        let mean = numbers.iter().sum::<f64>() / period as f64;
                        numbers.iter().map(|value| (*value - mean).abs()).sum::<f64>()
                            / period as f64
                    }
                    "HHVBARS" => {
                        let mut best = 0usize;
                        let mut peak = f64::NEG_INFINITY;
                        for (offset, value) in numbers.iter().enumerate() {
                            if *value >= peak {
                                peak = *value;
                                best = offset;
                            }
                        }
                        (period - 1 - best) as f64
                    }
                    "LLVBARS" => {
                        let mut best = 0usize;
                        let mut trough = f64::INFINITY;
                        for (offset, value) in numbers.iter().enumerate() {
                            if *value <= trough {
                                trough = *value;
                                best = offset;
                            }
                        }
                        (period - 1 - best) as f64
                    }
                    _ => unreachable!(),
                });
            }
        }
        "EMA" => {
            let mut compact = Vec::new();
            let mut start = None;
            for (index, value) in series.iter().enumerate() {
                if let Some(number) = value {
                    if start.is_none() {
                        start = Some(index);
                    }
                    compact.push(*number);
                } else if start.is_some() {
                    return Err(CoreError::invalid("formula", "EMA 输入中间出现空值"));
                }
            }
            if let Some(start) = start {
                let smoothed = indicator::ema(&compact, period)?;
                for (offset, value) in smoothed.into_iter().enumerate() {
                    out[start + offset] = value;
                }
            }
        }
        "REF" => {
            for index in period..series.len() {
                out[index] = series[index - period];
            }
        }
        "REFX" => {
            // Future reference: X of N bars ahead. Tail stays empty.
            for index in 0..series.len() {
                let ahead = index + period;
                if ahead < series.len() {
                    out[index] = series[ahead];
                }
            }
        }
        _ => {}
    }
    Ok(out)
}

fn prior_extreme(name: &str, series: &[Option<f64>], period: usize) -> Vec<Option<f64>> {
    prior_windows(name, series, |_| Some(period))
}

fn harmean(series: &[Option<f64>], period: usize) -> Vec<Option<f64>> {
    let mut out = vec![None; series.len()];
    for index in 0..series.len() {
        if index + 1 < period {
            continue;
        }
        let window = &series[index + 1 - period..=index];
        if window.iter().any(|value| value.is_none_or(|item| item == 0.0)) {
            continue;
        }
        let sum: f64 = window.iter().map(|value| 1.0 / value.unwrap()).sum();
        out[index] = Some(period as f64 / sum);
    }
    out
}

fn ema2(series: &[Option<f64>], period: usize) -> Vec<Option<f64>> {
    let mut out = vec![None; series.len()];
    let denom = (period * (period + 1) / 2) as f64;
    for index in 0..series.len() {
        if index + 1 < period {
            continue;
        }
        let window = &series[index + 1 - period..=index];
        if window.iter().any(|value| value.is_none()) {
            continue;
        }
        let mut sum = 0.0;
        for (offset, value) in window.iter().enumerate() {
            let weight = (offset + 1) as f64;
            sum += weight * value.unwrap();
        }
        out[index] = Some(sum / denom);
    }
    out
}

fn tsma(series: &[Option<f64>], period: usize) -> Vec<Option<f64>> {
    let mut out = vec![None; series.len()];
    for index in 0..series.len() {
        if index + 1 < period {
            continue;
        }
        let window = &series[index + 1 - period..=index];
        if window.iter().any(|value| value.is_none()) {
            continue;
        }
        let n = period as f64;
        let mut sum_i = 0.0;
        let mut sum_y = 0.0;
        let mut sum_iy = 0.0;
        let mut sum_ii = 0.0;
        for (offset, value) in window.iter().enumerate() {
            let i = (offset + 1) as f64;
            let y = value.unwrap();
            sum_i += i;
            sum_y += y;
            sum_iy += i * y;
            sum_ii += i * i;
        }
        let denom = sum_ii - sum_i * sum_i / n;
        if denom == 0.0 {
            continue;
        }
        let slope = (sum_iy - sum_i * sum_y / n) / denom;
        let intercept = sum_y / n - slope * (sum_i / n);
        out[index] = Some(intercept + slope * n + slope);
    }
    out
}

fn smma(series: &[Option<f64>], period: usize) -> Vec<Option<f64>> {
    let mut out = vec![None; series.len()];
    let mut prev = None;
    for index in 0..series.len() {
        let Some(value) = series[index] else {
            prev = None;
            continue;
        };
        if let Some(last) = prev {
            let next = (last * (period as f64 - 1.0) + value) / period as f64;
            out[index] = Some(next);
            prev = Some(next);
            continue;
        }
        if index + 1 < period {
            continue;
        }
        let window = &series[index + 1 - period..=index];
        if window.iter().any(|item| item.is_none()) {
            continue;
        }
        let seed = window.iter().map(|item| item.unwrap()).sum::<f64>() / period as f64;
        out[index] = Some(seed);
        prev = Some(seed);
    }
    out
}

fn ema_extended(series: &[Option<f64>], period: usize) -> Vec<Option<f64>> {
    let mut out = vec![None; series.len()];
    let alpha = 2.0 / (period as f64 + 1.0);
    let mut prev = None;
    for index in 0..series.len() {
        let Some(value) = series[index] else {
            prev = None;
            continue;
        };
        let next = match prev {
            Some(last) => alpha * value + (1.0 - alpha) * last,
            None => value,
        };
        prev = Some(next);
        if index + 1 >= period {
            out[index] = Some(next);
        }
    }
    out
}

fn pair_stat(name: &str, left: &[Option<f64>], right: &[Option<f64>], period: usize) -> Vec<Option<f64>> {
    let mut out = vec![None; left.len().min(right.len())];
    if matches!(name, "COEFFICIENTR" | "CORRELATION") && period < 2 {
        return out;
    }
    for index in 0..out.len() {
        if index + 1 < period {
            continue;
        }
        let xs = &left[index + 1 - period..=index];
        let ys = &right[index + 1 - period..=index];
        if xs.iter().chain(ys).any(|value| value.is_none()) {
            continue;
        }
        let n = period as f64;
        let mean_x = xs.iter().map(|value| value.unwrap()).sum::<f64>() / n;
        let mean_y = ys.iter().map(|value| value.unwrap()).sum::<f64>() / n;
        let mut cov = 0.0;
        let mut var_x = 0.0;
        let mut var_y = 0.0;
        for (x, y) in xs.iter().zip(ys) {
            let dx = x.unwrap() - mean_x;
            let dy = y.unwrap() - mean_y;
            cov += dx * dy;
            var_x += dx * dx;
            var_y += dy * dy;
        }
        if name == "COVAR" {
            out[index] = Some(cov / n);
        } else if var_x > 0.0 && var_y > 0.0 {
            out[index] = Some(cov / (var_x.sqrt() * var_y.sqrt()));
        }
    }
    out
}

fn kurtosis(series: &[Option<f64>], period: usize) -> Vec<Option<f64>> {
    let mut out = vec![None; series.len()];
    if period < 4 {
        return out;
    }
    for index in 0..series.len() {
        if index + 1 < period {
            continue;
        }
        let window = &series[index + 1 - period..=index];
        if window.iter().any(|value| value.is_none()) {
            continue;
        }
        let n = period as f64;
        let mean = window.iter().map(|value| value.unwrap()).sum::<f64>() / n;
        let mut m2 = 0.0;
        let mut m4 = 0.0;
        for value in window {
            let delta = value.unwrap() - mean;
            m2 += delta * delta;
            m4 += delta * delta * delta * delta;
        }
        let std = (m2 / (n - 1.0)).sqrt();
        if std == 0.0 {
            continue;
        }
        out[index] = Some((m4 / std.powi(4)) * (n * (n + 1.0) / ((n - 1.0) * (n - 2.0) * (n - 3.0)))
            - 3.0 * (n - 1.0).powi(2) / ((n - 2.0) * (n - 3.0)));
    }
    out
}

fn percentile(series: &[Option<f64>], period: usize, percent: f64) -> Vec<Option<f64>> {
    let mut out = vec![None; series.len()];
    if !(0.0..=100.0).contains(&percent) {
        return out;
    }
    for index in 0..series.len() {
        if index + 1 < period {
            continue;
        }
        let window = &series[index + 1 - period..=index];
        if window.iter().any(|value| value.is_none()) {
            continue;
        }
        let mut numbers: Vec<f64> = window.iter().map(|value| value.unwrap()).collect();
        numbers.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let rank = ((period as f64) * percent / 100.0).ceil() as usize;
        let slot = rank.clamp(1, period) - 1;
        out[index] = Some(numbers[slot]);
    }
    out
}

fn ref_extended(series: &[Option<f64>], lag: &[Option<f64>]) -> Vec<Option<f64>> {
    let mut out = vec![None; series.len()];
    for index in 0..series.len() {
        let Some(n) = lag.get(index).copied().flatten() else {
            continue;
        };
        if n < 0.0 || n.fract() != 0.0 {
            continue;
        }
        let back = (n as usize).min(index);
        out[index] = series[index - back];
    }
    out
}

fn new_bars(name: &str, series: &[Option<f64>], nth: usize) -> Vec<Option<f64>> {
    let mut out = vec![None; series.len()];
    for index in 0..series.len() {
        let Some(current) = series[index] else { continue };
        let mut found = 0;
        for prev in (0..index).rev() {
            let Some(value) = series[prev] else { break };
            let hit = if name == "NEWHBARS" {
                value > current
            } else {
                value < current
            };
            if hit {
                found += 1;
                if found == nth {
                    out[index] = Some((index - prev) as f64);
                    break;
                }
            }
        }
    }
    out
}

fn bars_since_n(cond: &[Option<f64>], period: usize) -> Vec<Option<f64>> {
    let mut out = vec![None; cond.len()];
    for index in 0..cond.len() {
        let start = index + 1 - period.min(index + 1);
        let mut first = None;
        for slot in start..=index {
            if cond[slot].is_some_and(|value| value != 0.0) {
                first = Some(slot);
                break;
            }
        }
        if let Some(slot) = first {
            out[index] = Some((index - slot) as f64);
        }
    }
    out
}

fn row_stat(name: &str, cols: &[Vec<Option<f64>>]) -> Vec<Option<f64>> {
    let len = cols.first().map(|col| col.len()).unwrap_or(0);
    let mut out = vec![None; len];
    for index in 0..len {
        let mut values = Vec::new();
        let mut missing = false;
        for col in cols {
            match col.get(index).copied().flatten() {
                Some(value) => values.push(value),
                None => missing = true,
            }
        }
        if missing || values.is_empty() {
            continue;
        }
        out[index] = Some(match name {
            "MAX1" => values.iter().copied().fold(f64::NEG_INFINITY, f64::max),
            "MIN1" => values.iter().copied().fold(f64::INFINITY, f64::min),
            _ => values.iter().sum::<f64>() / values.len() as f64,
        });
    }
    out
}

fn cost(env: &SeriesEnv, percent: &[Option<f64>]) -> Vec<Option<f64>> {
    let mut out = vec![None; env.len];
    let total: f64 = env.volume.iter().sum();
    if total <= 0.0 {
        return out;
    }
    let mut chips: Vec<(f64, f64)> = env
        .close
        .iter()
        .copied()
        .zip(env.volume.iter().copied())
        .collect();
    chips.sort_by(|left, right| left.0.partial_cmp(&right.0).unwrap_or(std::cmp::Ordering::Equal));
    for index in 0..env.len {
        let Some(level) = percent.get(index).copied().flatten() else {
            continue;
        };
        if !(level > 0.0 && level < 100.0) {
            continue;
        }
        let target = total * level / 100.0;
        let mut gained = 0.0;
        let mut price = chips[0].0;
        for (close, volume) in &chips {
            gained += *volume;
            price = *close;
            if gained + 1e-9 >= target {
                break;
            }
        }
        out[index] = Some(price);
    }
    out
}

fn zigzag_pivots(series: &[Option<f64>], threshold: f64, percent: bool) -> Vec<(usize, f64, bool)> {
    let mut pivots = Vec::new();
    let Some(start) = series.iter().position(|value| value.is_some()) else {
        return pivots;
    };
    let anchor = series[start].unwrap();
    let mut extreme_index = start;
    let mut extreme = anchor;
    let mut direction = 0i8;
    let span = |base: f64| {
        if percent {
            base.abs() * threshold / 100.0
        } else {
            threshold
        }
    };
    for index in (start + 1)..series.len() {
        let Some(value) = series[index] else {
            continue;
        };
        if direction == 0 {
            if value >= anchor + span(anchor) {
                direction = 1;
                extreme = value;
                extreme_index = index;
            } else if value <= anchor - span(anchor) {
                direction = -1;
                extreme = value;
                extreme_index = index;
            } else if (value - anchor).abs() >= (extreme - anchor).abs() {
                extreme = value;
                extreme_index = index;
            }
            continue;
        }
        if direction > 0 {
            if value >= extreme {
                extreme = value;
                extreme_index = index;
            } else if value <= extreme - span(extreme) {
                pivots.push((extreme_index, extreme, true));
                direction = -1;
                extreme = value;
                extreme_index = index;
            }
        } else if value <= extreme {
            extreme = value;
            extreme_index = index;
        } else if value >= extreme + span(extreme) {
            pivots.push((extreme_index, extreme, false));
            direction = 1;
            extreme = value;
            extreme_index = index;
        }
    }
    pivots
}

fn zigzag_line(series: &[Option<f64>], threshold: f64, percent: bool) -> Vec<Option<f64>> {
    let mut out = vec![None; series.len()];
    if threshold <= 0.0 {
        return out;
    }
    let Some(start) = series.iter().position(|value| value.is_some()) else {
        return out;
    };
    let pivots = zigzag_pivots(series, threshold, percent);
    let mut points = vec![(start, series[start].unwrap())];
    for (index, value, _) in &pivots {
        points.push((*index, *value));
    }
    let last_index = series
        .iter()
        .rposition(|value| value.is_some())
        .unwrap_or(start);
    let last_value = series[last_index].unwrap();
    if points.last().map(|point| point.0) != Some(last_index) {
        points.push((last_index, last_value));
    }
    for window in points.windows(2) {
        let (left_i, left_v) = window[0];
        let (right_i, right_v) = window[1];
        if right_i == left_i {
            out[left_i] = Some(left_v);
            continue;
        }
        for index in left_i..=right_i {
            let t = (index - left_i) as f64 / (right_i - left_i) as f64;
            out[index] = Some(left_v + (right_v - left_v) * t);
        }
    }
    out
}

fn zigzag_pivot(
    series: &[Option<f64>],
    threshold: f64,
    percent: bool,
    which: usize,
    want_peak: bool,
    bars_mode: bool,
) -> Vec<Option<f64>> {
    let mut out = vec![None; series.len()];
    if threshold <= 0.0 || which == 0 {
        return out;
    }
    let pivots = zigzag_pivots(series, threshold, percent);
    for index in 0..series.len() {
        let matched: Vec<_> = pivots
            .iter()
            .filter(|(pivot, _, peak)| *pivot <= index && *peak == want_peak)
            .collect();
        let Some((pivot, value, _)) = matched.iter().rev().nth(which - 1) else {
            continue;
        };
        out[index] = Some(if bars_mode {
            (index - *pivot) as f64
        } else {
            *value
        });
    }
    out
}

fn winner(env: &SeriesEnv, price: &[Option<f64>]) -> Vec<Option<f64>> {
    let mut out = vec![None; env.len];
    let total: f64 = env.volume.iter().sum();
    if total <= 0.0 {
        return out;
    }
    for index in 0..env.len {
        let Some(level) = price.get(index).copied().flatten() else {
            continue;
        };
        let gained: f64 = env
            .close
            .iter()
            .zip(&env.volume)
            .filter(|(close, _)| **close <= level)
            .map(|(_, volume)| *volume)
            .sum();
        out[index] = Some(gained / total);
    }
    out
}

fn sar1_series(env: &SeriesEnv, period: usize, step: f64, max: f64) -> Vec<Option<f64>> {
    let mut out = vec![None; env.len];
    if period == 0 || env.len <= period || !(step > 0.0 && max > 0.0) {
        return out;
    }
    let start = period;
    let mut up = env.close[start] >= env.close[0];
    let mut sar = if up {
        env.low[..period].iter().copied().fold(f64::INFINITY, f64::min)
    } else {
        env.high[..period].iter().copied().fold(f64::NEG_INFINITY, f64::max)
    };
    let mut ep = if up {
        env.high[..period].iter().copied().fold(f64::NEG_INFINITY, f64::max)
    } else {
        env.low[..period].iter().copied().fold(f64::INFINITY, f64::min)
    };
    let mut af = step;
    out[start] = Some(if up { sar } else { -sar.abs() });
    for index in (start + 1)..env.len {
        sar += af * (ep - sar);
        if up {
            if env.low[index] < sar {
                up = false;
                sar = ep;
                ep = env.low[index];
                af = step;
            } else if env.high[index] > ep {
                ep = env.high[index];
                let prior_high = env.high[index - period..index]
                    .iter()
                    .copied()
                    .fold(f64::NEG_INFINITY, f64::max);
                if env.high[index] > prior_high {
                    af = (af + step).min(max);
                }
            }
        } else if env.high[index] > sar {
            up = true;
            sar = ep;
            ep = env.high[index];
            af = step;
        } else if env.low[index] < ep {
            ep = env.low[index];
            let prior_low = env.low[index - period..index]
                .iter()
                .copied()
                .fold(f64::INFINITY, f64::min);
            if env.low[index] < prior_low {
                af = (af + step).min(max);
            }
        }
        out[index] = Some(if up { sar.abs() } else { -sar.abs() });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bars() -> Vec<Bar> {
        (1..=6)
            .map(|value| Bar {
                time_unix: value,
                open: value as f64,
                high: value as f64 + 1.0,
                low: value as f64 - 0.5,
                close: value as f64,
                volume: 10.0,
                open_interest: 100.0 + value as f64,
                settlement: 0.0,
            })
            .collect()
    }

    #[test]
    fn assignment_uses_colon_equals() {
        let tokens = tokenize("MA5 := MA(CLOSE, 5);").unwrap();
        assert_eq!(tokens[0], Token::Ident("MA5".into()));
        assert_eq!(tokens[1], Token::Assign);
        assert_eq!(tokenize("MA5 = 1").unwrap()[1], Token::Eq);
        assert!(tokenize("MA5 := 1").is_ok());
    }

    #[test]
    fn execute_without_bars_stays_closed() {
        assert!(execute("MA5 := 1;").is_err());
    }

    #[test]
    fn ma_runs_on_local_closes() {
        let lines = execute_on_bars("MA5 := MA(CLOSE, 5);", &bars()).unwrap();
        assert_eq!(lines[0].name, "MA5");
        assert_eq!(lines[0].values[3], None);
        assert_eq!(lines[0].values[4], Some(3.0));
        assert_eq!(lines[0].values[5], Some(4.0));
    }

    #[test]
    fn sma_cn_and_std_are_available() {
        let lines =
            execute_on_bars("S := SMA(CLOSE, 3, 1); D := STD(CLOSE, 3);", &bars()).unwrap();
        assert_eq!(lines[0].name, "S");
        assert!(lines[0].values[0].is_some());
        assert_eq!(lines[1].name, "D");
        assert!(lines[1].values[2].is_some());
    }

    #[test]
    fn math_stats_ref_and_conditional_subset() {
        let lines = execute_on_bars(
            r#"
            A := SQRT(CLOSE);
            B := POW(CLOSE, 2);
            C := COUNT(CLOSE > 3, 3);
            D := EXIST(CLOSE > 5, 3);
            E := EVERY(CLOSE > 0, 3);
            F := BARSLAST(CLOSE > 4);
            G := VALUEWHEN(CLOSE > 4, CLOSE);
            H := BETWEEN(CLOSE, 2, 5);
            I := CROSSDOWN(CLOSE, 3);
            J := HHVBARS(CLOSE, 3);
            K := REFX(CLOSE, 1);
            L := VAR(CLOSE, 3);
            "#,
            &bars(),
        )
        .unwrap();
        assert_eq!(lines.len(), 12);
        assert!((lines[0].values[3].unwrap() - 2.0).abs() < 1e-12); // sqrt(4)
        assert_eq!(lines[1].values[2], Some(9.0)); // 3^2
        assert_eq!(lines[2].values[5], Some(3.0)); // last three closes 4,5,6 all >3
        assert_eq!(lines[3].values[5], Some(1.0));
        assert_eq!(lines[4].values[5], Some(1.0));
        assert_eq!(lines[5].values[5], Some(0.0)); // close 6 > 4 on last bar
        assert_eq!(lines[6].values[5], Some(6.0));
        assert_eq!(lines[7].values[2], Some(1.0)); // 3 between 2 and 5
        assert!(lines[9].values[5].is_some());
        assert_eq!(lines[10].values[4], Some(6.0)); // next close
        assert!(lines[11].values[5].is_some());
    }

    #[test]
    fn unknown_function_is_rejected() {
        let err = execute_on_bars("NOTAFUNC(CLOSE);", &bars()).unwrap_err();
        assert!(err.to_string().contains("NOTAFUNC"));
    }

    #[test]
    fn drawing_helpers_run_and_trade_calls_stay_rejected() {
        let drawn = execute_on_bars("DRAWTEXT(CLOSE>3,HIGH,'涨');", &bars()).unwrap();
        assert_eq!(drawn[0].values[3], Some(5.0));
        assert_eq!(drawn[0].texts[3].as_deref(), Some("涨"));
        assert_eq!(drawn[0].texts[0], None);
        assert!(execute_on_bars("K_STATE1(3,'下降三法');", &bars()).is_ok());
        assert!(execute_on_bars("K_STATE1(3,'V形反转');", &bars()).is_ok());
        assert!(execute_on_bars("K_STATE2(3,30,'大阳线');", &bars()).is_ok());
        assert!(execute_on_bars("K_STATE3(5,10,20,'金蜘蛛');", &bars()).is_ok());
        assert!(execute_on_bars("K_STATE('跳空上涨卷轴线');", &bars()).is_ok());
        let stick = execute_on_bars("STICKLINE(1,CLOSE,OPEN,1,0);", &bars()).unwrap();
        assert_eq!(stick[0].values[5], Some(6.0));
        assert!(execute_on_bars("BUY(CLOSE);", &bars()).is_err());
        assert!(execute_on_bars("SETTLE;", &bars()).is_err());
        assert!(execute_on_bars("AVPRICE;", &bars()).is_err());
        assert!(execute_on_bars("K_STATE1(3,'上升三法');", &bars()).is_ok());
        assert!(execute_on_bars("ISNEARHOLIDAY;", &bars()).is_err());
        assert!(execute_on_bars("EXPIREDATE('');", &bars()).is_err());
    }

    #[test]
    fn local_expire_and_option_fields_use_catalog_rows() {
        let _guard = code_table::test_guard();
        code_table::reset_for_tests();
        crate::expire::reset_for_tests();
        code_table::insert_for_tests(code_table::CodeRecord {
            symbol: "J2701".into(),
            name: "焦炭2701".into(),
            market_id: 3,
            market: "DCE".into(),
            name_id: Some(58201),
            code: Some(8361),
            last_trade_date: Some(20260116),
            ..code_table::CodeRecord::default()
        });
        let bars = bars();
        let dated = execute_on_bars_period("HISEXPDATE;", &bars, Period::Day, "J2701").unwrap();
        assert_eq!(dated[0].values[0], Some(260116.0));
        let week = execute_on_bars_period("HISEXPDATE;", &bars, Period::Week, "J2701").unwrap();
        assert_eq!(week[0].values[0], Some(0.0));
        code_table::insert_for_tests(code_table::CodeRecord {
            symbol: "10013063".into(),
            name: "上证50ETF购2.65".into(),
            market_id: 29,
            market: "上证期权".into(),
            name_id: Some(12837),
            code: Some(10013063),
            strike: Some(2.65),
            cp_flag: Some(0),
            underlying_market: Some(0),
            underlying_name_id: Some(51298),
            last_trade_date: Some(20261223),
            ..code_table::CodeRecord::default()
        });
        code_table::insert_for_tests(code_table::CodeRecord {
            symbol: "510050".into(),
            name: "上证50ETF".into(),
            market_id: 0,
            market: "SHSE".into(),
            name_id: Some(51298),
            code: Some(510050),
            ..code_table::CodeRecord::default()
        });
        let call = execute_on_bars_period("OPTIONCALLPUT;", &bars, Period::Day, "10013063").unwrap();
        assert_eq!(call[0].values[0], Some(1.0));
        let strike = execute_on_bars_period("OPTIONEXERCISEPRICE;", &bars, Period::Day, "10013063").unwrap();
        assert!((strike[0].values[0].unwrap() - 2.65).abs() < 1e-5);
        let underlying = execute_on_bars_period("UNDERLYING;", &bars, Period::Day, "10013063").unwrap();
        assert_eq!(underlying[0].values[0], Some(510050.0));
        code_table::reset_for_tests();
        let _ = code_table::load_catalog();
    }

    #[test]
    fn local_quote_and_cross_syntax_use_bars() {
        let quoted = execute_on_bars("GETPRICE('OPEN');", &bars()).unwrap();
        assert_eq!(quoted[0].values[0], Some(6.0));
        let crossed = execute_on_bars(r#"A:="J2701$CLOSE";"#, &bars());
        // Without a loaded J2701 file in this unit fixture the call fails closed.
        assert!(crossed.is_err() || crossed.unwrap()[0].values.len() == 6);
        let ceil = execute_on_bars("C := CEILING(2.1, 1);", &bars()).unwrap();
        assert_eq!(ceil[0].values[0], Some(3.0));
        let equal = execute_on_bars("E := CLOSE = 6;", &bars()).unwrap();
        assert_eq!(equal[0].values[5], Some(1.0));
        let style = execute_on_bars("MA5:MA(CLOSE,5),COLORRED;", &bars()).unwrap();
        assert_eq!(style[0].values[5], Some(4.0));
        assert_eq!(style[0].color, "#ff3030");
        let dashed = execute_on_bars("MA30:MA(CLOSE,3),DOT;", &bars()).unwrap();
        assert_eq!(dashed[0].style, "DOT");
        let commented = execute_on_bars(
            "//将30周期均线绘制成虚线\nMA30:MA(C,3),DOT; //虚线",
            &bars(),
        )
        .unwrap();
        assert_eq!(commented[0].style, "DOT");
        let named = execute_on_bars("多增:CLOSE,NODRAW;", &bars()).unwrap();
        assert_eq!(named[0].name, "多增");
        assert!(named[0].nodraw);
        assert!(named[0].output);
        let mixed = execute_on_bars("HHX:=CLOSE; 效率:HHX,NODRAW;", &bars()).unwrap();
        assert!(!mixed[0].output);
        assert!(mixed[0].nodraw);
        assert!(mixed[1].output);
        assert!(mixed[1].nodraw);
        let counted = execute_on_bars("N:COUNT(CLOSE>REF(CLOSE,1),0);", &bars()).unwrap();
        assert!(counted[0].values.iter().rev().flatten().next().is_some());
        let since = execute_on_bars("H:HHV(CLOSE,0);\nL:LLV(CLOSE,0);\nS:SUM(CLOSE,0);", &bars()).unwrap();
        assert_eq!(since[0].values[0], Some(bars()[0].close));
        assert_eq!(since[0].values[5], Some(bars().iter().map(|bar| bar.close).fold(f64::NEG_INFINITY, f64::max)));
        assert_eq!(since[1].values[5], Some(bars().iter().map(|bar| bar.close).fold(f64::INFINITY, f64::min)));
        assert_eq!(since[2].values[5], Some(bars().iter().map(|bar| bar.close).sum()));
        let volume = execute_on_bars("CJLVOL(1);", &bars()).unwrap();
        assert_eq!(volume[0].style, "CJLVOL");
        let bound = execute_on_bars_params(
            "MA1:MA(CLOSE,N1);",
            &bars(),
            Period::Day,
            "",
            &[("N1".into(), 3.0)],
        )
        .unwrap();
        assert_eq!(bound[0].values[5], Some(5.0));
        let skipped = execute_on_bars_params(
            "MA6:MA(CLOSE,N6);",
            &bars(),
            Period::Day,
            "",
            &[("N6".into(), 0.0)],
        )
        .unwrap();
        assert!(skipped[0].values.iter().all(|value| value.is_none()));
        let stick = execute_on_bars(
            "多头增仓:IF(CLOSE>REF(CLOSE,1),OPI-REF(OPI,1),NULL),COLORRED,NODRAW;\nSTICKLINE(ISNULL(多头增仓)=0,0,OPI-REF(OPI,1),COLORRED,0);",
            &bars(),
        )
        .unwrap();
        assert_eq!(stick[1].style, "STICKLINE");
        assert_eq!(stick[1].color, "#ff3030");
        let colored = execute_on_bars("DRAWCOLORLINE(CLOSE>=4,CLOSE,COLORRED,COLORGREEN);", &bars()).unwrap();
        assert_eq!(colored[0].style, "DRAWCOLORLINE");
        assert_eq!(colored[0].values[0], Some(1.0));
        assert_eq!(colored[0].colors[0], "#00e000");
        assert_eq!(colored[0].colors[3], "#ff3030");
        let linked = execute_on_bars("DRAWLINE1(CLOSE=2,HIGH,CLOSE=5,LOW,0);", &bars()).unwrap();
        assert_eq!(linked[0].style, "DRAWLINE");
        assert!(linked[0].nodraw);
        assert_eq!(linked[0].segments, vec![(1, 3.0, 4, 4.5)]);
        let numbered = execute_on_bars("DRAWNUMBER(CLOSE>5,HIGH,CLOSE,0);", &bars()).unwrap();
        assert_eq!(numbered[0].values[5], Some(7.0));
        assert_eq!(numbered[0].texts[5].as_deref(), Some("6"));
        let icon = execute_on_bars("DRAWICON(CLOSE>5,LOW,8);", &bars()).unwrap();
        assert_eq!(icon[0].texts[5].as_deref(), Some("ICO8"));
        assert_eq!(stick[1].stick_from[5], Some(0.0));
        assert!(stick[1].stick_to[5].is_some());
        assert_eq!(check_syntax("A:CLOSE;").unwrap(), 1);
        let hidden = execute_on_bars("HOLD:CLOSE,NODRAW;", &bars()).unwrap();
        assert!(hidden[0].nodraw);
        let quantfalcon = execute_on_bars(crate::local_values::VALUE_PLATFORM_FLAG_2, &bars()).unwrap();
        assert_eq!(quantfalcon[0].values[0], Some(0.0));
    }

    #[test]
    fn local_bar_and_logic_functions_follow_funcdes() {
        let lines = execute_on_bars(
            r#"
            A := BARPOS;
            B := DATACOUNT;
            C := ISUP;
            D := ISNULL(MA(CLOSE, 5));
            E := BARSCOUNT(MA(CLOSE, 3));
            F := BARSLASTCOUNT(CLOSE > OPEN);
            G := BARSSINCE(CLOSE > 3);
            H := ROUND(CLOSE + 0.345, 2);
            I := RANGE(CLOSE, 2, 5);
            J := LAST(CLOSE > 1, 3, 1);
            K := FRACPART(CLOSE + 0.11);
            L := TIME;
            "#,
            &bars(),
        )
        .unwrap();
        assert_eq!(lines[0].values[0], Some(1.0));
        assert_eq!(lines[0].values[5], Some(6.0));
        assert_eq!(lines[1].values[0], Some(6.0));
        assert_eq!(lines[2].values[0], Some(0.0)); // close == open in fixture
        assert_eq!(lines[3].values[3], Some(1.0));
        assert_eq!(lines[3].values[4], Some(0.0));
        assert_eq!(lines[4].values[1], None);
        assert_eq!(lines[4].values[2], Some(0.0));
        assert_eq!(lines[5].values[0], Some(0.0));
        assert_eq!(lines[6].values[2], None);
        assert_eq!(lines[6].values[3], Some(0.0));
        assert_eq!(lines[7].values[0], Some(1.35));
        assert_eq!(lines[8].values[2], Some(1.0));
        assert_eq!(lines[8].values[4], Some(0.0));
        assert_eq!(lines[9].values[2], Some(0.0));
        assert_eq!(lines[9].values[3], Some(0.0));
        assert_eq!(lines[9].values[4], Some(1.0));
        assert!((lines[10].values[0].unwrap() - 0.11).abs() < 1e-12);
        assert_eq!(lines[11].values[0], Some(1500.0));
    }

    #[test]
    fn period_filter_longcross_and_dma_follow_funcdes() {
        let day = execute_on_bars("P := PERIOD;", &bars()).unwrap();
        assert_eq!(day[0].values[0], Some(8.0));
        let min10 = execute_on_bars_period("P := PERIOD;", &bars(), Period::Min10, "").unwrap();
        assert_eq!(min10[0].values[0], Some(4.0));
        let hour2 = execute_on_bars_period("P := PERIOD;", &bars(), Period::Hour2, "").unwrap();
        assert_eq!(hour2[0].values[0], Some(12.0));
        let sec5 = execute_on_bars_period("P := PERIOD;", &bars(), Period::Sec5, "").unwrap();
        assert_eq!(sec5[0].values[0], Some(17.0));
        let filtered = execute_on_bars("F := FILTER(CLOSE > 2, 2);", &bars()).unwrap();
        assert_eq!(filtered[0].values[0], Some(0.0));
        assert_eq!(filtered[0].values[1], Some(0.0));
        assert_eq!(filtered[0].values[2], Some(1.0)); // CLOSE=3
        assert_eq!(filtered[0].values[3], Some(0.0));
        assert_eq!(filtered[0].values[4], Some(0.0));
        assert_eq!(filtered[0].values[5], Some(1.0));
        let crossed = execute_on_bars("L := LONGCROSS(CLOSE, 3.5, 2);", &bars()).unwrap();
        assert_eq!(crossed[0].values[1], None);
        assert_eq!(crossed[0].values[2], Some(0.0));
        assert_eq!(crossed[0].values[3], Some(1.0)); // 2 and 3 stay below 3.5, then 4 crosses
        assert_eq!(crossed[0].values[4], Some(0.0));
        let dma = execute_on_bars("D := DMA(CLOSE, 0.5);", &bars()).unwrap();
        assert_eq!(dma[0].values[0], Some(1.0));
        assert_eq!(dma[0].values[1], Some(1.5));
        assert!(execute_on_bars("DMA(CLOSE, 1);", &bars()).unwrap()[0]
            .values
            .iter()
            .all(|value| value.is_none()));
        assert!(execute_on_bars_period("PERIOD;", &bars(), Period::TimeShare, "").is_err());
        let extra = execute_on_bars(
            "W := WEEKDAY; S := BARSTATUS; T := BARTYPE; I := BARINTERVAL; L := SLOPE(CLOSE, 3); F := FORCAST(CLOSE, 3); R := TRMA(CLOSE, 3); B := BACKSET(CLOSE > 4, 2);",
            &bars(),
        )
        .unwrap();
        assert_eq!(extra[1].values[0], Some(1.0));
        assert_eq!(extra[1].values[5], Some(2.0));
        assert_eq!(extra[2].values[0], Some(0.0));
        assert_eq!(extra[3].values[0], Some(1.0));
        assert!(extra[4].values[2].is_some());
        assert!(extra[5].values[2].is_some());
        assert!(extra[6].values[2].is_some());
        assert_eq!(extra[7].values[3], Some(1.0));
        assert_eq!(extra[7].values[4], Some(1.0));
        assert_eq!(extra[7].values[5], Some(1.0));
        let more = execute_on_bars(
            "H := HV(CLOSE, 2); L := LV(CLOSE, 2); M := HARMEAN(CLOSE, 2); W := EMA2(CLOSE, 2); Q := QUARTER; N := NULL; X := MAX1(CLOSE, OPEN);",
            &bars(),
        )
        .unwrap();
        assert_eq!(more[0].values[0], None);
        assert_eq!(more[0].values[2], Some(2.0));
        assert_eq!(more[1].values[2], Some(1.0));
        assert!((more[2].values[1].unwrap() - (2.0 / (1.0 + 0.5))).abs() < 1e-12);
        assert!((more[3].values[1].unwrap() - (2.0 * 2.0 + 1.0) / 3.0).abs() < 1e-12);
        assert_eq!(more[5].values[0], None);
        assert_eq!(more[6].values[3], Some(4.0));
        let open_interest = execute_on_bars("P := OPI;", &bars()).unwrap();
        assert_eq!(open_interest[0].values[0], Some(101.0));
        let zigzag = execute_on_bars("Z := ZIGZAG(CLOSE, 2, 0);", &bars()).unwrap();
        assert_eq!(zigzag[0].values[0], Some(1.0));
        assert!(zigzag[0].values[5].is_some());
        let cost = execute_on_bars("C := COST(50);", &bars()).unwrap();
        assert_eq!(cost[0].values[0], Some(3.0));
        assert!(execute_on_bars("COST(0);", &bars()).unwrap()[0]
            .values
            .iter()
            .all(|value| value.is_none()));
    }

    #[test]
    fn backset_edge_marks_first_true_bar() {
        let lines = execute_on_bars("S:=BACKSET(ISLASTBAR,3);\nP:S>REF(S,1);", &bars()).unwrap();
        let edge = lines.iter().find(|line| line.name == "P").unwrap();
        assert_eq!(edge.values.iter().filter(|value| **value == Some(1.0)).count(), 1);
    }

    #[test]
    fn drawline1_connects_marked_highs() {
        let lines = execute_on_bars(
            "A:=CLOSE=2;\nB:=CLOSE=5;\nDRAWLINE1(A,HIGH,B,LOW,0);",
            &bars(),
        )
        .unwrap();
        let linked = lines.iter().find(|line| line.style == "DRAWLINE").unwrap();
        assert_eq!(linked.segments.len(), 1);
        let sloped = execute_on_bars("DRAWSL(CLOSE=2,HIGH,0,1,0,COLORRED);", &bars()).unwrap();
        assert_eq!(sloped[0].style, "DRAWSL");
        assert!(sloped[0].nodraw);
        assert_eq!(sloped[0].color, "#ff3030");
        assert_eq!(sloped[0].segments, vec![(1, 3.0, 2, 3.0)]);
        let painted = execute_on_bars("DRAWCOLORKLINE(CLOSE>OPEN,COLORCYAN,1);", &bars()).unwrap();
        assert_eq!(painted[0].style, "DRAWCOLORKLINE");
        assert!(painted[0].nodraw);
        assert_eq!(painted[0].colors.iter().filter(|color| color.as_str() == "#00c8c8").count() > 0, true);
    }

    #[test]
    fn sound_statement_keeps_its_condition() {
        let lines = execute_on_bars("CLOSE>0,SOUND('A');", &bars()).unwrap();
        assert_eq!(lines[0].style, "SOUND:A");
        assert!(lines[0].nodraw);
        assert_eq!(lines[0].values.last().copied().flatten(), Some(1.0));
    }

    #[test]
    fn install_library_formulas_execute_or_report() {
        let bars: Vec<Bar> = (0..320)
            .map(|index| {
                let close = 100.0 + (index as f64) * 0.15 + ((index % 7) as f64) - 3.0;
                Bar {
                    time_unix: 1_700_000_000 + index * 86_400,
                    open: close - 0.4,
                    high: close + 1.2,
                    low: close - 1.1,
                    close,
                    volume: 1000.0 + (index % 11) as f64 * 20.0,
                    open_interest: 5000.0 + index as f64,
                    settlement: 0.0,
                }
            })
            .collect();
        let entries = crate::formula_library::load_library();
        assert!(!entries.is_empty(), "install formula library is empty");
        let mut report = String::new();
        let mut failed = 0usize;
        for entry in &entries {
            if entry.encrypted {
                report.push_str(&format!("ENC {} {}\n", entry.category, entry.name));
                continue;
            }
            let params: Vec<(String, f64)> = entry
                .params
                .iter()
                .map(|param| (param.name.clone(), param.default))
                .collect();
            match execute_on_bars_params(&entry.code, &bars, Period::Day, "NI2702", &params) {
                Ok(lines) => {
                    let drawn = lines.iter().filter(|line| !line.nodraw).count();
                    report.push_str(&format!(
                        "OK {} {} lines={} drawn={}\n",
                        entry.category,
                        entry.name,
                        lines.len(),
                        drawn
                    ));
                }
                Err(error) => {
                    failed += 1;
                    report.push_str(&format!(
                        "ERR {} {} {}\n",
                        entry.category, entry.name, error
                    ));
                }
            }
        }
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("_audit_out")
            .join("formula-audit.txt");
        let _ = std::fs::write(&path, &report);
        eprintln!("formula audit failed={failed} total={} path={}", entries.len(), path.display());
        let unexpected: Vec<_> = report
            .lines()
            .filter(|line| line.starts_with("ERR "))
            .filter(|line| {
                !line.contains(" 趋势分析 SP ")
                    && !line.contains(" 其他 BDL ")
                    && !line.contains(" 其他 TIMEVALUE ")
            })
            .collect();
        assert!(unexpected.is_empty(), "unexpected formula failures: {unexpected:?}");
    }

    /// A bar's window worked out by reading every value in it.
    fn slow_window(name: &str, series: &[Option<f64>], index: usize, period: usize) -> Option<f64> {
        let prior = matches!(name, "HV" | "LV");
        let end = if prior { index } else { index + 1 };
        let start = match period {
            0 => 0,
            _ if prior => index.saturating_sub(period),
            _ => end.checked_sub(period)?,
        };
        let window = &series[start..end];
        let truths = window.iter().filter(|value| value.is_some_and(|number| number != 0.0)).count();
        match name {
            "COUNT" => return Some(truths as f64),
            "EXIST" => return Some(f64::from(u8::from(truths > 0))),
            "EVERY" => return Some(f64::from(u8::from(truths == window.len()))),
            _ => {}
        }
        // With a period of 0, HHV, LLV and SUM pass over missing values as long as the bar has one.
        if period == 0 && !prior {
            series[index]?;
        } else if window.is_empty() || window.iter().any(Option::is_none) {
            return None;
        }
        let numbers = window.iter().flatten().copied();
        Some(match name {
            "HHV" | "HV" => numbers.fold(f64::NEG_INFINITY, f64::max),
            "LLV" | "LV" => numbers.fold(f64::INFINITY, f64::min),
            _ => numbers.sum(),
        })
    }

    #[test]
    fn windows_match_reading_every_value() {
        let series: Vec<Option<f64>> = (0..97u64)
            .map(|index| {
                let value = (index * 7919 + 13) % 23;
                (index > 2 && value != 5).then_some(value as f64 - 8.0)
            })
            .collect();
        let growing: Vec<Option<f64>> =
            (0..97usize).map(|index| (index % 11 != 4).then_some((index * 5 % 13) as f64)).collect();
        let run = |name: &str, periods: &[Option<f64>], fixed: Option<usize>| match (name, fixed) {
            ("COUNT" | "EXIST" | "EVERY", Some(period)) => window_condition(name, &series, period),
            ("COUNT" | "EXIST" | "EVERY", None) => window_condition_var(name, &series, periods),
            ("HV" | "LV", Some(period)) => prior_extreme(name, &series, period),
            ("HV" | "LV", None) => prior_extreme_var(name, &series, periods),
            (_, Some(period)) => window_call(name, &series, period).unwrap(),
            (_, None) => unreachable!(),
        };
        for name in ["COUNT", "EXIST", "EVERY", "HV", "LV", "HHV", "LLV", "SUM"] {
            for period in [0usize, 1, 2, 3, 8, 40, 96, 97] {
                let slow: Vec<_> = (0..97).map(|index| slow_window(name, &series, index, period)).collect();
                assert_eq!(run(name, &[], Some(period)), slow, "{name} {period}");
            }
            if matches!(name, "HHV" | "LLV" | "SUM") {
                continue;
            }
            let slow: Vec<_> =
                (0..97).map(|index| slow_window(name, &series, index, growing[index]? as usize)).collect();
            assert_eq!(run(name, &growing, None), slow, "{name} with a period per bar");
        }
    }

    #[test]
    fn extremes_follow_a_period_per_bar() {
        let bars = sample_run_bars(60);
        let lines = execute_on_bars("N:=BARSLAST(C<REF(C,1));A:HHV(H,N);B:LLV(L,N);", &bars).unwrap();
        let of = |name: &str| lines.iter().find(|line| line.name == name).unwrap().values.clone();
        let (periods, highs, lows) = (of("N"), of("A"), of("B"));
        let high: Vec<_> = bars.iter().map(|bar| Some(bar.high)).collect();
        let low: Vec<_> = bars.iter().map(|bar| Some(bar.low)).collect();
        for index in 0..bars.len() {
            let period = periods[index].map(|value| value as usize);
            assert_eq!(highs[index], period.and_then(|n| slow_window("HHV", &high, index, n)), "HHV {index}");
            assert_eq!(lows[index], period.and_then(|n| slow_window("LLV", &low, index, n)), "LLV {index}");
        }
    }

    #[test]
    fn a_chart_run_carries_its_times_and_only_what_is_drawn() {
        let bars = sample_run_bars(30);
        let lines = execute_on_bars("STEP:=C-REF(C,1);DRAWTEXT(STEP>0,L,'UP');UP:STEP;", &bars).unwrap();
        let run = crate::formula_run_dto(&bars, lines, true);
        assert_eq!(run.times, bars.iter().map(|bar| bar.time_unix).collect::<Vec<_>>());
        // The intermediate keeps its place, on which default colours depend.
        assert_eq!((run.lines[0].name.as_str(), run.lines[0].values.len()), ("STEP", 0));
        assert_eq!((run.lines[1].values.len(), run.lines[1].texts.len()), (30, 30));
        assert_eq!((run.lines[2].values.len(), run.lines[2].texts.len()), (30, 0));
    }

    fn sample_run_bars(count: i64) -> Vec<Bar> {
        (0..count)
            .map(|index| {
                let close = 100.0 + ((index * 37) % 17) as f64;
                Bar {
                    time_unix: 1_790_000_000 + index * 300,
                    open: close - 1.0,
                    high: close + ((index * 5) % 7) as f64,
                    low: close - 2.0 - ((index * 3) % 5) as f64,
                    close,
                    volume: 10.0,
                    open_interest: 100.0,
                    settlement: 0.0,
                }
            })
            .collect()
    }
}
