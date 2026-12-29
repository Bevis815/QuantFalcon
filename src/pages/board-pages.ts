// SPDX-License-Identifier: GPL-3.0-only
import type { ContractLookupDto } from "quantfalcon-native";

const LABELS: Record<string, Record<string, string>> = {
  期货: {
    行业板块: "行业分类", 上期所: "上期所SHFE", 上能INE: "上期能源INE", 大商所: "大商所DCE", 郑商所: "郑商所CZCE",
    广期所: "广期所GFEX", 中金所: "中金所CFFEX",
  },
  外盘: {
    外盘行业板块: "外盘行业分类", CME: "芝加哥CME", 纽约ICE: "美国ICE", 伦敦ICE: "欧洲ICE", 欧洲EUREX: "欧交所EUREX",
    恒生期指: "香港HKEX", 东京TOCOM: "日本OSE",
  },
};
export const pageLabel = (category: string, page: string) => LABELS[category]?.[page] ?? page;

/** Pages that list one contract per product; their tabs sort the list instead of filtering it. */
const DOMESTIC_RANKS = ["行业", "日涨幅", "日跌幅", "速涨", "速跌", "成交量", "持仓量", "日增仓", "日减仓", "沉淀资金", "资金流入", "资金流出", "趋势度", "投机度", "振幅%", "日增仓%", "日减仓%"];
export const RANK_TABS: Record<string, string[]> = {
  主力合约排名: DOMESTIC_RANKS,
  品种加权排名: DOMESTIC_RANKS,
  商品分类指数: ["行业", "日涨幅", "日跌幅", "速涨", "速跌", "沉淀资金", "资金流入", "资金流出", "趋势度", "投机度", "周涨幅", "周跌幅", "月涨幅", "月跌幅"],
  外盘主力合约: ["行业", "日涨幅", "日跌幅", "成交量", "持仓量", "趋势度", "投机度"],
  外盘加权: [],
};

const number = (text: string) => (text.trim() ? Number(text) : Number.NaN);
const percent = (value: number, base: number) => (base ? ((value - base) / Math.abs(base)) * 100 : Number.NaN);

/** What a rank tab sorts by, largest first. NaN when the contract has no such value. */
export function rankValue(row: ContractLookupDto, tab: string): number {
  const last = number(row.last) || Number.NaN;
  const base = number(row.previousSettlement) || number(row.previousClose);
  const interest = number(row.openInterest);
  const added = number(row.todayDeltaOpi);
  switch (tab) {
    case "日涨幅": return percent(last, base);
    case "日跌幅": return -percent(last, base);
    case "速涨": return number(row.speed);
    case "速跌": return -number(row.speed);
    case "成交量": return number(row.volume);
    case "持仓量": return interest;
    case "日增仓": return added;
    case "日减仓": return -added;
    case "日增仓%": return percent(interest, interest - added);
    case "日减仓%": return -percent(interest, interest - added);
    case "沉淀资金": return number(row.deposited);
    case "资金流入": return number(row.fundFlow);
    case "资金流出": return -number(row.fundFlow);
    case "趋势度": return (last - number(row.open)) / (number(row.high) - number(row.low) || Number.NaN);
    case "投机度": return number(row.volume) / (interest || Number.NaN);
    case "振幅%": return ((number(row.high) - number(row.low)) / (base || Number.NaN)) * 100;
    case "周涨幅": return percent(last, number(row.weekBase));
    case "周跌幅": return -percent(last, number(row.weekBase));
    case "月涨幅": return percent(last, number(row.monthBase));
    case "月跌幅": return -percent(last, number(row.monthBase));
    default: return Number.NaN;
  }
}

export function rankRows(rows: ContractLookupDto[], tab: string): ContractLookupDto[] {
  if (!tab || tab === "行业") return rows;
  const worth = (value: number) => (Number.isFinite(value) ? value : Number.NEGATIVE_INFINITY);
  return rows
    .map((row) => ({ row, value: worth(rankValue(row, tab)) }))
    .sort((a, b) => (a.value === b.value ? 0 : b.value > a.value ? 1 : -1))
    .map((item) => item.row);
}
