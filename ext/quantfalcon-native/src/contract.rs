// SPDX-License-Identifier: GPL-3.0-only

use crate::error::CoreError;
use crate::quote;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MarketId {
    pub id: u32,
    pub english_name: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BreedUnit {
    pub market_id: u32,
    pub breed: u32,
    pub unit: String,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContractLookup {
    pub symbol: String,
    pub name: String,
    pub market: String,
    pub decimal: String,
    pub min_price: String,
    pub resolved: bool,
    pub note: String,
}

pub fn market_ids() -> Vec<MarketId> {
    const ROWS: &[(u32, &str)] = &[
        (0, "SHSE"),
        (1, "SZSE"),
        (2, "CZCE"),
        (3, "DCE"),
        (4, "SHFE"),
        (5, "SHFE"),
        (7, "CBOT"),
        (9, "NYMEX"),
        (10, "CME"),
        (11, "LME"),
        (13, "HKEX"),
        (17, "EUREX"),
        (19, "OSE"),
        (20, "GFEX"),
        (22, "OSE"),
        (23, "HKSE"),
        (24, "BSE"),
        (27, "SGE"),
        (30, "INE"),
        (43, "CBOE"),
        (46, "SGX"),
        (47, "CFFEX"),
        (49, "DME"),
        (52, "LME"),
        (53, "BMD"),
        (54, "NYBOT"),
        (56, "COMEX"),
        (57, "COMEX"),
        (59, "CME"),
        (60, "ICE"),
        (61, "NYMEX"),
        (64, "INE"),
    ];
    ROWS.iter()
        .map(|(id, english_name)| MarketId {
            id: *id,
            english_name: (*english_name).to_owned(),
        })
        .collect()
}

/// Breed units read from `MarketEName.ini` sections `[Market2]`, `[Market3]`, `[Market4]`.
pub fn breed_units() -> Vec<BreedUnit> {
    const ROWS: &[(u32, u32, &str, &str)] = &[
        (2, 1, "元(人民币)/吨", "硬麦"),
        (2, 2, "元(人民币)/吨", "强麦"),
        (2, 3, "元(人民币)/吨", "菜油"),
        (2, 4, "元(人民币)/吨", "郑棉"),
        (2, 5, "元(人民币)/吨", "白糖"),
        (2, 6, "元(人民币)/吨", "PTA"),
        (2, 7, "元(人民币)/吨", "籼稻"),
        (2, 8, "元(人民币)/吨", "甲醇"),
        (2, 9, "元(人民币)/吨", "玻璃"),
        (2, 10, "元(人民币)/吨", "菜籽"),
        (2, 11, "元(人民币)/吨", "菜粕"),
        (2, 12, "元(人民币)/吨", "动力煤"),
        (2, 13, "元(人民币)/吨", "粳稻"),
        (2, 14, "元(人民币)/吨", "晚稻"),
        (2, 15, "元(人民币)/吨", "硅铁"),
        (2, 16, "元(人民币)/吨", "锰硅"),
        (2, 17, "元(人民币)/吨", "棉纱"),
        (2, 18, "元(人民币)/吨", "苹果"),
        (2, 19, "元(人民币)/吨", "红枣"),
        (2, 20, "元(人民币)/吨", "尿素"),
        (2, 21, "元(人民币)/吨", "纯碱"),
        (2, 22, "元(人民币)/吨", "短纤"),
        (2, 23, "元(人民币)/吨", "花生"),
        (2, 24, "元(人民币)/吨", "对二甲苯"),
        (2, 25, "元(人民币)/吨", "烧碱"),
        (2, 26, "元(人民币)/吨", "瓶片"),
        (2, 27, "元(人民币)/吨", "丙烯"),
        (2, 28, "元(人民币)/吨", "葵花籽油"),
        (3, 1, "元(人民币)/吨", "豆一"),
        (3, 2, "元(人民币)/吨", "玉米"),
        (3, 3, "元(人民币)/吨", "豆粕"),
        (3, 4, "元(人民币)/吨", "豆油"),
        (3, 5, "元(人民币)/吨", "塑料"),
        (3, 6, "元(人民币)/吨", "豆二"),
        (3, 7, "元(人民币)/吨", "棕榈"),
        (3, 8, "元(人民币)/吨", "pvc"),
        (3, 9, "元(人民币)/吨", "焦炭"),
        (3, 10, "元(人民币)/吨", "焦煤"),
        (3, 12, "元(人民币)/吨", "铁矿石"),
        (3, 11, "元(人民币)/500千克", "鸡蛋"),
        (3, 13, "元(人民币)/立方米", "纤板"),
        (3, 14, "元(人民币)/张", "胶板"),
        (3, 15, "元(人民币)/吨", "PP"),
        (3, 16, "元(人民币)/吨", "淀粉"),
        (3, 17, "元(人民币)/吨", "EG"),
        (3, 18, "元(人民币)/吨", "粳米"),
        (3, 19, "元(人民币)/吨", "苯乙烯"),
        (3, 20, "元(人民币)/吨", "液化石油气"),
        (3, 21, "元(人民币)/吨", "生猪"),
        (3, 22, "元(人民币)/立方米", "原木"),
        (3, 23, "元(人民币)/吨", "纯苯"),
        (3, 24, "元(人民币)/吨", "塑料月均价"),
        (3, 25, "元(人民币)/吨", "pvc月均价"),
        (3, 26, "元(人民币)/吨", "PPF月均价"),
        (4, 4, "元(人民币)/吨", "橡胶"),
        (4, 5, "元(人民币)/吨", "燃油"),
        (4, 11, "元(人民币)/吨", "石油沥青"),
        (4, 15, "元(人民币)/吨", "纸浆"),
        (4, 18, "元(人民币)/吨", "BR橡胶"),
        (4, 20, "元(人民币)/吨", "双胶纸"),
        (4, 21, "元(人民币)/吨", "瓦楞原纸"),
    ];
    ROWS.iter()
        .map(|(market_id, breed, unit, name)| BreedUnit {
            market_id: *market_id,
            breed: *breed,
            unit: (*unit).to_owned(),
            name: (*name).to_owned(),
        })
        .collect()
}

pub fn lookup(symbol: &str) -> Result<ContractLookup, CoreError> {
    let symbol = quote::normalize_symbol(symbol)?;
    if let Some(record) = crate::code_table::lookup(&symbol) {
        return Ok(ContractLookup {
            name: record.name,
            symbol,
            market: record.market,
            decimal: record.decimal.to_string(),
            min_price: record
                .min_price
                .map(crate::code_table::format_min_price)
                .unwrap_or_else(|| "UNKNOWN".into()),
            resolved: true,
            note: "已解码本地合约表。".into(),
        });
    }
    let status = crate::code_table::catalog_status();
    Ok(ContractLookup {
        name: symbol.clone(),
        symbol,
        market: String::new(),
        decimal: "UNKNOWN".into(),
        min_price: "UNKNOWN".into(),
        resolved: false,
        note: format!("{status}。当前代码不在已载入的合约表中，小数位与最小变动价保持 UNKNOWN。"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn market_ids_include_domestic_futures_exchanges() {
        let ids = market_ids();
        assert!(ids.iter().any(|row| row.id == 3 && row.english_name == "DCE"));
        assert!(ids.iter().any(|row| row.id == 47 && row.english_name == "CFFEX"));
        assert!(ids.iter().any(|row| row.id == 4 && row.english_name == "SHFE"));
    }

    #[test]
    fn dce_soybean_unit_comes_from_market_ename() {
        let units = breed_units();
        let row = units
            .iter()
            .find(|item| item.market_id == 3 && item.name == "豆一")
            .unwrap();
        assert_eq!(row.breed, 1);
        assert_eq!(row.unit, "元(人民币)/吨");
    }

    #[test]
    fn lookup_does_not_invent_contract_fields() {
        let _guard = crate::code_table::test_guard();
        crate::code_table::reset_for_tests();
        let found = lookup("rb2505").unwrap();
        assert_eq!(found.symbol, "RB2505");
        assert!(!found.resolved);
        assert_eq!(found.decimal, "UNKNOWN");
        assert!(found.note.contains("UNKNOWN"));
    }

    #[test]
    fn lookup_returns_decoded_fixture_fields() {
        let _guard = crate::code_table::test_guard();
        crate::code_table::reset_for_tests();
        crate::code_table::insert_for_tests(crate::code_table::CodeRecord {
            symbol: "RB2701".into(),
            name: "螺纹钢2701".into(),
            market_id: 5,
            market: "SHFE".into(),
            decimal: 0,
            min_price: Some(1.0),
            name_id: Some(63575),
            code: Some(6885),
            class_id: Some(7),
            unit: Some(10),
            ..crate::code_table::CodeRecord::default()
        });
        let found = lookup("rb2701").unwrap();
        assert!(found.resolved);
        assert_eq!(found.name, "螺纹钢2701");
        assert_eq!(found.decimal, "0");
        assert_eq!(found.min_price, "1");
        crate::code_table::reset_for_tests();
    }
}
