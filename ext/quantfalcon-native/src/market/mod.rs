// SPDX-License-Identifier: GPL-3.0-only
//! Market catalog. Group names come from QuantFalcon `MenuFloder.ini`, not from live quotes.
//!
//! The submodules below look up local intraday history. The candidate `QLRT`
//! directories on this machine contain no files. Their record layout is UNKNOWN,
//! so they report that condition and do not decode minute K-line files as timeshare curves.

// R1-A validates the domain in isolation; production adapters remain unregistered.
#[allow(dead_code)]
pub(crate) mod domain;
pub mod quantfalcon;
pub mod query;
pub mod kline_network;
pub mod minute;
pub mod minute_cache;
#[allow(dead_code)]
pub mod minute_history_cache;
#[allow(dead_code)]
pub mod minute_network;
#[allow(dead_code)]
pub mod minute_record;
#[allow(dead_code)]
pub mod minute_response;
#[allow(dead_code)]
pub mod minute_segment;
pub mod minute_parser;
pub mod minute_repository;
pub mod trading_session;
pub mod events;
pub mod hyperliquid;

#[cfg(test)]
use crate::error::CoreError;

/// One exchange or product folder shown in the quote workbench.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MarketGroup {
    pub section: String,
    pub name: String,
    pub code: String,
}

pub fn catalog() -> Vec<MarketGroup> {
    const ROWS: &[(&str, &str, &str)] = &[
        ("国内期货", "上海期货交易所", "SHFE"),
        ("国内期货", "上海国际能源交易中心", "INE"),
        ("国内期货", "大连商品交易所", "DCE"),
        ("国内期货", "郑州商品交易所", "CZCE"),
        ("国内期货", "广州期货交易所", "GFEX"),
        ("国内期货", "金融期货交易所", "CFFEX"),
        ("国内期货", "上期所套利", "SHFE-ARB"),
        ("国内期货", "上期能源套利", "INE-ARB"),
        ("国内期货", "大商所套利", "DCE-ARB"),
        ("国内期货", "郑商所套利", "CZCE-ARB"),
        ("国内期货", "广期所套利", "GFEX-ARB"),
        ("外盘期货", "纽约商业交易所(CME_Group)", "NYMEX"),
        ("外盘期货", "纽约商品交易所(CME_Group)", "COMEX"),
        ("外盘期货", "芝加哥期货交易所(CME_Group)", "CBOT"),
        ("外盘期货", "芝加哥商品交易所(CME_Group)", "CME"),
        ("外盘期货", "芝加哥期权交易所", "CBOE"),
        ("外盘期货", "欧洲期货交易所", "EUREX"),
        ("外盘期货", "洲际交易所(美国)", "ICE_US"),
        ("外盘期货", "洲际交易所(欧洲)", "ICE_EU"),
        ("外盘期货", "伦敦金属交易所", "LME"),
        ("外盘期货", "香港交易所", "HKEX"),
        ("外盘期货", "新加坡交易所", "SGX"),
        ("外盘期货", "大阪交易所", "OSE"),
        ("外盘期货", "马来西亚衍生品交易所", "BMD"),
        ("商品指数", crate::local_values::VALUE_COMMODITY_CCI, "CCI"),
        ("场外OTC", "外币汇率", "FX"),
        ("场外OTC", "伦敦金", "LDJ"),
        ("场外OTC", "上海黄金交易所", "SGE"),
        ("海外股票市场", "全球股票指数", "INDEX"),
        ("海外股票市场", "香港股票", "GG"),
        ("海外股票市场", "美国股票", "US"),
    ];
    ROWS.iter()
        .map(|(section, name, code)| MarketGroup {
            section: (*section).to_owned(),
            name: (*name).to_owned(),
            code: (*code).to_owned(),
        })
        .collect()
}

#[cfg(test)]
pub fn groups_in(section: &str) -> Result<Vec<MarketGroup>, crate::error::CoreError> {
    let groups: Vec<_> = catalog()
        .into_iter()
        .filter(|group| group.section == section)
        .collect();
    if groups.is_empty() {
        return Err(CoreError::invalid("market", format!("unknown section {section}")));
    }
    Ok(groups)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn domestic_futures_match_menu_folder_ini() {
        let groups = groups_in("国内期货").unwrap();
        assert_eq!(groups.len(), 11);
        assert_eq!(groups[0].code, "SHFE");
        assert_eq!(groups[5].code, "CFFEX");
    }

    #[test]
    fn unknown_section_is_an_error() {
        assert!(groups_in("不存在").is_err());
    }
}
