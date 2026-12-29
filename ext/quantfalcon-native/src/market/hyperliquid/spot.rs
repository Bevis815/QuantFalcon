// SPDX-License-Identifier: GPL-3.0-only
use super::model::*;
use rust_decimal::Decimal;
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap, HashSet};

#[derive(Clone, Debug)]
pub struct SpotToken {
    pub token_index: u32,
    pub name: String,
    pub sz_decimals: u32,
    pub wei_decimals: u32,
    pub token_id: String,
    pub is_canonical: bool,
    pub full_name: Option<String>,
    pub raw: Value,
}

impl SpotToken {
    pub fn json(&self) -> Value {
        json!({
            "tokenIndex":self.token_index,"name":self.name,"szDecimals":self.sz_decimals,
            "weiDecimals":self.wei_decimals,"tokenId":self.token_id,
            "isCanonical":self.is_canonical,"fullName":self.full_name,
            "evmContract":self.raw["evmContract"]
        })
    }
}

#[derive(Clone, Debug)]
pub struct SpotInstrument {
    pub key: MarketKey,
    pub api_coin: String,
    pub display_symbol: String,
    pub spot_pair_index: u32,
    pub base_token_index: u32,
    pub quote_token_index: u32,
    pub base_token: String,
    pub quote_token: String,
    pub base_sz_decimals: u32,
    pub quote_sz_decimals: u32,
    pub is_canonical: bool,
}

pub struct SpotMarket {
    pub tokens: BTreeMap<u32, SpotToken>,
    pub instruments: Vec<Instrument>,
    pub contexts: HashMap<String, Context>,
    pub warnings: Vec<String>,
}

fn number(v: &Value, k: &str) -> Res<u32> {
    v[k].as_u64()
        .and_then(|n| u32::try_from(n).ok())
        .ok_or_else(|| format!("现货元数据缺少有效的 {k}"))
}

pub fn parse_market(v: &Value, t: i64) -> Res<SpotMarket> {
    let a = v
        .as_array()
        .filter(|a| a.len() == 2)
        .ok_or("现货市场响应结构无效")?;
    let token_list = a[0]["tokens"].as_array().ok_or("现货市场缺少 tokens")?;
    let universe = a[0]["universe"].as_array().ok_or("现货市场缺少 universe")?;
    let ctx = a[1].as_array().ok_or("现货市场缺少行情上下文")?;

    let mut tokens = BTreeMap::new();
    for raw in token_list {
        let index = number(raw, "index")?;
        let token = SpotToken {
            token_index: index,
            name: text(raw, "name")?.into(),
            sz_decimals: number(raw, "szDecimals")?,
            wei_decimals: raw["weiDecimals"]
                .as_u64()
                .and_then(|n| u32::try_from(n).ok())
                .unwrap_or(0),
            token_id: raw["tokenId"].as_str().unwrap_or("").into(),
            is_canonical: raw["isCanonical"].as_bool().unwrap_or(false),
            full_name: raw["fullName"].as_str().map(str::to_owned),
            raw: raw.clone(),
        };
        if tokens.insert(index, token).is_some() {
            return Err(format!("现货 Token Index 重复: {index}"));
        }
    }

    // Current mainnet contexts are indexed by pair index and include explicit coin names.
    // Older responses may omit coin names; only then use equal-length positional pairing.
    let keyed = !ctx.is_empty() && ctx.iter().all(|c| c["coin"].is_string());
    let mut by_coin: HashMap<&str, &Value> = HashMap::new();
    if keyed {
        for c in ctx {
            let coin = text(c, "coin")?;
            if by_coin.insert(coin, c).is_some() {
                return Err(format!("现货行情上下文 coin 重复: {coin}"));
            }
        }
    } else if universe.len() != ctx.len() {
        return Err(format!(
            "现货 universe 与 contexts 长度不一致: {} / {}",
            universe.len(),
            ctx.len()
        ));
    }

    let mut names: HashMap<&str, usize> = HashMap::new();
    let mut indices: HashMap<u64, usize> = HashMap::new();
    for p in universe {
        if let Some(n) = p["name"].as_str() {
            *names.entry(n).or_default() += 1;
        }
        if let Some(i) = p["index"].as_u64() {
            *indices.entry(i).or_default() += 1;
        }
    }

    let mut instruments = Vec::new();
    let mut contexts = HashMap::new();
    let mut warnings = Vec::new();
    for (position, p) in universe.iter().enumerate() {
        let parsed = (|| -> Res<(Instrument, Context)> {
            let coin = text(p, "name")?;
            let index = number(p, "index")?;
            if coin.is_empty()
                || names.get(coin).copied().unwrap_or(0) != 1
                || indices.get(&(index as u64)).copied().unwrap_or(0) != 1
            {
                return Err(format!("现货交易对标识无效或重复: {coin}"));
            }
            if let Some(suffix) = coin.strip_prefix('@') {
                if suffix.parse::<u32>().ok() != Some(index) {
                    return Err(format!("现货交易对 {coin} 与 Pair Index {index} 不一致"));
                }
            }
            let pair = p["tokens"]
                .as_array()
                .filter(|x| x.len() == 2)
                .ok_or_else(|| format!("现货交易对 {coin} 缺少基础币或计价币"))?;
            let token = |n: usize| -> Res<&SpotToken> {
                pair[n]
                    .as_u64()
                    .and_then(|i| u32::try_from(i).ok())
                    .and_then(|i| tokens.get(&i))
                    .ok_or_else(|| format!("现货交易对 {coin} 引用了未知 Token"))
            };
            let base = token(0)?;
            let quote = token(1)?;
            let c = if keyed {
                by_coin.get(coin).copied().unwrap_or(&Value::Null)
            } else {
                &ctx[position]
            };
            if let Some(actual) = c["coin"].as_str() {
                if actual != coin {
                    return Err(format!("现货行情上下文 {actual} 与交易对 {coin} 不匹配"));
                }
            }
            let context = if c.is_null() {
                Context::parse(&json!({}), t, "spotMetaAndAssetCtxs", true)?
            } else {
                Context::parse(
                    &super::markets::normalize(c, true)?,
                    t,
                    "spotMetaAndAssetCtxs",
                    true,
                )?
            };
            let mut raw = p.clone();
            raw["baseToken"] = base.json();
            raw["quoteToken"] = quote.json();
            raw["displaySymbol"] = json!(format!("{}/{}", base.name, quote.name));
            let instrument = Instrument {
                key: MarketKey::spot(coin),
                asset_index: index,
                sz_decimals: u8::try_from(base.sz_decimals)
                    .map_err(|_| format!("现货交易对 {coin} 数量精度无效"))?,
                max_leverage: None,
                is_delisted: p["isDelisted"].as_bool(),
                margin_mode: None,
                only_isolated_legacy: None,
                margin_table_id: None,
                updated: t,
                raw,
            };
            Ok((instrument, context))
        })();
        match parsed {
            Ok((i, c)) => {
                contexts.insert(i.key.symbol.clone(), c);
                instruments.push(i);
            }
            Err(e) => warnings.push(e),
        }
    }
    if instruments.is_empty() && !universe.is_empty() {
        return Err(format!("现货交易对均无法解析: {}", warnings.join("；")));
    }
    let mut unique = HashSet::new();
    instruments.retain(|i| unique.insert(i.key.symbol.clone()));
    Ok(SpotMarket {
        tokens,
        instruments,
        contexts,
        warnings,
    })
}

/// Restore a spot instrument from its stored pair and token metadata.
pub fn restore_pair(raw: &Value, t: i64) -> Res<Instrument> {
    let coin = text(raw, "name")?;
    let base = &raw["baseToken"];
    Ok(Instrument {
        key: MarketKey::spot(coin),
        asset_index: number(raw, "index")?,
        sz_decimals: u8::try_from(number(base, "szDecimals")?).map_err(err)?,
        max_leverage: None,
        is_delisted: raw["isDelisted"].as_bool(),
        margin_mode: None,
        only_isolated_legacy: None,
        margin_table_id: None,
        updated: t,
        raw: raw.clone(),
    })
}

#[derive(Clone, Debug, Default)]
pub struct SpotVolume {
    pub trades: BTreeMap<(i64, u64), Decimal>,
    pub total: Option<Decimal>,
    pub coverage_start: Option<i64>,
}

impl SpotVolume {
    pub fn new() -> Self {
        Self {
            trades: BTreeMap::new(),
            total: Some(Decimal::ZERO),
            coverage_start: None,
        }
    }

    pub fn add(&mut self, trade: &Trade, t: i64) {
        self.prune(t);
        if trade.time <= t - DAY {
            return;
        }
        if let std::collections::btree_map::Entry::Vacant(e) = self.trades.entry(trade.id()) {
            e.insert(trade.size);
            self.total = self.total.and_then(|v| v.checked_add(trade.size));
        }
    }

    pub fn prune(&mut self, t: i64) {
        let cutoff = t - DAY;
        while let Some(entry) = self.trades.first_entry() {
            if entry.key().0 > cutoff {
                break;
            }
            let size = entry.remove();
            self.total = self.total.and_then(|v| v.checked_sub(size));
        }
    }

    pub fn json(&self, t: i64) -> Value {
        let cutoff = t - DAY;
        let mut total = Some(Decimal::ZERO);
        let mut count = 0usize;
        for ((time, _), size) in self.trades.range((cutoff + 1, 0)..) {
            if *time <= t {
                total = total.and_then(|v| v.checked_add(*size));
                count += 1;
            }
        }
        let coverage = self
            .coverage_start
            .map(|start| ((t - start).max(0) / 1000).min(86400))
            .unwrap_or(0);
        json!({
            "volume":if count == 0 && coverage < 86400 { Value::Null } else { ds(total) },
            "coverageSeconds":coverage,
            "complete":coverage >= 86400,
            "trades":count,
            "source":"local:trades"
        })
    }
}
