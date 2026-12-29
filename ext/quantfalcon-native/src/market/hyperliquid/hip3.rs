// SPDX-License-Identifier: GPL-3.0-only
use super::model::*;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Debug)]
pub struct Hip3Dex {
    pub dex: String,
    pub full_name: Option<String>,
    pub deployer: Option<String>,
    pub oracle_updater: Option<String>,
    pub fee_recipient: Option<String>,
    pub raw: Value,
    pub meta: Value,
    pub universe: Vec<String>,
    pub active: bool,
    pub synced: bool,
    pub status: String,
}

impl Hip3Dex {
    pub fn json(&self) -> Value {
        json!({
            "dex":self.dex,"fullName":self.full_name,"deployer":self.deployer,
            "oracleUpdater":self.oracle_updater,"feeRecipient":self.fee_recipient,
            "active":self.active,"status":self.status,
            "collateralToken":self.meta["collateralToken"],
            "count":self.universe.len()
        })
    }
}

#[derive(Clone, Debug)]
pub struct Hip3Instrument {
    pub key: MarketKey,
    pub display_symbol: String,
    pub sz_decimals: u32,
    pub max_leverage: Option<u32>,
    pub margin_table_id: Option<u32>,
    pub margin_mode: Option<String>,
    pub only_isolated: Option<bool>,
    pub is_delisted: bool,
    pub category: Option<String>,
    pub description: Option<String>,
}

fn optional(v: &Value, k: &str) -> Option<String> {
    v[k].as_str().map(str::to_owned)
}

pub fn parse_dexes(v: &Value) -> Res<Vec<Hip3Dex>> {
    let a = v.as_array().ok_or("perpDexs 响应不是数组")?;
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for d in a {
        if d.is_null() {
            continue;
        }
        let name = text(d, "name")?;
        if name.is_empty() || !seen.insert(name.to_string()) {
            return Err(format!("HIP-3 DEX 名称无效或重复: {name}"));
        }
        out.push(Hip3Dex {
            dex: name.into(),
            full_name: optional(d, "fullName"),
            deployer: optional(d, "deployer"),
            oracle_updater: optional(d, "oracleUpdater"),
            fee_recipient: optional(d, "feeRecipient"),
            raw: d.clone(),
            meta: Value::Null,
            universe: vec![],
            active: true,
            synced: false,
            status: "loading".into(),
        });
    }
    Ok(out)
}

pub fn short_name<'a>(dex: &str, coin: &'a str) -> &'a str {
    coin.strip_prefix(dex)
        .and_then(|rest| rest.strip_prefix(':'))
        .unwrap_or(coin)
}

pub fn parse_market(
    dex: &str,
    v: &Value,
    t: i64,
) -> Res<(Value, Vec<Instrument>, HashMap<String, Context>)> {
    let a = v
        .as_array()
        .filter(|a| a.len() == 2)
        .ok_or("HIP-3 市场响应结构无效")?;
    let mut instruments = parse_meta(&a[0], t)?;
    let ctx = a[1].as_array().ok_or("HIP-3 市场响应缺少行情上下文")?;
    if instruments.len() != ctx.len() {
        return Err(format!(
            "HIP-3 {dex} universe 与 contexts 长度不一致: {} / {}",
            instruments.len(),
            ctx.len()
        ));
    }
    let mut contexts = HashMap::new();
    for (i, c) in instruments.iter_mut().zip(ctx) {
        let coin = i.key.symbol.clone();
        if let Some((prefix, _)) = coin.split_once(':') {
            if prefix != dex {
                return Err(format!("HIP-3 合约 {coin} 不属于 DEX {dex}"));
            }
        }
        i.key = MarketKey::hip3(dex, &coin);
        let context = if c.is_null() {
            Context::parse(&json!({}), t, "metaAndAssetCtxs", true)?
        } else {
            Context::parse(&super::markets::normalize(c, false)?, t, "metaAndAssetCtxs", true)?
        };
        contexts.insert(coin, context);
    }
    Ok((a[0].clone(), instruments, contexts))
}

pub fn parse_pairs(v: &Value) -> Res<HashMap<String, Value>> {
    let a = v.as_array().ok_or("分类响应不是数组")?;
    let mut out = HashMap::new();
    for p in a {
        let pair = p
            .as_array()
            .filter(|p| p.len() == 2)
            .ok_or("分类数据格式无效")?;
        let coin = pair[0].as_str().ok_or("分类缺少合约名称")?;
        out.insert(coin.to_string(), pair[1].clone());
    }
    Ok(out)
}
