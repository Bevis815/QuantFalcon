// SPDX-License-Identifier: GPL-3.0-only
import { batch, computed, effect, linkedSignal, type GestureResponderEvent, type JSX, pixelRatio, Scroll, signal, untracked, View, windowSize, type ScrollRef } from "nsh";
import { Menu } from "nsh/desktop";
import { clampColumnWidth, emptyColumnLayout, moveColumn, orderedColumns, sortQuoteRows, TEXT_COLUMNS, type QuoteColumnLayout } from "./quote-columns";
import { Text } from "../ui/localized";
import { compactChinese, language, tr } from "../i18n";
import { Scrollbar } from "nsh/base";
import { Core, type ContractLookupDto, type PriceWarnDto, type OptionTotalsDto, type QuoteLinkDto } from "quantfalcon-native";
import type { DataTableColumn } from "../ui/data-table";
import { BarTab } from "../menus/page-tabs";
import { TRADE_ENTRIES } from "../trade-entries";
import { Button } from "../ui/button";
import { pageLabel, RANK_TABS, rankRows } from "./board-pages";
import { FUTURES_SCREEN, QuoteScreener, STOCK_SCREEN } from "./quote-screener";
import { optionSeries, optionVixSymbol, preferredSeries, syntheticSymbol } from "./option-chain";
import { Input } from "../ui/input";
import { options, quoteColumnLayouts } from "../menus/state";
import { QuantFalconMarketPanel } from "./quantfalcon-market-panel";
import { HyperliquidWorkbench } from "./hyperliquid-workbench";
import { requestHyperliquidContract } from "./hyperliquid-navigation";
import { quoteDate, quoteNumbers, quoteText, quoteTradeUnit, type QuoteCell } from "./quote-display";
import {
  OPTION_METRICS,
  OptionBoard,
  applyOptionConditions,
  filterOptionSide,
  optionChainPage,
  optionRankPage,
  sortOptionRows,
} from "./quote-option-board";
import { keepUnchangedRows, liveBoardWindowStart, quoteBoardFillWidth, quoteBoardPadCount } from "./quote-board";
import {
  addDraftToWatchlist,
  addSymbolsToWatchlist,
  clearWatchlist,
  contractCatalogStatus,
  loadLocalHistory,
  quoteBrowseSymbols,
  quoteRows,
  rememberBrowse,
  removeDraftFromWatchlist,
  setChartBoardSymbols,
  setHistoryPeriod,
  setSection,
  setSymbolDraft,
  setWorkspace,
  symbolDraft,
  watchlistReady,
  historicalProviderStatusText,
  quoteStatusText,
  refreshQuoteQueryStatus,
  localConditionRows,
  localPriceWarningRows,
  refreshPriceWarnings,
  refreshConditions,
  liveQuoteTick,
  liveQuoteNote,
  pageQuoteLimit,
  startLiveQuotes,
  refreshLiveQuotes,
} from "../store";

const showMarketAccess = signal(false);
/** 系统工具 → 行情源与QuantFalcon登录. */
export function openMarketAccess() {
  setWorkspace("quotes");
  showMarketAccess.set(true);
}
/** 系统工具 → 刷新来源状态. */
export function openSourceStatus() {
  setWorkspace("quotes");
  showSourceStatus.set(true);
  refreshLiveQuotes();
  refreshQuoteQueryStatus();
}
const showSourceStatus = signal(false);
const QUOTE_ROW_HEIGHT = 24;
/** Rows built above and below the visible ones, and the step in which that window moves. */
const BUILD_MARGIN = 24;
const BUILD_STEP = 12;
const QUOTE_HEADER_HEIGHT = 26;
const QUOTE_FONT = 13;
const QUOTE_HEADER_FONT = 12;
const QUOTE_CELL_PAD = 4;
const RESIZE_HANDLE_WIDTH = 6;
  const quoteScrollbar = {
  mode: "always" as const,
  vertical: {
    class: "absolute inset-y-0 right-0 w-3 p-0.5 bg-[#141414]",
    thumbClass: "bg-[#8a8a8a]",
  },
  horizontal: {
    class: "absolute inset-x-0 bottom-0 h-3 p-0.5 bg-[#141414]",
    thumbClass: "bg-[#8a8a8a]",
  },
};
const YELLOW = new Set(["name", "code", "nameId", "index", "exchange", "volume", "currentVolume", "openInterest", "bidVolume", "askVolume", "speculation", "deposited", "quoteUnit", "tradeUnit", "time"]);
const cellClasses: Record<QuoteCell["tone"], string> = {
  normal: "text-foreground", neutral: "text-sidebar-foreground", missing: "text-[#777777]",
  up: "text-up", down: "text-down",
};

const optionColumns: DataTableColumn[] = [
  { key: "index", title: "序号", width: 44, align: "end" },
  { key: "name", title: "合约名称", width: 176, align: "end" },
  { key: "strike", title: "行权价", width: 80, align: "end" },
  { key: "last", title: "最新", width: 80, align: "end" },
  { key: "change", title: "涨跌", width: 72, align: "end" },
  { key: "changePct", title: "涨幅%", width: 72, align: "end" },
  { key: "volume", title: "成交量", width: 80, align: "end" },
  { key: "openInterest", title: "持仓量", width: 80, align: "end" },
  { key: "bid", title: "买价", width: 76, align: "end" },
  { key: "ask", title: "卖价", width: 76, align: "end" },
  { key: "intrinsic", title: "内在价值", width: 84, align: "end" },
  { key: "timeValue", title: "时间价值", width: 84, align: "end" },
  { key: "premium", title: "溢价率", width: 76, align: "end" },
  { key: "delta", title: "Delta", width: 72, align: "end" },
  { key: "gamma", title: "Gamma", width: 72, align: "end" },
  { key: "theta", title: "Theta", width: 72, align: "end" },
  { key: "vega", title: "Vega", width: 72, align: "end" },
  { key: "expiry", title: "到期日", width: 92, align: "end" },
  { key: "optionType", title: "期权类型", width: 84, align: "end" },
];

const col = (key: string, title: string, width: number): DataTableColumn => ({ key, title, width, align: "end" });
const DIRECTION: DataTableColumn = { key: "direction", title: " ", width: 12 };
const EXCHANGE: DataTableColumn = { key: "exchange", title: "交易所", width: 56, align: "end" };
const priceColumns = [col("last", "最新", 72), col("change", "涨跌", 60), col("changePct", "涨幅%", 60)];
const bidAskColumns = [col("bid", "买价", 72), col("bidVolume", "买量", 44), col("ask", "卖价", 72), col("askVolume", "卖量", 44)];
const amountColumns = [col("volume", "成交量", 72), col("currentVolume", "现手", 44), col("openInterest", "持仓量", 72), col("dailyInterest", "日增仓", 60)];
const trendColumns = [col("trend", "趋势度", 56), col("speculation", "投机度", 56)];
const capitalColumns = [col("deposited", "沉淀资金", 76), col("fundFlow", "资金流向", 76)];
const daySpan = [col("open", "开盘", 68), col("high", "最高", 68), col("low", "最低", 68)];
const leadColumns = [DIRECTION, col("index", "序号", 36), col("name", "合约名称", 132)];

const commonColumns: DataTableColumn[] = [...leadColumns, EXCHANGE, ...priceColumns, ...bidAskColumns, ...amountColumns];
/** 外盘行业分类 and 外盘主力合约. */
const abroadColumns: DataTableColumn[] = [...commonColumns, col("speed", "速涨", 56), ...trendColumns, ...capitalColumns];
/** The page of one foreign exchange. */
const abroadExchangeColumns: DataTableColumn[] = [
  ...leadColumns, ...priceColumns, ...bidAskColumns, ...amountColumns, col("speed", "速涨", 56), col("currentChange", "现涨", 48), ...trendColumns,
  ...daySpan, col("settlement", "结算", 68), col("previousSettlement", "昨结算", 68), col("previousClose", "昨收", 68), ...capitalColumns,
];
const lmeColumns: DataTableColumn[] = [
  ...leadColumns, ...priceColumns, ...bidAskColumns, ...amountColumns, col("speed", "速涨", 56), col("currentChange", "现涨", 48), ...trendColumns,
  ...daySpan, col("previousSettlement", "LME收盘价", 80), col("previousClose", "昨收", 68), ...capitalColumns,
];
const abroadWeightColumns: DataTableColumn[] = [
  ...leadColumns, EXCHANGE, ...priceColumns, ...amountColumns, col("speed", "速涨", 56), ...trendColumns, ...capitalColumns,
  col("quoteUnit", "报价单位", 128), col("tradeUnit", "交易单位", 96),
];
const commodityColumns: DataTableColumn[] = [
  ...leadColumns, col("nameId", "合约代码", 56), ...priceColumns, col("volume", "成交量", 80), col("openInterest", "持仓量", 80), col("dailyInterest", "日增仓", 68),
  col("speed", "速涨", 56), col("weekChange", "当周涨幅%", 76), col("monthChange", "当月涨幅%", 76), ...daySpan, col("previousClose", "昨收", 68), ...capitalColumns,
];

const sessionColumns: DataTableColumn[] = [
  { key: "trend", title: "趋势度", width: 52, align: "end" },
  { key: "speculation", title: "投机度", width: 52, align: "end" },
  { key: "open", title: "开盘", width: 64, align: "end" },
  { key: "high", title: "最高", width: 64, align: "end" },
  { key: "low", title: "最低", width: 64, align: "end" },
  { key: "settlement", title: "结算", width: 64, align: "end" },
  { key: "previousSettlement", title: "昨结算", width: 68, align: "end" },
  { key: "previousClose", title: "昨收", width: 64, align: "end" },
  { key: "deposited", title: "沉淀资金", width: 72, align: "end" },
  { key: "fundFlow", title: "资金流向", width: 72, align: "end" },
];

const metadataColumns: DataTableColumn[] = [
  { key: "quoteUnit", title: "报价单位", width: 128 },
  { key: "tradeUnit", title: "交易单位", width: 76 },
  { key: "lastTradeDate", title: "最后交易日", width: 76, align: "end" },
  { key: "code", title: "代码", width: 60 },
  { key: "nameId", title: "合约代码", width: 48, align: "end" },
];

const fxColumns: DataTableColumn[] = [
  { key: "direction", title: " ", width: 18 },
  { key: "index", title: "序号", width: 44, align: "end" },
  { key: "name", title: "合约名称", width: 120, align: "end" },
  { key: "nameId", title: "合约代码", width: 64, align: "end" },
  { key: "last", title: "最新", width: 80, align: "end" },
  { key: "change", title: "涨跌", width: 72, align: "end" },
  { key: "changePct", title: "涨幅%", width: 72, align: "end" },
  { key: "bid", title: "买价", width: 76, align: "end" },
  { key: "ask", title: "卖价", width: 76, align: "end" },
  { key: "open", title: "开盘", width: 76, align: "end" },
  { key: "high", title: "最高", width: 76, align: "end" },
  { key: "low", title: "最低", width: 76, align: "end" },
  { key: "previousClose", title: "昨收", width: 76, align: "end" },
];

const londonColumns: DataTableColumn[] = [
  { key: "direction", title: " ", width: 18 },
  { key: "index", title: "序号", width: 44, align: "end" },
  { key: "name", title: "合约名称", width: 120, align: "end" },
  { key: "nameId", title: "合约代码", width: 64, align: "end" },
  { key: "last", title: "最新", width: 80, align: "end" },
  { key: "change", title: "涨跌", width: 72, align: "end" },
  { key: "changePct", title: "涨幅%", width: 72, align: "end" },
  { key: "bid", title: "买价", width: 76, align: "end" },
  { key: "ask", title: "卖价", width: 76, align: "end" },
  { key: "volume", title: "成交量", width: 80, align: "end" },
  { key: "high", title: "最高", width: 76, align: "end" },
  { key: "low", title: "最低", width: 76, align: "end" },
  { key: "open", title: "开盘", width: 76, align: "end" },
  { key: "previousClose", title: "昨收", width: 76, align: "end" },
  col("time", "时间", 52), col("quoteUnit", "报价单位", 76), col("tradeUnit", "交易单位", 100), col("lastTradeDate", "最后交易日", 84), col("exchange", "交易所", 60),
];

const goldColumns: DataTableColumn[] = [
  { key: "direction", title: " ", width: 18 },
  { key: "index", title: "序号", width: 44, align: "end" },
  { key: "name", title: "合约名称", width: 120, align: "end" },
  { key: "last", title: "最新", width: 72, align: "end" },
  { key: "change", title: "涨跌", width: 64, align: "end" },
  { key: "changePct", title: "涨幅%", width: 68, align: "end" },
  { key: "bid", title: "买价", width: 68, align: "end" },
  { key: "bidVolume", title: "买量", width: 48, align: "end" },
  { key: "ask", title: "卖价", width: 68, align: "end" },
  { key: "askVolume", title: "卖量", width: 48, align: "end" },
  { key: "volume", title: "成交量", width: 72, align: "end" },
  { key: "currentVolume", title: "现手", width: 48, align: "end" },
  { key: "openInterest", title: "持仓量", width: 72, align: "end" },
  { key: "dailyInterest", title: "日增仓", width: 64, align: "end" },
  col("currentInterest", "现增仓", 60), col("dynamic", "动态", 48), col("speed", "速涨", 60), col("currentChange", "现涨", 56),
  { key: "trend", title: "趋势度", width: 60, align: "end" },
  { key: "speculation", title: "投机度", width: 60, align: "end" },
  { key: "open", title: "开盘", width: 68, align: "end" },
  { key: "high", title: "最高", width: 68, align: "end" },
  { key: "low", title: "最低", width: 68, align: "end" },
  { key: "settlement", title: "结算", width: 68, align: "end" },
  { key: "previousSettlement", title: "昨结算", width: 68, align: "end" },
  { key: "previousClose", title: "昨收", width: 68, align: "end" },
  { key: "code", title: "代码", width: 72 },
];

const stockColumns: DataTableColumn[] = [
  { key: "direction", title: " ", width: 18 },
  { key: "index", title: "序号", width: 44, align: "end" },
  { key: "code", title: "代码", width: 72 },
  { key: "name", title: "名称", width: 120, align: "end" },
  { key: "last", title: "最新", width: 72, align: "end" },
  { key: "changePct", title: "涨幅%", width: 68, align: "end" },
  { key: "volume", title: "成交量", width: 80, align: "end" },
  { key: "amount", title: "成交额", width: 80, align: "end" },
  { key: "turnover", title: "换手率", width: 68, align: "end" },
  { key: "volumeRatio", title: "量比", width: 60, align: "end" },
  { key: "intradaySpeed", title: "盘中速涨", width: 72, align: "end" },
  { key: "amplitude", title: "振幅", width: 60, align: "end" },
];

const hkColumns: DataTableColumn[] = [
  { key: "direction", title: " ", width: 18 },
  { key: "index", title: "序号", width: 44, align: "end" },
  { key: "code", title: "代码", width: 72 },
  { key: "name", title: "名称", width: 120, align: "end" },
  { key: "last", title: "最新", width: 72, align: "end" },
  { key: "change", title: "涨跌", width: 64, align: "end" },
  { key: "changePct", title: "涨幅%", width: 68, align: "end" },
  { key: "volume", title: "成交量", width: 80, align: "end" },
  { key: "intradaySpeed", title: "盘中速涨", width: 72, align: "end" },
  { key: "previousClose", title: "昨收", width: 68, align: "end" },
  { key: "open", title: "开盘", width: 68, align: "end" },
  { key: "high", title: "最高", width: 68, align: "end" },
  { key: "low", title: "最低", width: 68, align: "end" },
  { key: "volumeRatio", title: "量比", width: 60, align: "end" },
  { key: "peQuarter", title: "季市盈率", width: 72, align: "end" },
  { key: "peYear", title: "年市盈率", width: 72, align: "end" },
  { key: "amount", title: "成交额", width: 80, align: "end" },
];

const usColumns: DataTableColumn[] = [
  { key: "direction", title: " ", width: 18 },
  { key: "index", title: "序号", width: 44, align: "end" },
  { key: "name", title: "名称", width: 140, align: "end" },
  { key: "last", title: "最新", width: 72, align: "end" },
  { key: "change", title: "涨跌", width: 64, align: "end" },
  { key: "changePct", title: "涨幅%", width: 68, align: "end" },
  { key: "volume", title: "成交量", width: 80, align: "end" },
  { key: "intradaySpeed", title: "盘中速涨", width: 72, align: "end" },
  { key: "previousClose", title: "昨收", width: 68, align: "end" },
  { key: "open", title: "开盘", width: 68, align: "end" },
  { key: "high", title: "最高", width: 68, align: "end" },
  { key: "low", title: "最低", width: 68, align: "end" },
  { key: "volumeRatio", title: "量比", width: 60, align: "end" },
  { key: "amount", title: "成交额", width: 80, align: "end" },
];

const indexColumns: DataTableColumn[] = [
  DIRECTION, col("index", "序号", 44), col("nameId", "合约代码", 64), col("name", "合约名称", 120), ...priceColumns, col("volume", "成交量", 88),
  ...daySpan, col("previousClose", "昨收", 76),
];

const boardColumns: DataTableColumn[] = [
  ...commonColumns,
  { key: "currentInterest", title: "现增仓", width: 56, align: "end" },
  { key: "dynamic", title: "动态", width: 40, align: "end" },
  { key: "speed", title: "速涨", width: 52, align: "end" },
  { key: "currentChange", title: "现涨", width: 52, align: "end" },
  ...sessionColumns, ...metadataColumns,
];

const mainColumns: DataTableColumn[] = [
  ...commonColumns,
  { key: "dynamic", title: "动态", width: 40, align: "end" },
  { key: "speed", title: "速涨", width: 52, align: "end" },
  { key: "weekChange", title: "当周涨幅%", width: 76, align: "end" },
  { key: "monthChange", title: "当月涨幅%", width: 76, align: "end" },
  ...sessionColumns,
  { key: "pitVolume", title: "期权成交量", width: 76, align: "end" },
  { key: "pitInterest", title: "期权持仓量", width: 76, align: "end" },
  ...metadataColumns,
];

function panePoints(size: { width: number; height: number }) {
  const ratio = pixelRatio() || 1;
  const surface = windowSize();
  const toPoints = (value: number, surfaceValue: number) =>
    surfaceValue > 0 && value > surfaceValue + 8 ? value / ratio : value;
  return {
    width: toPoints(size.width, surface.width),
    height: toPoints(size.height, surface.height),
  };
}

const industryTabs: { label: string; products: string }[] = [
  { label: "股指期货", products: "300股指|50股指|500股指|1000股指" },
  { label: "国债期货", products: "二年债|五年债|十年债|三十年债" },
  { label: "贵金属", products: "沪金|沪银|铂|钯" },
  { label: "有色金属", products: "沪铝|沪铜|沪锌|沪铅|沪镍|沪锡|氧化铝|铝合金|国际铜|工业硅|多晶硅|碳酸锂|氢氧化锂" },
  { label: "黑色金属", products: "螺纹钢|铁矿石|热卷|不锈钢|线材|硅铁|锰硅" },
  { label: "煤炭", products: "焦煤|焦炭|动力煤" },
  { label: "轻工", products: "玻璃|纸浆|双胶纸|瓦楞原纸|原木|纤维板|胶合板" },
  { label: "石油", products: "原油|燃料油|LU燃油|沥青|液化气" },
  { label: "化工", products: "PTA|短纤|瓶片|甲醇|尿素|纯碱|对二甲苯|烧碱|聚乙烯|PVC|乙二醇|丙烯|聚丙烯|纯苯|苯乙烯|BR橡胶|橡胶|20号胶" },
  { label: "油脂油料", products: "豆二|豆粕|豆油|菜籽油|菜籽粕|豆一|棕榈油|葵花籽油|花生" },
  { label: "谷物", products: "玉米|豆一|淀粉|强麦|普麦|粳米|早籼稻|粳稻|晚籼稻" },
  { label: "软商品", products: "棉花|白糖|棉纱" },
  { label: "农副", products: "生猪|鸡蛋|苹果|红枣" },
  { label: "航运", products: "集运欧线" },
];

/** 上海黄金交易所 has spot contracts: no quantity without a price, and no interest at all. */
function blankUnusedCells(cells: Record<string, QuoteCell>, row: { openInterest: string }) {
  if (cells.bid.tone === "missing") cells.bidVolume = quoteText();
  if (cells.ask.tone === "missing") cells.askVolume = quoteText();
  if (Number(row.openInterest) > 0) return;
  for (const key of ["openInterest", "dailyInterest", "currentInterest"]) cells[key] = quoteText();
}

let boardScrollKey = "";

const quoteCategory = signal("首页");
const hyperliquidOpen = signal(false);
const hyperliquidDetailOpen = signal(false);
const quotePage = signal("行业板块");
/** The own list 首页 comes back to. */
let ownList = "主力合约";
const industryTab = signal("股指期货");
const stockGroup = signal("分类查找");
const boardTab = "期货行业分类";
const bottomTab = signal("主力合约");
const warnReady = signal(0);
const optionMetric = signal("全部");
const optionSortKey = signal("全部");
const optionSortMenu = signal(false);
const optionShowCall = signal(true);
const optionShowPut = signal(true);
const optionRankMode = signal(false);
const optionMonth = signal("");
const optionFilterField = signal("涨幅%");
const optionFilterCompare = signal("大于等于");
const optionFilterValue = signal("");
const optionConditions = signal<{ field: string; compare: string; value: string }[]>([]);
const optionFilterFieldMenu = signal(false);
const optionFilterCompareMenu = signal(false);
const optionFollowHint = signal(true);

function optionBoardOpen() {
  return bottomTab() === boardTab && quoteCategory() === "期权";
}

export function currentQuoteTitle() {
  if (hyperliquidOpen()) return "Hyperliquid";
  if (optionBoardOpen()) {
    return optionChainPage(quotePage()) ? "期权链" : quotePage() || "期权";
  }
  return bottomTab() === boardTab
    ? quotePage() === "行业板块" ? boardTab : pageLabel(quoteCategory(), quotePage()) || quoteCategory()
    : bottomTab();
}

const sideTabs: { label: string; section: string }[] = [
  { label: "首页", section: "国内期货" },
  { label: "期货", section: "国内期货" },
  { label: "期权", section: "国内期货" },
  { label: "外盘", section: "外盘期货" },
  { label: "场外OTC", section: "场外OTC" },
  { label: "股票", section: "海外股票市场" },
];

export const OWN_LISTS = ["自选", ...(TRADE_ENTRIES ? ["持仓列表"] : []), "预警合约", "主力合约", "期权主力合约", "浏览记录"];

/** The category and page on screen, or null while one of the own lists of 首页 is shown. */
export function boardPage(): { category: string; page: string } | null {
  return bottomTab() === boardTab ? { category: quoteCategory() === "首页" ? "期货" : quoteCategory(), page: quotePage() } : null;
}

/** A list opened from the menu of a tab, such as 股指ETF of 中金所 → ETF基金. */
const linkedPage = signal("");
const linkMenu = signal("");

/** The entries of a tab that opens a menu, such as 外盘关联. */
function tabLinks(tab: string): QuoteLinkDto[] {
  if (quoteCategory() !== "期货") return [];
  try {
    return Core.quoteTabMenu("期货", quotePage(), tab);
  } catch {
    return [];
  }
}

/** The row a tab leads to: the product tabs of an exchange page share one list. */
function tabStart(tab: string): number {
  if (quoteCategory() !== "期货" && quoteCategory() !== "外盘") return 0;
  try {
    return Core.quoteTabStart(quoteCategory(), quotePage(), tab);
  } catch {
    return 0;
  }
}

const ranked = () => bottomTab() === boardTab && RANK_TABS[quotePage()] !== undefined;

/** The row above the bookmarks: the lists or product groups of the open page. */
function TabRow(props: { children: JSX.Element }) {
  return (
    <Scroll horizontal class="h-6 shrink-0 border-t border-[#33373e] bg-[#1b1d22]" scrollbar={false}>
      <View class="h-6 flex-row items-center pl-6">{props.children}</View>
    </Scroll>
  );
}

function VerticalTab(props: { label: string; selected: boolean; onPress: () => void }) {
  return (
    <View
      class={`h-9 shrink-0 flex-row items-center border-l-2 transition-colors duration-100 hover:bg-[#2b2e33] active:bg-[#383d45] ${props.selected ? "border-[#d8d800] bg-[#2a2a2a]" : "border-transparent bg-transparent"}`}
      style={{ cursor: "pointer" }}
      accessibilityLabel={props.label}
      onPress={props.onPress}
    >
      <Text
        style={{ fontSize: 13, lineHeight: 18, numberOfLines: 1, fontWeight: props.selected ? "600" : "400" }}
        class={`px-3 ${props.selected ? "text-accent-foreground" : "text-[#b8b8b8]"}`}
      >
        {props.label}
      </Text>
    </View>
  );
}

/** The screening page on screen, if any. */
function screenKind(): "股票" | "期货" | "" {
  if (bottomTab() !== boardTab) return "";
  if (quoteCategory() === "股票" && quotePage() === STOCK_SCREEN) return "股票";
  if ((quoteCategory() === "期货" || quoteCategory() === "首页") && quotePage() === FUTURES_SCREEN) return "期货";
  return "";
}

export function quotePages(category: string): string[] {
  contractCatalogStatus();
  try {
    const pages = Core.quotePages(category).map((item) => item.label);
    if (pages.length > 0) {
      if (category === "股票") return [...pages, STOCK_SCREEN];
      if (category === "期货" || category === "首页") return [...pages, FUTURES_SCREEN];
      return pages;
    }
  } catch {
    return [];
  }
  return category === "首页" || category === "期货" ? ["行业板块"] : [];
}

function cashBoard() {
  return quoteCategory() === "场外OTC" || quoteCategory() === "股票";
}

function boardItems(): string[] {
  if (quoteCategory() !== "股票" || screenKind()) return [];
  contractCatalogStatus();
  quotePage();
  stockGroup();
  try {
    return Core.quoteTabItems(quoteCategory(), quotePage(), stockGroup()).map((item) => item.label);
  } catch {
    return [];
  }
}

function boardTabs(): { label: string; products: string }[] {
  contractCatalogStatus();
  quotePage();
  quoteCategory();
  if (screenKind()) return [];
  const ranks = RANK_TABS[quotePage()];
  if (ranks) return ranks.map((label) => ({ label, products: "" }));
  try {
    const labels = Core.quoteTabs(quoteCategory(), quotePage()).map((item) => item.label);
    if (labels.length > 0) {
      return labels.map((label) => ({
        label,
        products: industryTabs.find((item) => item.label === label)?.products ?? "",
      }));
    }
  } catch {
    return industryTabs;
  }
  if (quoteCategory() === "首页" || quoteCategory() === "期货") {
    try {
      const labels = Core.industryTabs().map((item) => item.label);
      if (labels.length > 0) {
        return labels.map((label) => ({
          label,
          products: industryTabs.find((item) => item.label === label)?.products ?? "",
        }));
      }
    } catch {
      return industryTabs;
    }
    return industryTabs;
  }
  return [];
}

function resetBoard(category: string) {
  linkedPage.set("");
  linkMenu.set("");
  const pages = (() => {
    try {
      return Core.quotePages(category).map((item) => item.label);
    } catch {
      return [] as string[];
    }
  })();
  const page = category === "期权"
    ? "上期所期权"
    : pages[0] ?? (category === "首页" || category === "期货" ? "行业板块" : "");
  quotePage.set(page);
  optionMetric.set("全部");
  optionSortKey.set("全部");
  optionSortMenu.set(false);
  optionRankMode.set(false);
  optionMonth.set("");
  optionFilterFieldMenu.set(false);
  optionFilterCompareMenu.set(false);
  try {
    const tabs = Core.quoteTabs(category, page).map((item) => item.label);
    const group = tabs[0] ?? (category === "股票" ? "" : "股指期货");
    stockGroup.set(group);
    if (category === "股票") {
      const items = Core.quoteTabItems(category, page, group).map((item) => item.label);
      industryTab.set(items[0] ?? group);
    } else {
      industryTab.set(tabs[0] ?? "");
    }
  } catch {
    industryTab.set("股指期货");
  }
}

/** The product tab of a 场外OTC or 股票 page as the native list knows it. */
function cashLeaf(): string {
  if (quoteCategory() === "股票") return industryTab();
  const tabs = boardTabs();
  return (tabs.find((item) => item.label === industryTab()) ?? tabs[0])?.label ?? "";
}

/** The names of the open list in order, without the cost of reading every quote. */
function localSymbols(): string[] {
  contractCatalogStatus();
  if (screenKind()) return [];
  if (bottomTab() !== boardTab || !cashBoard() || linkedPage() || ranked()) return localContracts(false).map((row) => row.symbol);
  try {
    return Core.quoteContractSymbols(quoteCategory(), quotePage(), cashLeaf());
  } catch {
    return [];
  }
}

function localContracts(live = true): ContractLookupDto[] {
  contractCatalogStatus();
  if (live) liveQuoteTick();
  try {
    if (screenKind()) return [];
    if (bottomTab() === "持仓列表") {
      return [];
    }
    if (bottomTab() === "浏览记录") {
      return quoteBrowseSymbols()
        .map((symbol) => {
          try {
            return Core.lookupContract(symbol);
          } catch {
            return null;
          }
        })
        .filter((row): row is ContractLookupDto => row !== null);
    }
    if (bottomTab() === "主力合约") {
      return Core.mainFuturesContracts(200);
    }
    if (bottomTab() === "期权主力合约" || (optionBoardOpen() && quotePage() === "期权主力合约")) {
      return Core.optionMainContracts(0);
    }
    if (optionBoardOpen() && quotePage() === "平值期权") {
      return Core.atmOptionContracts(0);
    }
    if (optionBoardOpen() && quotePage() === "期权VIX指数") {
      return Core.optionVixContracts(0);
    }
    if (optionBoardOpen() && quotePage() === "标的排名") {
      return Core.optionUnderlyingRank(0);
    }
    if (optionBoardOpen() && quotePage() === "期权条件筛选") {
      return Core.optionMainContracts(0);
    }
    if (optionBoardOpen() && quotePage() === "我的关注") {
      const tabs = Core.quoteTabs("期权", "我的关注");
      const tab = tabs.find((item) => item.label === industryTab()) ?? tabs[0];
      return tab ? Core.quoteContracts("期权", "我的关注", tab.label) : [];
    }
    if (ranked()) return Core.quoteContracts(quoteCategory(), quotePage(), "");
    if (linkedPage()) return Core.quoteContracts("期货", linkedPage(), "");
    const tabs = boardTabs();
    if (cashBoard()) return Core.quoteContracts(quoteCategory(), quotePage(), cashLeaf());
    const tab = tabs.find((item) => item.label === industryTab()) ?? tabs[0] ?? industryTabs[0];
    const leaf = tab?.label ?? industryTab();
    const folderRows = Core.quoteList(quoteCategory(), quotePage(), leaf || "");
    if (folderRows.length > 0) {
      return folderRows;
    }
    // Without a product the native list would hold every option there is.
    if (quoteCategory() === "期权") return tab?.products ? Core.optionContracts(tab.products, 200) : [];
    if (quoteCategory() === "首页" || quoteCategory() === "期货") {
      const rows = Core.industryContracts(tab?.label ?? industryTab());
      return rows.length > 0 ? rows : Core.contractsForProducts(tab?.products ?? "");
    }
    return [];
  } catch {
    return [];
  }
}

const knownTotals = new Map<string, OptionTotalsDto>();

/** The option totals of a row of 标的排名; the same object as long as nothing changed. */
function rankTotals(symbol: string, totals: OptionTotalsDto): { totals: OptionTotalsDto } {
  const known = knownTotals.get(symbol);
  if (known && (Object.keys(totals) as (keyof OptionTotalsDto)[]).every((key) => known[key] === totals[key])) return { totals: known };
  knownTotals.set(symbol, totals);
  return { totals };
}

function localWarnings(): PriceWarnDto[] {
  warnReady();
  contractCatalogStatus();
  try {
    return Core.priceWarnings();
  } catch {
    return [];
  }
}

type BoardView = { category: string; page: string; group: string; tab: string; bottom: string };

export function quoteView(): BoardView {
  return { category: hyperliquidOpen() ? "Hyperliquid" : quoteCategory(), page: quotePage(), group: stockGroup(), tab: industryTab(), bottom: bottomTab() };
}

export function restoreQuoteView(view: BoardView) {
  showQuoteBoard(view.category, view.page, view.tab, view.group);
  bottomTab.set(view.bottom);
}

/** Shows one of the lists below the board: 自选, 主力合约, 期权主力合约… */
export function showBottomTab(tab: string) {
  hyperliquidOpen.set(false);
  if (tab === "期权主力合约") {
    optionMetric.set("涨幅");
    optionSortKey.set("全部");
    optionRankMode.set(false);
  }
  if (tab === "预警合约") {
    warnReady.set(warnReady() + 1);
    void refreshConditions();
    void refreshPriceWarnings();
  }
  if (tab !== boardTab) {
    ownList = tab;
    quoteCategory.set("首页");
  }
  bottomTab.set(tab);
  setWorkspace("quotes");
}

/** A bookmark of the bottom row. */
export function showQuotePage(category: string, page: string) {
  showQuoteBoard(category, page);
  if (category !== "期权") return;
  optionMetric.set(page === "期权主力合约" || page === "平值期权" ? "涨幅" : "全部");
}

/** The last bid and ask of each contract, for 与上一笔比较决定红绿. */
const lastPrices = new Map<string, { price: number; tone: QuoteCell["tone"] }>();

function tickTone(key: string, raw: string): QuoteCell["tone"] {
  const price = Number(raw);
  const before = lastPrices.get(key);
  if (before && before.price === price) return before.tone;
  const tone = !before || !price ? "neutral" : price > before.price ? "up" : "down";
  lastPrices.set(key, { price, tone });
  return tone;
}

function applyOptions(cells: Record<string, QuoteCell>, row: { symbol: string; last: string; bid: string; ask: string }) {
  const set = options.get();
  if (set.priceColor === "与上一笔比较决定红绿") {
    for (const side of ["bid", "ask"] as const) {
      const tone = tickTone(`${row.symbol}|${side}`, row[side]);
      if (cells[side].tone !== "missing") cells[side] = { ...cells[side], tone };
    }
  }
  if (cells.change.tone === "missing" && (cells.previousSettlement.tone !== "missing" || cells.previousClose.tone !== "missing")) {
    const digits = "decimal" in row ? Number(row.decimal) || 0 : 0;
    cells.change = { text: (0).toFixed(digits), tone: "neutral" };
    cells.changePct = { text: "0.00%", tone: "neutral" };
    if (cells.speed.tone === "missing") cells.speed = { text: "0.00%", tone: "neutral" };
    if (cells.volume.tone === "missing") cells.volume = { text: "0", tone: "normal" };
  }
  if (set.interestColor === "不变色" && cells.currentInterest.tone !== "missing") cells.currentInterest = { ...cells.currentInterest, tone: "normal" };
  const last = Number(row.last);
  if (set.limitHighlight && last > 0 && "riseLimit" in row && "fallLimit" in row) {
    const rise = Number(row.riseLimit);
    const fall = Number(row.fallLimit);
    if (rise > 0 && last >= rise) cells.last = { ...cells.last, limit: "up" };
    else if (fall > 0 && last <= fall) cells.last = { ...cells.last, limit: "down" };
  }
  return cells;
}

export function showHyperliquidContract(symbol: string, name: string) {
  requestHyperliquidContract(symbol, name);
  hyperliquidDetailOpen.set(true);
  showQuoteBoard("Hyperliquid");
}

/** Switches the 行情 workspace to a category, page, tab and stock group (used by the shell 板块 menu). */
export function showQuoteBoard(category: string, page?: string, tab?: string, group?: string) {
  if (category === "Hyperliquid") {
    hyperliquidOpen.set(true);
    setWorkspace("quotes");
    return;
  }
  hyperliquidOpen.set(false);
  // 首页 only holds the own lists; the board it once showed is the one of 期货.
  if (category === "首页") category = "期货";
  quoteCategory.set(category);
  setSection(
    category === "外盘"
      ? "外盘期货"
      : category === "场外OTC"
        ? "场外OTC"
        : category === "股票"
          ? "海外股票市场"
          : "国内期货",
  );
  resetBoard(category);
  if (page) {
    quotePage.set(page);
    try {
      const tabs = RANK_TABS[page] ?? Core.quoteTabs(category, page).map((item) => item.label);
      const nextGroup = group ?? tabs[0] ?? "";
      stockGroup.set(nextGroup);
      const items = category === "股票" ? Core.quoteTabItems(category, page, nextGroup).map((item) => item.label) : tabs;
      industryTab.set(tab ?? items[0] ?? nextGroup);
    } catch {
      industryTab.set(tab ?? "");
    }
  }
  bottomTab.set(boardTab);
  setWorkspace("quotes");
}

export function QuoteWorkbench() {
  const showWatchlist = () => bottomTab() === "自选";
  const insideBoard = () => bottomTab() === boardTab;
  const showOptions = () => optionBoardOpen() || bottomTab() === "期权主力合约";
  const optionProducts = () => {
    contractCatalogStatus();
    if (!optionBoardOpen()) return [] as string[];
    try {
      return Core.quoteTabs("期权", quotePage()).map((item) => item.label);
    } catch {
      return [];
    }
  };
  const optionSource = () => {
    liveQuoteTick();
    contractCatalogStatus();
    quotePage();
    industryTab();
    optionMetric();
    optionSortKey();
    optionShowCall();
    optionShowPut();
    optionConditions();
    if (!showOptions()) return [] as ContractLookupDto[];
    let rows = localContracts();
    if (optionRankPage(quotePage()) || quotePage() === "期权条件筛选" || bottomTab() === "期权主力合约") {
      rows = filterOptionSide(rows, optionShowCall(), optionShowPut());
    }
    if (quotePage() === "期权条件筛选") {
      rows = applyOptionConditions(rows, optionConditions());
    } else if (optionRankPage(quotePage()) || bottomTab() === "期权主力合约") {
      const key = optionMetric() !== "全部" ? optionMetric() : optionSortKey();
      rows = sortOptionRows(rows, key);
    } else if (quotePage() === "标的排名") {
      const totals = Core.optionTotals(rows.map((row) => row.symbol));
      rows = sortOptionRows(rows.map((row, index) => ({ ...row, ...rankTotals(row.symbol, totals[index]) })), optionSortKey());
    }
    return rows;
  };
  const chainOpen = () => showOptions() && optionChainPage(optionPage());
  /** All months of a product; only the month on screen is read again with every quote. */
  const chainContracts = computed(() => chainOpen() ? localContracts(false) : []);
  const chainSeries = computed(() => optionSeries(chainContracts()));
  const chainMonth = computed(() => {
    let remembered = "";
    try {
      remembered = Core.optionLastUnderlying(quotePage());
    } catch {
      remembered = "";
    }
    return preferredSeries(chainContracts(), chainSeries(), optionMonth(), remembered);
  });
  const chainSymbols = computed(() => chainContracts().filter((row) => row.monthCode === chainMonth()).map((row) => row.symbol));
  let shownOptions: ContractLookupDto[] = [];
  const optionRows = computed(() => {
    if (!chainOpen()) return (shownOptions = keepUnchangedRows(shownOptions, optionSource()));
    liveQuoteTick();
    return (shownOptions = keepUnchangedRows(shownOptions, Core.lookupContracts(chainSymbols())));
  });
  const tableSize = signal({ width: 0, height: 0 });
  const listViewport = signal({ width: 0, height: 0 });
  const liveBoardStart = signal(0);
  const highlightedQuote = signal("");
  const openQuotedChart = (symbol: string) => {
    rememberBrowse(symbol);
    setChartBoardSymbols(boardSymbols());
    setWorkspace("kline");
    setHistoryPeriod("日线");
    void loadLocalHistory(symbol);
  };
  const pressQuotedRow = (symbol: string, clickCount?: number) => {
    if (clickCount === 2 && highlightedQuote() === symbol) {
      openQuotedChart(symbol);
      return;
    }
    highlightedQuote.set(symbol);
  };
  let optionSummaryHeight = 0;
  const sourceColumns = () => {
    const main = bottomTab() === "主力合约";
    const page = quotePage();
    const columns = showOptions()
      ? optionColumns
      : quoteCategory() === "场外OTC"
        ? page === "伦敦金"
          ? londonColumns
          : page === "上海黄金交易所"
            ? goldColumns
            : fxColumns
        : ranked() && page === "商品分类指数"
          ? commodityColumns
        : page === "外盘加权"
          ? abroadWeightColumns
        : quoteCategory() === "外盘" && !main
          ? page === "外盘行业板块" || page === "外盘主力合约" ? abroadColumns : page.includes("LME") ? lmeColumns : abroadExchangeColumns
        : ranked()
          ? mainColumns
        : linkedPage() && !main
          ? stockColumns
        : quoteCategory() === "股票"
          ? page === "香港股票" || page === "香港内资股"
            ? hkColumns
            : page === "美国股票"
              ? usColumns
              : page === "全球股票指数"
                ? indexColumns
                : stockColumns
          : main
            ? mainColumns
            : boardColumns;
    return columns.map((column) => {
      const width = column.width ?? 72;
      if (compactChinese()) return { ...column, width };
      const title = tr(column.title ?? "");
      const needed = column.key === "name" ? 210 : Math.ceil(title.length * 7.4) + 16;
      return { ...column, width: Math.max(width, needed) };
    });
  };
  const paneSize = () => {
    const viewport = listViewport();
    const measured = panePoints(viewport.width > 1 ? viewport : tableSize());
    const surface = windowSize();
    const fallbackWidth = Math.max(0, (surface.width || 0) - 24 - 14);
    const fallbackHeight = Math.max(0, (surface.height || 0) - 168);
    // The list viewport is the width the rows must paint; a short measure leaves a black strip beside the scrollbar.
    const width = measured.width > 1 ? measured.width : fallbackWidth;
    const height = measured.height > 100 ? measured.height : fallbackHeight;
    return { width, height };
  };
  const tableWidth = () => grid().reduce((sum, column) => sum + column.width, 0);
  const boardWidth = () => quoteBoardFillWidth(tableWidth(), paneSize().width);
  const fillerWidth = () => Math.max(0, boardWidth() - tableWidth());
  /** The page's contracts in order. */
  const pageSymbols = computed(() => bottomTab() === "预警合约" || showWatchlist() || showOptions() ? [] : localSymbols());
  const rowTotal = () => showWatchlist() ? quoteRows().length : showOptions() ? optionRows().length : pageSymbols().length;
  const longPage = () => rowTotal() > 9999;
  const defaultGrid = computed(() => longPage() ? sourceColumns().map((column) => column.key === "index" ? { ...column, width: column.width + 14 } : column) : sourceColumns());
  const layoutKey = computed(() => defaultGrid().map((column) => column.key).join(","));
  const columnLayout = () => quoteColumnLayouts.get()[layoutKey()] ?? emptyColumnLayout();
  const widthKey = (key: string) => `${language()}:${key}`;
  const resizePreview = signal<{ layout: string; key: string; width: number } | null>(null);
  const resizing = signal("");
  const arrangedColumns = computed(() => orderedColumns(defaultGrid(), columnLayout().order));
  const grid = computed(() => {
    const layout = columnLayout();
    const preview = resizePreview();
    return arrangedColumns()
      .filter((column) => column.key === "name" || !layout.hidden.includes(column.key))
      .map((column) => {
        if (preview && preview.layout === layoutKey() && preview.key === column.key) return { ...column, width: preview.width };
        const custom = layout.widths[widthKey(column.key)];
        return custom === undefined ? column : { ...column, width: custom };
      });
  });
  const resizeGuideX = computed(() => {
    const key = resizing();
    if (!key) return 0;
    let x = 0;
    for (const column of grid()) {
      x += column.width;
      if (column.key === key) return x;
    }
    return 0;
  });
  const updateColumns = (change: (layout: QuoteColumnLayout) => QuoteColumnLayout) => {
    const key = layoutKey();
    const current = quoteColumnLayouts.get();
    const layout = current[key] ?? emptyColumnLayout();
    quoteColumnLayouts.set({ ...current, [key]: change({ order: [...layout.order], hidden: [...layout.hidden], widths: { ...layout.widths } }) });
  };

  const sortView = computed(() => `${bottomTab()}|${quoteCategory()}|${quotePage()}|${industryTab()}|${linkedPage()}|${stockGroup()}`);
  const sortState = linkedSignal<{ view: string; key: string; descending: boolean } | null>(() => {
    sortView();
    return null;
  });
  const activeSort = computed(() => {
    const sort = sortState();
    return sort && sort.view === sortView() ? sort : null;
  });
  /** The first row that is built: a long page only keeps the rows around the visible ones. */
  const firstRow = () => Math.min(liveBoardStart(), Math.max(0, rowTotal() - pageQuoteLimit()));
  /** The visible row the built window is laid around; all subscribed rows at once made a page change slow. */
  const viewRow = signal(0);
  const buildCount = () => Math.ceil(paneSize().height / QUOTE_ROW_HEIGHT / BUILD_STEP) * BUILD_STEP + 2 * BUILD_MARGIN + BUILD_STEP;
  const buildStart = computed(() => Math.max(firstRow(), Math.min(viewRow() - BUILD_MARGIN, rowTotal() - buildCount())));
  const buildEnd = computed(() => Math.min(rowTotal(), firstRow() + pageQuoteLimit(), buildStart() + buildCount()));
  const rowsBelow = () => Math.max(0, rowTotal() - buildEnd());
  const lookAt = (first: number) => {
    const row = Math.max(0, Math.floor(first / BUILD_STEP) * BUILD_STEP);
    if (row !== viewRow()) viewRow.set(row);
  };
  const allBoardRows = () => {
    if (showWatchlist()) return quoteRows();
    if (showOptions()) return optionRows();
    if (ranked() && industryTab() !== "行业") return rankRows(localContracts(), industryTab());
    if (pageSymbols().length <= pageQuoteLimit()) return localContracts();
    return Core.lookupContracts(pageSymbols());
  };
  type BoardRow = ReturnType<typeof allBoardRows>[number];
  const rowCells = (row: BoardRow, index: number): Record<string, QuoteCell> => {
    const closeBasis = (cashBoard() || (insideBoard() && linkedPage() !== "")) && !(quoteCategory() === "场外OTC" && quotePage() === "上海黄金交易所");
    const cells: Record<string, QuoteCell> = {
      ...quoteNumbers({ ...row, basis: closeBasis ? "close" : "settlement" }),
      index: quoteText(String(index + 1)),
      name: quoteText(row.name || row.symbol),
      exchange: quoteText(row.market),
      code: quoteText(row.symbol),
      nameId: quoteText(row.nameId),
      dynamic: quoteText(row.dynamic),
      time: quoteText("quoteTime" in row ? row.quoteTime : undefined),
      quoteUnit: quoteText(row.quoteUnit),
      tradeUnit: quoteTradeUnit(row.contractUnit, row.tradeUnit),
      lastTradeDate: quoteDate(row.lastTradeDate, row.symbol, row.market),
      expiry: quoteText(row.lastTradeDate),
      strike: quoteText("strike" in row ? row.strike : undefined),
      optionType: quoteText("optionType" in row ? row.optionType : undefined),
    };
    if (quotePage() === "上海黄金交易所") blankUnusedCells(cells, row);
    return cells;
  };

  /** Long lists are sorted again every few seconds, so live ticks do not block the table. */
  const sortRefresh = signal(0);
  effect(() => {
    const sort = activeSort();
    if (!sort || TEXT_COLUMNS.has(sort.key) || ["index", "lastTradeDate", "expiry", "strike"].includes(sort.key)) return;
    const timer = setInterval(() => {
      if (untracked(rowTotal) > 400) sortRefresh.set(untracked(sortRefresh) + 1);
    }, 3000);
    return () => clearInterval(timer);
  });
  let previousSorted: string[] | null = null;
  const sortedSymbols = computed<string[] | null>(() => {
    const sort = activeSort();
    if (!sort || bottomTab() === "预警合约") {
      previousSorted = null;
      return null;
    }
    contractCatalogStatus();
    watchlistReady();
    const total = rowTotal();
    if (total > 400) sortRefresh();
    else liveQuoteTick();
    // Long lists still follow changes to the list itself.
    pageSymbols();
    if (showWatchlist()) quoteRows();
    if (showOptions() && total <= 400) optionRows();
    const all = total > 400 ? untracked(allBoardRows) : allBoardRows();
    const sorted = sortQuoteRows<BoardRow>(all, sort.key, sort.descending, (row, index) => {
      const cells = rowCells(row, index);
      if (sort.key === "change" || sort.key === "changePct" || sort.key === "speed" || sort.key === "volume") {
        if (cells.change.tone === "missing" && (cells.previousSettlement.tone !== "missing" || cells.previousClose.tone !== "missing")) {
          if (sort.key === "change") return quoteText("0");
          if (sort.key === "changePct" || sort.key === "speed") return quoteText("0.00%");
          if (sort.key === "volume") return quoteText("0");
        }
      }
      return cells[sort.key];
    }).map((row) => row.symbol);
    if (previousSorted && previousSorted.length === sorted.length && previousSorted.every((symbol, index) => symbol === sorted[index])) return previousSorted;
    previousSorted = sorted;
    return sorted;
  });

  const windowRows = () => {
    const start = firstRow();
    const end = start + pageQuoteLimit();
    const sorted = sortedSymbols();
    if (sorted) {
      const slice = sorted.slice(start, end);
      if (!showWatchlist() && !showOptions() && pageSymbols().length > pageQuoteLimit()) return Core.lookupContracts(slice);
      const current = new Map<string, BoardRow>();
      const source: BoardRow[] = showWatchlist() ? quoteRows() : showOptions() ? optionRows() : localContracts();
      for (const row of source) current.set(row.symbol, row);
      return slice.map((symbol) => current.get(symbol)).filter((row): row is BoardRow => row !== undefined);
    }
    if (showWatchlist()) return quoteRows().slice(start, end);
    if (showOptions()) return optionRows().slice(start, end);
    if (ranked() && industryTab() !== "行业") return rankRows(localContracts(), industryTab()).slice(start, end);
    if (pageSymbols().length <= pageQuoteLimit()) return localContracts();
    return Core.lookupContracts(pageSymbols().slice(start, end));
  };
  const optionPage = () => (bottomTab() === "期权主力合约" ? "期权主力合约" : quotePage());
  const boardSymbols = computed(() => {
    bottomTab();
    quoteCategory();
    quotePage();
    industryTab();
    contractCatalogStatus();
    watchlistReady();
    liveBoardStart();
    if (bottomTab() === "预警合约") return [] as string[];
    const own = showWatchlist() ? quoteRows() : showOptions() ? optionRows() : undefined;
    if (chainOpen()) {
      const product = industryTab();
      return [
        chainContracts().find((row) => row.monthCode === chainMonth())?.underlying ?? "",
        optionVixSymbol(product),
        syntheticSymbol(optionPage(), product, chainMonth()),
        ...chainSymbols(),
      ].filter(Boolean).slice(0, pageQuoteLimit());
    }
    const end = firstRow() + pageQuoteLimit();
    const sorted = sortedSymbols();
    const symbols = sorted
      ? sorted.slice(firstRow(), end)
      : own ? own.slice(firstRow(), end).map((row) => row.symbol) : pageSymbols().slice(firstRow(), end);
    // The option lists are sorted by live values; a new order is no new subscription.
    return showOptions() ? symbols.sort() : symbols;
  });

  /** Scrolls to the rows of a product tab, or to the top of any other list. */
  const showTab = (tab: string) => {
    const start = insideBoard() && !linkedPage() && !untracked(activeSort) ? tabStart(tab) : 0;
    lookAt(start);
    liveBoardStart.set(start > 0 ? liveBoardWindowStart(rowTotal(), start, paneSize().height / QUOTE_ROW_HEIGHT, pageQuoteLimit()) : 0);
    // The rows of another page are laid out only after this turn.
    setTimeout(() => verticalScroll?.scrollTo({ y: start * QUOTE_ROW_HEIGHT, animated: false }), 0);
  };
  const scrollX = signal(0);
  let horizontalScroll: ScrollRef | undefined;
  let verticalScroll: ScrollRef | undefined;
  effect(() => {
    const key = `${bottomTab()}|${quoteCategory()}|${quotePage()}|${industryTab()}|${linkedPage()}`;
    if (key === boardScrollKey) return;
    boardScrollKey = key;
    scrollX.set(0);
    horizontalScroll?.scrollTo({ x: 0, animated: false });
    untracked(() => showTab(industryTab()));
  });

  effect(() => {
    const symbols = boardSymbols();
    // The screening page subscribes its own batches.
    if (untracked(screenKind)) return;
    startLiveQuotes(symbols);
  });

  const rows = computed(() => {
    liveQuoteTick();
    if (bottomTab() === "预警合约") return [];
    const start = buildStart();
    return windowRows().slice(start - firstRow(), buildEnd() - firstRow()).map((row, index) => {
      const cells = rowCells(row, start + index);
      return { cells: applyOptions(cells, row), symbol: row.symbol, main: row.isMainContract, delayed: "delayed" in row && row.delayed, pad: false as const };
    });
  });
  const displayRows = computed(() => {
    const data = rows();
    const body = Math.max(0, (paneSize().height || 0) - QUOTE_HEADER_HEIGHT);
    const pad = quoteBoardPadCount(rowTotal(), body, QUOTE_ROW_HEIGHT);
    if (pad === 0 || rowsBelow() > 0) return data;
    return [
      ...data,
      ...Array.from({ length: pad }, (_, index) => ({
        cells: {} as Record<string, QuoteCell>,
        symbol: "",
        main: false,
        delayed: false,
        pad: true as const,
        padKey: `pad-${index}`,
      })),
    ];
  });
  const warnings = computed(() => bottomTab() === "预警合约" ? localWarnings() : []);
  const atmOptions = computed(() => [] as ContractLookupDto[]);

  const setSort = (key: string, descending?: boolean) => {
    batch(() => {
      sortState.set(key && descending !== undefined ? { view: sortView(), key, descending } : null);
      lookAt(0);
      liveBoardStart.set(0);
    });
    setTimeout(() => verticalScroll?.scrollTo({ y: 0, animated: false }), 0);
  };
  const cycleSort = (key: string) => {
    if (key === "direction") return;
    const current = activeSort();
    const firstDescending = !(TEXT_COLUMNS.has(key) || key === "index");
    if (!current || current.key !== key) setSort(key, firstDescending);
    else if (current.descending === firstDescending) setSort(key, !firstDescending);
    else setSort("");
  };

  const moveTo = (key: string, target: string) => {
    const visible = grid().map((column) => column.key);
    if (key === target || key === "direction") return;
    let destination = target;
    if (destination === "direction") destination = visible.find((item) => item !== "direction") ?? target;
    const order = arrangedColumns().map((column) => column.key);
    const next = moveColumn(order, key, destination);
    if (next !== order) updateColumns((layout) => ({ ...layout, order: next }));
  };
  const setColumnWidth = (key: string, width: number | null) => {
    const field = widthKey(key);
    updateColumns((layout) => {
      if (width === null) delete layout.widths[field];
      else layout.widths[field] = clampColumnWidth(width);
      return layout;
    });
  };
  const toggleColumn = (key: string) => {
    if (key === "name" || key === "direction") return;
    const hidden = columnLayout().hidden.includes(key);
    if (!hidden && activeSort()?.key === key) setSort("");
    updateColumns((layout) => ({
      ...layout,
      hidden: hidden ? layout.hidden.filter((item) => item !== key) : [...layout.hidden, key],
    }));
  };
  const resetColumns = () => {
    const key = layoutKey();
    const next = { ...quoteColumnLayouts.get() };
    delete next[key];
    quoteColumnLayouts.set(next);
  };

  let headerGesture: {
    mode: "move" | "resize";
    key: string;
    layout: string;
    startX: number;
    headerX: number;
    width: number;
    moved: boolean;
  } | null = null;
  let suppressHeaderPress = false;
  const columnDrag = signal<{ key: string; target: string } | null>(null);

  const dragTarget = (x: number, headerX: number) => {
    const columns = grid();
    let left = headerX;
    for (const column of columns) {
      if (x < left + column.width) {
        return column.key === "direction" ? columns.find((item) => item.key !== "direction")?.key ?? column.key : column.key;
      }
      left += column.width;
    }
    return columns[columns.length - 1]?.key ?? "";
  };
  const beginHeaderGesture = (mode: "move" | "resize", key: string, event: GestureResponderEvent) => {
    event.stopPropagation();
    suppressHeaderPress = false;
    const columns = grid();
    const index = columns.findIndex((column) => column.key === key);
    if (index < 0) return;
    const before = columns.slice(0, index).reduce((sum, column) => sum + column.width, 0);
    const handleWidth = columns[index].width;
    const offset = mode === "resize" ? handleWidth - RESIZE_HANDLE_WIDTH : 0;
    headerGesture = {
      mode,
      key,
      layout: layoutKey(),
      startX: event.pageX,
      headerX: event.pageX - event.locationX - offset - before,
      width: columns[index].width,
      moved: false,
    };
    resizing.set(mode === "resize" ? key : "");
  };
  const updateHeaderGesture = (event: GestureResponderEvent) => {
    const gesture = headerGesture;
    if (!gesture) return;
    event.stopPropagation();
    if (gesture.layout !== layoutKey()) {
      cancelHeaderGesture();
      return;
    }
    const dx = event.pageX - gesture.startX;
    if (!gesture.moved && Math.abs(dx) < 5) return;
    gesture.moved = true;
    suppressHeaderPress = true;
    if (gesture.mode === "resize") {
      resizePreview.set({ layout: gesture.layout, key: gesture.key, width: clampColumnWidth(gesture.width + dx) });
    } else if (gesture.key !== "direction") {
      const target = dragTarget(event.pageX, gesture.headerX);
      const current = columnDrag();
      if (!current || current.key !== gesture.key || current.target !== target) columnDrag.set({ key: gesture.key, target });
    }
  };
  const cancelHeaderGesture = () => {
    headerGesture = null;
    columnDrag.set(null);
    resizePreview.set(null);
    resizing.set("");
  };
  const endHeaderGesture = (event: GestureResponderEvent) => {
    const gesture = headerGesture;
    if (!gesture) return;
    event.stopPropagation();
    updateHeaderGesture(event);
    const preview = resizePreview();
    const drag = columnDrag();
    cancelHeaderGesture();
    if (!gesture.moved || gesture.layout !== layoutKey()) return;
    if (gesture.mode === "resize" && preview) setColumnWidth(gesture.key, preview.width);
    if (gesture.mode === "move" && drag) moveTo(drag.key, drag.target);
  };

  const columnMenu = (key: string, position: { x: number; y: number }) => {
    const columns = grid();
    const index = columns.findIndex((column) => column.key === key);
    const movable = key !== "direction";
    const left = columns[index - 1];
    const right = columns[index + 1];
    const first = columns.find((column) => column.key !== "direction");
    const last = columns[columns.length - 1];
    const item = (label: string, onSelect: () => void, disabled = false) => ({ label: tr(label), onSelect, disabled });
    void Menu.popup([
      movable && item("升序排列", () => setSort(key, false)),
      movable && item("降序排列", () => setSort(key, true)),
      item("取消排序", () => setSort(""), !activeSort()),
      { type: "separator" },
      movable && item("向左移动", () => left && moveTo(key, left.key), !left || left.key === "direction"),
      movable && item("向右移动", () => right && moveTo(key, right.key), !right),
      movable && item("移到最前", () => first && moveTo(key, first.key), !first || first.key === key),
      movable && item("移到最后", () => last && moveTo(key, last.key), !last || last.key === key),
      { type: "separator" },
      movable && item("隐藏此列", () => toggleColumn(key), key === "name"),
      {
        label: tr("显示栏目"),
        submenu: arrangedColumns()
          .filter((column) => column.key !== "direction")
          .map((column) => ({
            label: tr(column.title ?? column.key),
            checked: column.key === "name" || !columnLayout().hidden.includes(column.key),
            disabled: column.key === "name",
            onSelect: () => toggleColumn(column.key),
          })),
      },
      { type: "separator" },
      movable && item("恢复此列宽度", () => setColumnWidth(key, null), columnLayout().widths[widthKey(key)] === undefined),
      item("恢复默认栏目", resetColumns),
    ], position);
  };

  return (
    <View class="min-h-0 flex-1 flex-row bg-background">
      {options.get().sideBar && !(hyperliquidOpen() && hyperliquidDetailOpen()) ? (
      <Scroll class="w-[108px] shrink-0 border-r border-border bg-[#141414]" scrollbar={false}>
        <View class="gap-1 py-2">
          {sideTabs.map((tab) => (
            <View class="shrink-0">
              {tab.label === "外盘" ? <View class="mx-3 my-1.5 h-px bg-border" /> : null}
              <VerticalTab
                label={tab.label}
                selected={!hyperliquidOpen() && tab.label === quoteCategory()}
                onPress={() => (tab.label === "首页" ? showBottomTab(ownList) : showQuoteBoard(tab.label))}
              />
            </View>
          ))}
          <View class="mx-3 my-1.5 h-px shrink-0 bg-border" />
          <VerticalTab label="Hyperliquid" selected={hyperliquidOpen()} onPress={() => showQuoteBoard("Hyperliquid")} />
        </View>
      </Scroll>
      ) : null}
      <If when={hyperliquidOpen()}><HyperliquidWorkbench onDetailChange={(open) => hyperliquidDetailOpen.set(open)} /></If>
      <If when={!hyperliquidOpen()}>
      <View class="min-h-0 min-w-0 flex-1">
        <View class="min-h-0 flex-1 overflow-hidden" onLayout={(event) => {
          const size = event.bounds.size;
          if (tableSize().width !== size.width || tableSize().height !== size.height) tableSize.set(size);
        }}>
        <If when={screenKind() === "股票"}><QuoteScreener kind="股票" /></If>
        <If when={screenKind() === "期货"}><QuoteScreener kind="期货" /></If>
        <If when={screenKind() === ""}>
        {showOptions() ? (
          <OptionBoard
            page={optionPage()}
            product={industryTab()}
            products={optionChainPage(optionPage()) ? optionProducts() : []}
            rows={optionRows()}
            series={chainMonth()}
            seriesList={chainSeries()}
            width={paneSize().width}
            metric={optionMetric()}
            sortKey={optionSortKey()}
            sortMenu={optionSortMenu()}
            showCall={optionShowCall()}
            showPut={optionShowPut()}
            rankMode={optionRankMode()}
            filterField={optionFilterField()}
            filterCompare={optionFilterCompare()}
            filterValue={optionFilterValue()}
            filterFieldMenu={optionFilterFieldMenu()}
            filterCompareMenu={optionFilterCompareMenu()}
            followHint={optionFollowHint()}
            conditions={optionConditions()}
            onProduct={(label) => {
              industryTab.set(label);
              optionMonth.set("");
            }}
            onSeries={(series) => optionMonth.set(series)}
            onMetric={(label) => {
              optionMetric.set(label);
              optionSortKey.set(label === "涨幅" ? "涨幅%" : label);
            }}
            onSortKey={(label) => {
              optionSortKey.set(label);
              optionMetric.set(label === "涨幅%" ? "涨幅" : OPTION_METRICS.includes(label) ? label : "全部");
            }}
            onSortMenu={(open) => optionSortMenu.set(open)}
            onShowCall={(value) => optionShowCall.set(value)}
            onShowPut={(value) => optionShowPut.set(value)}
            onRankMode={(value) => optionRankMode.set(value)}
            onFilterField={(value) => optionFilterField.set(value)}
            onFilterCompare={(value) => optionFilterCompare.set(value)}
            onFilterValue={(value) => optionFilterValue.set(value)}
            onFilterFieldMenu={(open) => {
              optionFilterFieldMenu.set(open);
              if (open) optionFilterCompareMenu.set(false);
            }}
            onFilterCompareMenu={(open) => {
              optionFilterCompareMenu.set(open);
              if (open) optionFilterFieldMenu.set(false);
            }}
            onAddCondition={() => {
              const value = optionFilterValue().trim();
              if (!value) return;
              optionConditions.set([
                ...optionConditions(),
                { field: optionFilterField(), compare: optionFilterCompare(), value },
              ]);
            }}
            onBatchWatch={() => {
              void addSymbolsToWatchlist(optionRows().map((row) => row.symbol));
            }}
            onDismissFollowHint={() => optionFollowHint.set(false)}
            onRefresh={() => startLiveQuotes(boardSymbols())}
            onVisible={(first, count) => {
              const start = liveBoardWindowStart(rowTotal(), first, count, pageQuoteLimit());
              if (start !== liveBoardStart()) liveBoardStart.set(start);
            }}
            onOpen={openQuotedChart}
          />
        ) : (
        <View class="min-h-0 flex-1">
        <View class="min-h-0 flex-1 flex-row">
        <Scroll
          horizontal
          class="min-h-0 min-w-0 flex-1"
          accessibilityLabel="行情列表"
          scrollbar={false}
          ref={(ref) => { horizontalScroll = ref; }}
          onLayout={(event) => {
            const size = event.bounds.size;
            if (listViewport().width !== size.width || listViewport().height !== size.height) listViewport.set(size);
          }}
          onScroll={({ offset }) => {
            if (scrollX() !== offset.x) scrollX.set(offset.x);
          }}
        >
          <View class="relative min-h-0 flex-col" style={{ minWidth: "100%", width: boardWidth(), height: "100%" }}>
            <View class="shrink-0 overflow-hidden border-b border-[#704819] bg-background" style={{ height: QUOTE_HEADER_HEIGHT }}>
              <View class="h-full w-full flex-row">
              <Each of={grid()} key={(column) => column.key}>
              {(column) => (
                <View
                  class={`relative shrink-0 justify-center overflow-hidden ${column().key === "direction" ? "" : "hover:bg-[#2b3036] active:bg-[#3c4654]"} ${columnDrag()?.target === column().key && columnDrag()?.key !== column().key ? "bg-[#3a4a5a] border-l-2 border-[#e8772e]" : columnDrag()?.key === column().key ? "bg-[#343b45]" : ""}`}
                  style={{ width: column().width, paddingLeft: QUOTE_CELL_PAD, paddingRight: QUOTE_CELL_PAD, cursor: column().key === "direction" ? "default" : "pointer" }}
                  accessibilityLabel={column().key === "direction" ? "" : `行情排序 ${column().title ?? column().key}`}
                  onPress={(event) => {
                    if (suppressHeaderPress && event?.clickCount !== 0) {
                      suppressHeaderPress = false;
                      return;
                    }
                    cycleSort(column().key);
                  }}
                  onContextMenu={(event) => columnMenu(column().key, event.pagePosition)}
                  onTouchStart={(event) => beginHeaderGesture("move", column().key, event)}
                  onTouchMove={(event) => updateHeaderGesture(event)}
                  onTouchEnd={(event) => endHeaderGesture(event)}
                  onTouchCancel={() => cancelHeaderGesture()}
                >
                  <View class={`w-full flex-row items-center ${column().align === "end" ? "justify-center" : ""}`} style={{ pointerEvents: "none" }}>
                    <Text
                      class={`text-[#00c8c8] ${column().align === "end" ? "text-center" : ""}`}
                      style={{ fontSize: QUOTE_HEADER_FONT, numberOfLines: 1 }}
                    >
                      {column().title ?? column().key}
                    </Text>
                    <If when={activeSort()?.key === column().key}>
                      <Text raw class="shrink-0 text-[#e8b04a]" style={{ fontSize: 10 }}>{activeSort()?.descending ? "▼" : "▲"}</Text>
                    </If>
                  </View>
                  <If when={column().key !== "direction"}>
                    <View
                      class={`absolute right-0 top-0 bottom-0 z-10 border-r ${resizing() === column().key ? "border-[#c8a050]" : "border-transparent hover:border-[#8a7848]"}`}
                      style={{ width: RESIZE_HANDLE_WIDTH, cursor: "col-resize" }}
                      accessibilityLabel={`调整列宽 ${column().title ?? column().key}`}
                      focusable={false}
                      onPress={(event) => {
                        if (event?.clickCount === 2) setColumnWidth(column().key, null);
                      }}
                      onTouchStart={(event) => beginHeaderGesture("resize", column().key, event)}
                      onTouchMove={(event) => updateHeaderGesture(event)}
                      onTouchEnd={(event) => endHeaderGesture(event)}
                      onTouchCancel={() => cancelHeaderGesture()}
                    />
                  </If>
                </View>
              )}
              </Each>
              {fillerWidth() > 0 ? <View class="shrink-0" style={{ width: fillerWidth() }} onContextMenu={(event) => columnMenu("direction", event.pagePosition)} /> : null}
              </View>
            </View>
            {atmOptions().length > 0 ? (
              <View class="gap-0.5 border-b border-border px-2 py-1" onLayout={({ bounds }) => { optionSummaryHeight = bounds.size.height; }}>
                <Text class="text-xs text-muted-foreground">本地平值期权</Text>
                {atmOptions().map((row) => (
                  <Text class="text-xs text-foreground">{`${row.name || row.symbol} ${quoteNumbers(row).last.text}`}</Text>
                ))}
              </View>
            ) : null}
            {bottomTab() === "预警合约" ? (
              <View class="gap-1 px-2 py-2">
                <Text class="text-xs text-muted-foreground">本地预警只列出已保存条件，行情未接入时不触发。</Text>
                {warnings().map((row) => (
                  <Text class="text-xs text-foreground">{`${row.name || row.symbol} ${row.note}`}</Text>
                ))}
                {localConditionRows().map((row) => (
                  <Text class="text-xs text-foreground">{`${row.symbol} ${row.side} ${row.compare} ${row.triggerPrice} × ${row.quantity} · ${row.status}`}</Text>
                ))}
                {localPriceWarningRows().map((row) => (
                  <Text class="text-xs text-foreground">{`${row.symbol} 预警 ${row.compare} ${row.triggerPrice} · ${row.status}`}</Text>
                ))}
                {warnings().length === 0 && localConditionRows().length === 0 && localPriceWarningRows().length === 0 ? (
                  <Text class="text-xs text-muted-foreground">本地没有已保存的预警或条件单草稿。</Text>
                ) : null}
              </View>
            ) : null}
            <If when={bottomTab() !== "预警合约" && rows().length === 0}>
              <View class="min-h-0 flex-1 px-3 py-8">
                <Text class="text-xs text-muted-foreground">
                  {showWatchlist()
                    ? "自选列表为空"
                    : bottomTab() === "持仓列表"
                      ? "持仓列表未接入，交易通道保持关闭"
                      : bottomTab() === "浏览记录"
                        ? "浏览记录为空"
                        : "本地合约表没有这一分类的合约"}
                </Text>
                <Text class="text-xs text-muted-foreground">{liveQuoteNote()}</Text>
              </View>
            </If>
            <If when={bottomTab() !== "预警合约" && rows().length > 0}>
            <Scroll
              class="min-h-0 flex-1"
              accessibilityLabel="合约行"
              scrollbar={false}
              ref={(ref) => { verticalScroll = ref; }}
              onScroll={({ offset, size }) => {
                const start = liveBoardWindowStart(rowTotal(), offset.y / QUOTE_ROW_HEIGHT, size.height / QUOTE_ROW_HEIGHT, pageQuoteLimit());
                if (start !== liveBoardStart()) liveBoardStart.set(start);
                lookAt(offset.y / QUOTE_ROW_HEIGHT);
              }}
            >
              <If when={buildStart() > 0}><View style={{ height: buildStart() * QUOTE_ROW_HEIGHT }} /></If>
              <Each of={displayRows()} key={(item) => item.pad ? item.padKey : item.symbol}>
                {(row, index) => (
                <View
                  class={`w-full flex-row border-b ${options.get().gridH ? "border-[#3a3a3a]" : "border-transparent"} ${!row().pad && index() === 0 && buildStart() === 0 ? "border-t border-[#776417]" : ""} ${row().pad ? "" : highlightedQuote() === row().symbol ? "bg-[#173a5e] hover:bg-[#173a5e] active:bg-[#173a5e]" : "hover:bg-accent active:bg-[#3c4654]"}`}
                  style={{ height: QUOTE_ROW_HEIGHT, width: boardWidth() }}
                  accessibilityLabel={row().pad ? "" : `查看 ${row().symbol}`}
                  accessibilityState={{ selected: !row().pad && highlightedQuote() === row().symbol }}
                  onPress={(event) => {
                    const current = row();
                    if (current.pad) return;
                    pressQuotedRow(current.symbol, event?.clickCount);
                  }}
                >
                  {grid().map((column) => (
                      <View class={`shrink-0 flex-row items-center self-stretch overflow-hidden ${options.get().gridV ? "border-r border-[#3a3a3a]" : ""} ${row().cells[column.key]?.limit === "up" ? "bg-[#a01818]" : row().cells[column.key]?.limit === "down" ? "bg-[#0c6a2c]" : ""}`} style={{ width: column.width, paddingLeft: QUOTE_CELL_PAD, paddingRight: QUOTE_CELL_PAD }}>
                        <Text
                          class={`${YELLOW.has(column.key) && (row().cells[column.key] ?? quoteText()).tone !== "missing" ? "text-[#d8d800]" : row().cells[column.key]?.limit ? "text-white" : cellClasses[(row().pad ? quoteText() : (row().cells[column.key] ?? quoteText())).tone]} ${column.align === "end" ? "flex-1 text-right" : "min-w-0"}`}
                          style={{ fontSize: QUOTE_FONT, numberOfLines: 1, fontVariant: "tabular-nums" }}
                        >
                          {row().pad || (column.key === "direction" && (row().cells[column.key] ?? quoteText()).tone === "missing")
                            ? ""
                            : (row().cells[column.key] ?? quoteText()).text === "—"
                              ? "----"
                              : (row().cells[column.key] ?? quoteText()).text}
                        </Text>
                        {column.key === "name" && row().delayed ? <Text style={{ fontSize: 9, lineHeight: 12 }} class="shrink-0 self-start pt-0.5 text-up">D</Text> : null}
                        {column.key === "name" && row().main ? <Text style={{ fontSize: 9, lineHeight: 12 }} class="shrink-0 self-start pt-0.5 text-up">M</Text> : null}
                      </View>
                  ))}
                  {fillerWidth() > 0 ? <View class="shrink-0" style={{ width: fillerWidth() }} /> : null}
                </View>
                )}
              </Each>
              <If when={rowsBelow() > 0}><View style={{ height: rowsBelow() * QUOTE_ROW_HEIGHT }} /></If>
            </Scroll>
            </If>
            <If when={!!resizing() && resizeGuideX() > 0}>
              <View class="absolute top-0 bottom-0 z-20 bg-[#c8a050]"
                style={{ left: resizeGuideX() - 1, width: 1, pointerEvents: "none" }} />
            </If>
          </View>
        </Scroll>
        <If when={rows().length > 0 && bottomTab() !== "预警合约"}>
          <Scrollbar
            scroll={verticalScroll}
            mode="always"
            class="w-3.5 shrink-0 bg-[#2a2a2a] px-0.5 py-1"
            thumbClass="w-full rounded-full bg-[#c8c8c8]"
            accessibilityLabel="行情纵向滚动条"
          />
        </If>
        </View>
        {tableWidth() > (paneSize().width || 0) ? (
          <Scrollbar
            axis="horizontal"
            scroll={horizontalScroll}
            mode="always"
            class="h-3 shrink-0 bg-[#2a2a2a] px-1 py-0.5"
            thumbClass="h-full rounded-full bg-[#c8c8c8]"
            accessibilityLabel="行情横向滚动条"
          />
        ) : null}
        </View>
        )}
        </If>
        </View>
        {showSourceStatus() && !showOptions() ? (
          <View class="shrink-0 flex-row items-center border-t border-border px-2">
            <View class="min-w-0 flex-1">
              <Text class="text-xs text-muted-foreground">{quoteStatusText()}</Text>
              <Text class="text-xs text-muted-foreground">{`${historicalProviderStatusText()} · 历史数据不作为实时行情`}</Text>
            </View>
            {showSourceStatus() && !showOptions() ? (
              <Text class="px-2 text-xs text-sidebar-foreground hover:text-foreground" onPress={() => showSourceStatus.set(false)}>
                收起来源状态
              </Text>
            ) : null}
          </View>
        ) : null}
        {showMarketAccess() ? (
          <View style={{ height: 280 }}>
            <QuantFalconMarketPanel onClose={() => showMarketAccess.set(false)} />
          </View>
        ) : null}
        {showWatchlist() ? (
          <View class="flex-row flex-wrap items-center gap-2 border-t border-border px-2 py-1">
            <Text class="text-xs text-muted-foreground">{liveQuoteNote()}</Text>
            <Text class="text-xs text-foreground">自选代码</Text>
            <Input
              value={symbolDraft()}
              placeholder="例如 rb2701"
              accessibilityLabel="自选代码"
              onChange={setSymbolDraft}
            />
            <Button label="加入自选" size="sm" onPress={() => void addDraftToWatchlist()} />
            <Button label="移出自选" size="sm" onPress={() => void removeDraftFromWatchlist()} />
            <Button label="清空自选" size="sm" onPress={() => void clearWatchlist()} />
            <Text class="text-xs text-muted-foreground">
              {watchlistReady() ? "自选存储已就绪" : "正在载入本地自选"}
            </Text>
          </View>
        ) : null}
        {insideBoard() ? null : (
          <TabRow>
            {OWN_LISTS.map((tab) => <BarTab boxed label={tab} selected={bottomTab() === tab} onPress={() => showBottomTab(tab)} />)}
          </TabRow>
        )}
        {insideBoard() && linkMenu() && tabLinks(linkMenu()).length > 0 ? (
          <View class="h-7 shrink-0 flex-row items-center gap-1 border-t border-[#33373e] bg-[#24272d] pl-6" accessibilityLabel={`${linkMenu()}菜单`}>
            {tabLinks(linkMenu()).map((link) => (
              <BarTab
                boxed
                label={link.label}
                selected={linkedPage() === link.page}
                onPress={() => {
                  const tab = linkMenu();
                  linkMenu.set("");
                  if (link.category !== "期货") return showQuoteBoard(link.category, link.page);
                  industryTab.set(tab);
                  linkedPage.set(link.page);
                }}
              />
            ))}
          </View>
        ) : null}
        {insideBoard() && !showOptions() && boardTabs().length > 0 ? (
          <TabRow>
            {boardTabs().map((tab) => (
              <BarTab
                boxed
                label={tab.label}
                selected={(quoteCategory() === "股票" ? stockGroup() : industryTab()) === tab.label}
                onPress={() => {
                  if (tabLinks(tab.label).length > 0) return linkMenu.set(linkMenu() === tab.label ? "" : tab.label);
                  linkMenu.set("");
                  linkedPage.set("");
                  if (quoteCategory() !== "股票") {
                    if (industryTab() === tab.label) showTab(tab.label);
                    return industryTab.set(tab.label);
                  }
                  stockGroup.set(tab.label);
                  try {
                    industryTab.set(Core.quoteTabItems("股票", quotePage(), tab.label)[0]?.label ?? tab.label);
                  } catch {
                    industryTab.set(tab.label);
                  }
                }}
              />
            ))}
          </TabRow>
        ) : null}
        {insideBoard() && !showOptions() && quoteCategory() === "股票" && boardItems().length > 0 ? (
          <TabRow>
            {boardItems().map((item) => <BarTab boxed label={item} selected={industryTab() === item} onPress={() => industryTab.set(item)} />)}
          </TabRow>
        ) : null}
      </View>
      </If>
    </View>
  );
}



