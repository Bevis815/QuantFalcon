// SPDX-License-Identifier: GPL-3.0-only
import { localSetting } from "./local-settings";
import { batch, signal } from "nsh";
import { TIMESHARE_DAYS_DEFAULT, TIMESHARE_DAYS_MAX } from "./pages/timeshare-geom";
import {
  Core,
  type ContractLookupDto,
  type DepthLevelDto,
  type DrawingDto,
  type FormulaRunDto,
  type HistoryBarDto,
  type LiveTickDto,
  type HistoricalTimeshareDto,
  type IndicatorPointDto,
  type FiveLevelSlotDto,
  type LocalConditionDto,
  type LocalPriceWarningDto,
  type MarketGroupDto,
  type MarketQueryDto,
  type QuoteFieldDto,
  type QuoteRowDto,
  type TickRowDto,
  type RuntimeStatus,
} from "quantfalcon-native";

import { mergeBoard } from "./menus/alert-engine";
import { LIVE_BOARD_LIMIT, WATCH_RESERVE } from "./pages/quote-board";

export type Workspace = "quotes" | "kline" | "trade" | "formula" | "tools" | "web" | "news" | "guide" | "ai";
export type ChartOverlay = "无" | "均线" | "BOLL";
export type ChartStudy = "成交量" | "持仓量" | "MACD" | "RSI" | "KDJ" | "ATR" | "CCI";
export type DrawTool =
  | "选择"
  | "水平线"
  | "压力线"
  | "趋势线"
  | "射线"
  | "通道线"
  | "线段"
  | "黄金率"
  | "黄金价位线"
  | "百分比线"
  | "波浪尺"
  | "箱体"
  | "阻速线"
  | "甘氏线"
  | "量度目标"
  | "云趋势线"
  | "线性回归带"
  | "回归通道"
  | "三角形"
  | "竖线"
  | "上箭头"
  | "下箭头"
  | "圆"
  | "价差尺"
  | "时间尺"
  | "正弦线"
  | "弧线"
  | "圆弧"
  | "椭圆"
  | "矩形"
  | "周期线"
  | "斐波那契时间序列"
  | "斐波那契时间扩展"
  | "指引线"
  | "对称角度线"
  | "上45度"
  | "下45度"
  | "折线"
  | "左上箭头"
  | "右上箭头"
  | "左下箭头"
  | "右下箭头"
  | "红色实心圆圈"
  | "蓝色空心圆圈"
  | "文字标注"
  | "价格标注"
  | "标注"
  | "符号";

const SPAN_KIND: Record<string, string> = {
  线段: "segment",
  黄金率: "gold",
  黄金价位线: "goldprice",
  百分比线: "percent",
  波浪尺: "wave",
  箱体: "box",
  阻速线: "speed",
  甘氏线: "gann",
  量度目标: "measure",
  云趋势线: "yunwarn",
  线性回归带: "regression",
  回归通道: "channel",
  价差尺: "pricespan",
  时间尺: "timespan",
  正弦线: "sine",
  弧线: "arc",
  圆弧: "multiarc",
  椭圆: "ellipse",
  矩形: "rect",
  周期线: "period",
  斐波那契时间序列: "fiboperiod",
  斐波那契时间扩展: "fiboexpand",
  指引线: "guide",
  对称角度线: "symmetry",
  上45度: "up45",
  下45度: "down45",
};

const MARK_KIND: Record<string, string> = {
  竖线: "vline",
  上箭头: "arrowup",
  下箭头: "arrowdown",
  圆: "circle",
  左上箭头: "arrowleftup",
  右上箭头: "arrowrightup",
  左下箭头: "arrowleftdown",
  右下箭头: "arrowrightdown",
  红色实心圆圈: "solidcircle",
  蓝色空心圆圈: "hollowcircle",
};

export interface DrawAnchor {
  timeUnix: number;
  price: number;
}
/** Anchors already clicked for the drawing in progress, and where the pointer is now. */
const drawAnchors = signal<DrawAnchor[]>([]);
const drawPointer = signal<DrawAnchor | null>(null);
export const klineDrawAnchors = () => drawAnchors();

const workspace = signal<Workspace>("quotes");
const section = signal("国内期货");
const status = signal<RuntimeStatus>(Core.status());
const groups = signal<MarketGroupDto[]>(Core.marketGroups());
const rows = signal<QuoteRowDto[]>([]);
const notice = signal("正在连接 8206 行情服务器。当前界面不展示模拟成交价。");
const liveTick = signal(0);
const liveMarketNote = signal("行情未连接");
let liveBusy = false;
let liveBoardPending = false;
let lastLiveSymbols: string[] | undefined;
let liveBoardSubscribed = false;
const draftSymbol = signal("");
const storageReady = signal(false);
const contractNote = signal("合约查询尚未执行。");
const catalogStatus = signal("合约表尚未载入");
const depthRows = signal<DepthLevelDto[]>([]);
const quoteFields = signal<QuoteFieldDto[]>([]);
const fiveLevelSlots = signal<FiveLevelSlotDto[]>([]);
const tickRows = signal<TickRowDto[]>([]);
const historyNote = signal("尚未读取本地K线。");
const historyPeriod = signal("日线");
const chartBars = signal<HistoryBarDto[]>([]);
const allBars = signal<HistoryBarDto[]>([]);
const indicators = signal<IndicatorPointDto[]>([]);
const chartHoverIndex = signal<number | null>(null);
const chartAction = signal("图表窗口未调整");
const KLINE_DEFAULT_BARS = 546;
const KLINE_GEAR_WIDTHS = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 15, 17, 20, 22, 24, 26, 28, 30, 32, 34, 37, 39, 41, 43];
const windowSize = signal(KLINE_DEFAULT_BARS);
const windowEnd = signal(0);
let klinePlotWidth = 0;
let klinePanActive = false;
let klinePanOriginEnd = 0;
const overlay = signal<ChartOverlay>("均线");
const study = signal<ChartStudy>("成交量");
const drawings = signal<DrawingDto[]>([]);
const drawPrice = signal("");
const drawTool = signal<DrawTool>("选择");
const drawNote = signal("");
const drawColor = signal("");
const selectedDrawingId = signal<number | null>(null);
const marketIdCount = signal(Core.marketIds().length);
const breedUnitCount = signal(Core.breedUnits().length);
const formulaSource = signal("MA5 := MA(CLOSE, 5);");
const formulaNote = signal("公式只在已读取的本地K线上计算。");
const formulaRun = signal<FormulaRunDto>({ times: [], lines: [] });
const toolsNote = signal("导入导出只处理本地自选 JSON。资讯正文仍未接入，分类表可从 newsclass.ini 读取。");
const newsClassRows = signal<string[]>([]);
const settlementNote = signal("尚未选择结算单。");
const conditionRows = signal<LocalConditionDto[]>([]);
const conditionPrice = signal("");
const conditionQty = signal("1");
const conditionSide = signal("买");
const conditionCompare = signal(">=");

export const currentWorkspace = () => workspace();
export const currentSection = () => section();
export const runtimeStatus = () => status();
export const marketGroups = () => groups();
export const quoteRows = () => rows();
export const statusNotice = () => notice();
export const liveQuoteTick = () => liveTick();
export const liveQuoteNote = () => liveMarketNote();
export const symbolDraft = () => draftSymbol();
export const watchlistReady = () => storageReady();
export const contractLookupNote = () => contractNote();
export const contractCatalogStatus = () => catalogStatus();
export const quoteDepthRows = () => depthRows();
export const quoteFieldRows = () => quoteFields();
export const quoteFiveLevelSlots = () => fiveLevelSlots();
export const quoteTickRows = () => tickRows();
export const klineHistoryNote = () => historyNote();
export const klineHistoryPeriod = () => historyPeriod();
export const klineChartBars = () => chartBars();
export const klineAllBars = () => allBars();
export const klineIndicators = () => indicators();
export const klineChartHoverIndex = () => chartHoverIndex();
export const klineChartAction = () => chartAction();
export function noteChartAction(text: string) {
  chartAction.set(text);
}
export const klineWindowSize = () => windowSize();
export const klineWindowEnd = () => windowEnd();
export function setKlinePlotWidth(width: number) {
  klinePlotWidth = Number.isFinite(width) ? Math.max(0, width) : 0;
}
export function beginKlinePan() {
  klinePanActive = true;
  klinePanOriginEnd = windowEnd();
}
export function endKlinePan() {
  klinePanActive = false;
}
export const klineOverlay = () => overlay();
export const klineStudy = () => study();
const drawingPreview = signal<DrawingDto[] | null>(null);
export const klineDrawings = () => drawingPreview() ?? drawings();
export const klineDrawingDragging = () => drawingPreview() != null;
export const klineDrawPrice = () => drawPrice();
export const klineDrawTool = () => drawTool();
export const klineDrawNote = () => drawNote();
export const klineDrawColor = () => drawColor();
export const klineSelectedDrawingId = () => selectedDrawingId();
export const marketIdsLoaded = () => marketIdCount();
export const breedUnitsLoaded = () => breedUnitCount();
export const formulaDraft = () => formulaSource();
export const formulaStatus = () => formulaNote();
export const formulaResults = () => formulaRun();
export const toolsStatus = () => toolsNote();
export const localConditionRows = () => conditionRows();
export const conditionPriceDraft = () => conditionPrice();
export const conditionQtyDraft = () => conditionQty();
export const conditionSideDraft = () => conditionSide();
export const conditionCompareDraft = () => conditionCompare();

export function setWorkspace(next: Workspace) {
  const before = drawingSymbol();
  const wasHyper = hyperDrawingTarget() !== null && workspace() === "quotes";
  workspace.set(next);
  const isHyper = hyperDrawingTarget() !== null && next === "quotes";
  if (wasHyper || isHyper) {
    syncDrawingTarget(before);
  }
}

export function setSection(next: string) {
  section.set(next);
}

export function setSymbolDraft(next: string) {
  draftSymbol.set(next);
}

export function setFormulaDraft(next: string) {
  formulaSource.set(next);
}

export function setDrawPrice(next: string) {
  drawPrice.set(next);
}

export function setConditionPrice(next: string) {
  conditionPrice.set(next);
}

export function setConditionQty(next: string) {
  conditionQty.set(next);
}

export function setConditionSide(next: string) {
  conditionSide.set(next);
}

export function setConditionCompare(next: string) {
  conditionCompare.set(next);
}

export function setToolsNote(next: string) {
  toolsNote.set(next);
}

const quoteQuerySource = signal("—");
const quoteQueryState = signal("未查询");
const quoteQuerySymbol = signal("");
export const quoteDataSource = () => quoteQuerySource();
export const quoteDataState = () => quoteQueryState();
export const quoteDataSymbol = () => quoteQuerySymbol();

export function quoteStatusText() {
  liveTick();
  const live = Core.quantfalconMarketStatus();
  const symbol = quoteQuerySymbol() || rows()[0]?.symbol || "";
  let last = "—";
  let bid = "—";
  let ask = "—";
  if (symbol) {
    try {
      const lookup = Core.lookupContract(symbol);
      last = lookup.last || "—";
      bid = lookup.bid || "—";
      ask = lookup.ask || "—";
    } catch {
      const row = rows().find((item) => item.symbol.toUpperCase() === symbol.toUpperCase());
      last = row?.last || "—";
      bid = row?.bid || "—";
      ask = row?.ask || "—";
    }
  }
  const source = live.authenticated ? "LivePush · 8206" : "—";
  const state = live.authenticated ? "已登录" : live.error || "NoData";
  return `合约 ${symbol || "—"} · 最新价 ${last} · 买价 ${bid} / 卖价 ${ask} · 数据来源 ${source} · 数据状态 ${state}`;
}

export function historicalProviderStatusText() {
  const known = providerStatus();
  if (known) return known;
  try {
    const dto = Core.marketQueryHistoricalStatus();
    const payload = parsePayload(dto);
    const state = String(payload.state ?? "—");
    const generation = payload.generation == null ? "无" : String(payload.generation);
    const days = Array.isArray(payload.datasets?.local_historical_timeshare)
      ? payload.datasets.local_historical_timeshare
      : [];
    const coverage = days.map((day: any) => `${day.trading_date} ${day.points} 点`).join("，");
    return `HistoricalProvider ${state} · Generation ${generation} · 数据集 ${payload.dataset_state ?? "—"}${coverage ? ` · J2701 历史分时覆盖：${coverage}` : ""}`;
  } catch (error) {
    return `HistoricalProvider 状态读取失败：${String(error)}`;
  }
}

export function refreshQuoteQueryStatus(symbolOverride?: string) {
  const symbol = symbolOverride || rows()[0]?.symbol || "";
  quoteQuerySymbol.set(symbol);
  refreshHistoricalProviderStatus();
  if (!symbol) {
    quoteQuerySource.set("—");
    quoteQueryState.set("NoData");
    return;
  }
  try {
    const dto = Core.marketQueryQuote(symbol, "", "", "Realtime");
    quoteQuerySource.set(dto.result === "Unverified" ? "Unverified" : dto.source || "—");
    if (dto.result === "Error") {
      quoteQueryState.set(`Error ${dto.errorCode}：${dto.message}`);
    } else if (dto.result === "Unverified") {
      quoteQueryState.set(`未核实：${dto.message}`);
    } else {
      quoteQueryState.set(resultStateLabel(dto.result));
    }
  } catch (error) {
    quoteQueryState.set(`加载失败：${String(error)}`);
  }
}

let lastStatusSignature = "";
let lastGroupSignature = "";
let lastQuoteSignature = "";

/** The refresh loop runs every 500–1000 ms: set a signal only when its data changed. */
export function refreshFromCore() {
  const nextStatus = Core.status();
  const statusSignature = JSON.stringify(nextStatus);
  if (statusSignature !== lastStatusSignature) {
    lastStatusSignature = statusSignature;
    status.set(nextStatus);
  }
  const nextGroups = Core.marketGroups();
  const groupSignature = JSON.stringify(nextGroups);
  if (groupSignature !== lastGroupSignature) {
    lastGroupSignature = groupSignature;
    groups.set(nextGroups);
  }
  const nextRows = Core.quoteRows();
  const quoteSignature = JSON.stringify(nextRows);
  if (quoteSignature !== lastQuoteSignature) {
    lastQuoteSignature = quoteSignature;
    rows.set(nextRows);
  }
}

const CHART_INDEX_SYMBOLS = ["000001", "399001", "000300", "000905", "399006", "000688", localSetting("VALUE_2")];

let chartExtra: { symbol: string; list: string[] } | null = null;
/** Constituents of the index whose contribution table is open. */
export function setChartExtraSymbols(next: { symbol: string; list: string[] } | null, owner?: string) {
  if (next || !owner || chartExtra?.symbol === owner) chartExtra = next;
}

export function chartLiveSymbols(symbol: string) {
  const extra = chartExtra && chartExtra.symbol === symbol ? chartExtra.list : [];
  return [symbol, ...extra, ...CHART_INDEX_SYMBOLS, ...rows().map((row) => row.symbol)];
}

let pageSymbols: string[] | undefined;
let watchedFirst: string[] = [];
let watchedLast: string[] = [];
const pageLimit = signal(LIVE_BOARD_LIMIT);
/** How many contracts of the page on screen can have live quotes. */
export const pageQuoteLimit = () => pageLimit();

/** The contracts the page on screen shows. */
export function startLiveQuotes(symbols: string[]) {
  pageSymbols = symbols;
  subscribeLive(mergeBoard([watchedFirst, symbols, watchedLast], LIVE_BOARD_LIMIT));
}

/** Contracts that need quotes whatever page is on screen: `first` before the page's own, `last` in the room left. */
export function setMonitorSymbols(first: string[], last: string[]) {
  watchedFirst = first;
  watchedLast = last;
  pageLimit.set(LIVE_BOARD_LIMIT - Math.min(WATCH_RESERVE, new Set([...first, ...last]).size));
  if (pageSymbols) startLiveQuotes(pageSymbols);
}

export const liveSymbolCount = () => lastLiveSymbols?.length ?? 0;

function subscribeLive(symbols: string[]) {
  const nextSymbols = [...new Set(symbols.map((symbol) => symbol.trim().toUpperCase()).filter(Boolean))];
  const previous = lastLiveSymbols;
  if (previous && nextSymbols.length === previous.length
    && nextSymbols.every((symbol, index) => symbol === previous[index])) {
    return;
  }
  lastLiveSymbols = nextSymbols;
  liveBoardSubscribed = false;
  if (!Core.quantfalconMarketAutostartAllowed()) {
    liveMarketNote.set("行情未连接");
    return;
  }
  if (liveBusy) {
    liveBoardPending = true;
    return;
  }
  liveBusy = true;
  try {
    const next = Core.quantfalconMarketEnsureBoard(lastLiveSymbols);
    liveBoardSubscribed = next.authenticated;
    refreshFromCore();
    liveTick.set(liveTick() + 1);
    if (next.authenticated) {
      liveMarketNote.set("行情已连接 8206");
      notice.set("已连接 8206 行情服务器。价格来自实时订阅，空白表示尚未收到该合约行情帧。");
    } else {
      liveMarketNote.set(next.error || "行情未连接");
      notice.set(next.error || "8206 行情尚未登录。");
    }
  } catch (error) {
    liveMarketNote.set("行情未连接");
    notice.set(String(error));
  } finally {
    liveBusy = false;
    if (liveBoardPending) {
      liveBoardPending = false;
      const pending = lastLiveSymbols ?? [];
      lastLiveSymbols = undefined;
      subscribeLive(pending);
    }
  }
}

const priceWarnings = signal<LocalPriceWarningDto[]>([]);
let warningsLoaded = false;

export const localPriceWarningRows = () => priceWarnings();

export async function refreshPriceWarnings() {
  try {
    priceWarnings.set(await Core.localPriceWarnings());
  } catch (error) {
    priceWarnings.set([]);
    notice.set(`价格预警读取失败：${String(error)}`);
  }
}

export async function addLocalPriceWarning(symbol: string, compare: string, triggerPrice: number) {
  try {
    priceWarnings.set(await Core.addPriceWarning(symbol, compare, triggerPrice));
    notice.set(`价格预警已保存：${symbol} ${compare} ${triggerPrice}`);
  } catch (error) {
    notice.set(String(error));
  }
}

export async function removeLocalPriceWarning(id: number) {
  try {
    priceWarnings.set(await Core.removePriceWarning(id));
  } catch (error) {
    notice.set(String(error));
  }
}

async function evaluatePriceWarnings() {
  if (priceWarnings().length === 0) return;
  try {
    const before = new Map(priceWarnings().map((row) => [row.id, row.status]));
    const next = await Core.evaluatePriceWarnings();
    priceWarnings.set(next);
    for (const row of next) {
      if (row.status.startsWith("已触发") && before.get(row.id) !== row.status) {
        Core.playSound("warn.wav");
        notice.set(`价格预警触发：${row.symbol} ${row.compare} ${row.triggerPrice} · ${row.status}`);
      }
    }
  } catch {
    // 预警评估失败不打断行情刷新
  }
}

export function refreshLiveQuotes() {
  try {
    if (!warningsLoaded) {
      warningsLoaded = true;
      void refreshPriceWarnings();
    }
    const next = Core.quantfalconMarketAutostartAllowed()
      ? Core.quantfalconMarketEnsureLogin()
      : Core.quantfalconMarketStatus();
    if (!next.authenticated) {
      liveBoardSubscribed = false;
      liveMarketNote.set(next.error || "行情未连接");
      return;
    }
    if (lastLiveSymbols?.length && (!liveBoardSubscribed || next.subscriptions.length === 0)) {
      liveBoardSubscribed = Core.quantfalconMarketEnsureBoard(lastLiveSymbols).authenticated;
    }
    refreshFromCore();
    if (currentWorkspace() === "kline") {
      reloadKlineAfterScriptRefresh();
      refreshLiveDayChart();
      refreshSideTicks();
      reloadHistoryAfterLogin();
    }
    liveTick.set(liveTick() + 1);
    liveMarketNote.set("行情已连接 8206");
    void evaluatePriceWarnings();
  } catch (error) {
    liveMarketNote.set(String(error));
  }
}

let historyNeedsLiveReload = false;
let klineScriptReloadPending = true;

function reloadKlineAfterScriptRefresh() {
  if (!klineScriptReloadPending) return;
  klineScriptReloadPending = false;
  if (!klineSymbol()) return;
  void loadLocalHistory();
}

function reloadHistoryAfterLogin() {
  if (!historyNeedsLiveReload || allBars().length === 0) return;
  if (allBars().some((bar) => bar.openInterestValue > 0)) {
    historyNeedsLiveReload = false;
    return;
  }
  historyNeedsLiveReload = false;
  void loadLocalHistory();
}

/** Periods the live quotes complete by themselves. The others fetch their newest bars again. */
const LIVE_PERIODS = ["日线", "周线", "月线", "1分钟", "3分钟", "5分钟", "15分钟"];
const RECENT_POLL_MS = 3000;
let recentBusy = false;
let recentAt = 0;

function refreshLiveDayChart() {
  const period = historyPeriod();
  const symbol = chartSymbol() || rows()[0]?.symbol;
  if (!symbol || period === "Tick" || period === "分时" || allBars().length === 0) return;
  showLiveBars(symbol, Core.marketRefreshLiveDayChart(symbol, period));
  if (!LIVE_PERIODS.includes(period)) void refreshRecentBars(symbol, period);
}

async function refreshRecentBars(symbol: string, period: string) {
  if (recentBusy || queryState() === "加载中" || Date.now() - recentAt < RECENT_POLL_MS) return;
  recentBusy = true;
  const sequence = querySequence;
  try {
    const next = await Core.marketRequestRecentKlines(symbol, period);
    if (sequence === querySequence) showLiveBars(symbol, next);
  } catch {
    // The next poll tries again.
  } finally {
    recentAt = Date.now();
    recentBusy = false;
  }
}

/** Takes over a series the live data moved. A chart at its newest bar stays there. */
function showLiveBars(symbol: string, next: HistoryBarDto[]) {
  if (next.length === 0) return;
  const previous = allBars();
  const last = previous[previous.length - 1];
  const updated = next[next.length - 1];
  if (
    next.length === previous.length &&
    last?.timeUnix === updated?.timeUnix &&
    last?.openValue === updated?.openValue &&
    last?.closeValue === updated?.closeValue &&
    last?.highValue === updated?.highValue &&
    last?.lowValue === updated?.lowValue &&
    last?.volumeValue === updated?.volumeValue &&
    last?.openInterestValue === updated?.openInterestValue
  ) {
    return;
  }
  const atEnd = windowEnd() >= previous.length;
  batch(() => {
    allBars.set(next);
    if (atEnd) windowEnd.set(next.length);
    applyWindow();
  });
  void refreshChartIndicators(symbol, querySequence);
}

function refreshDepth() {
  const symbol = rows()[0]?.symbol ?? draftSymbol();
  if (!symbol) {
    depthRows.set([]);
    quoteFields.set([]);
    fiveLevelSlots.set([]);
    tickRows.set([]);
    return;
  }
  try {
    depthRows.set(Core.depthRows(symbol));
    quoteFields.set(Core.quoteFields(symbol));
    fiveLevelSlots.set(Core.fiveLevelSlots(symbol));
  } catch (error) {
    depthRows.set([]);
    quoteFields.set([]);
    fiveLevelSlots.set([]);
    notice.set(String(error));
  }
  void Core.tickRows(symbol)
    .then((next) => tickRows.set(next))
    .catch(() => tickRows.set([]));
}

function activeSymbol() {
  return rows()[0]?.symbol ?? "";
}

function applyWindow() {
  const bars = allBars();
  if (bars.length === 0) {
    chartBars.set([]);
    return;
  }
  const size = Math.min(Math.max(windowSize(), 10), bars.length);
  const end = Math.min(Math.max(windowEnd(), size), bars.length);
  const start = end - size;
  const visible = bars.slice(start, end);
  chartBars.set(visible);
  const last = visible[visible.length - 1];
  historyNote.set(
    `${activeSymbol()} ${historyPeriod()} ${bars.length} 根。当前窗口 ${start + 1}–${end}。末根 ${last.time} 收 ${last.close}。`,
  );
}

export function visibleIndicators() {
  const bars = allBars();
  const points = indicators();
  if (bars.length === 0 || points.length !== bars.length) return [];
  const size = Math.min(Math.max(windowSize(), 10), bars.length);
  const end = Math.min(Math.max(windowEnd(), size), bars.length);
  return points.slice(end - size, end);
}

export async function restoreWatchlist() {
  try {
    await Core.loadContractCatalog();
    catalogStatus.set(Core.contractCatalogStatus());
    rows.set(await Core.loadWatchlist());
    refreshFromCore();
    refreshDepth();
    storageReady.set(true);
    notice.set(
      rows().length === 0
        ? "自选存储已就绪。正在连接 8206 行情服务器。"
        : `自选存储已就绪。已载入 ${rows().length} 个代码，正在订阅 8206 行情。`,
    );
  } catch (error) {
    storageReady.set(true);
    notice.set(String(error));
  }
}

export async function addDraftToWatchlist() {
  try {
    await Core.addWatch(draftSymbol());
    const lookup: ContractLookupDto = Core.lookupContract(draftSymbol());
    contractNote.set(
      `${lookup.symbol} ${lookup.name} · ${lookup.market || "市场未知"} · 小数位 ${lookup.decimal} · 最小变动 ${lookup.minPrice}。${lookup.note}`,
    );
    draftSymbol.set("");
    refreshFromCore();
    refreshDepth();
    notice.set("已加入自选。正在向 8206 订阅该合约。");
    startLiveQuotes([lookup.symbol, ...rows().map((row) => row.symbol)]);
  } catch (error) {
    notice.set(String(error));
  }
}

export async function addSymbolsToWatchlist(symbols: string[]) {
  const unique = [...new Set(symbols.map((symbol) => symbol.trim()).filter(Boolean))];
  if (unique.length === 0) return;
  for (const symbol of unique) {
    try {
      await Core.addWatch(symbol);
    } catch {
      // A symbol already on the list stays there.
    }
  }
  refreshFromCore();
  refreshDepth();
  notice.set(`已加入自选 ${unique.length} 个合约。`);
  startLiveQuotes([...unique, ...rows().map((row) => row.symbol)]);
}

export async function removeDraftFromWatchlist() {
  try {
    await Core.removeWatch(draftSymbol());
    draftSymbol.set("");
    refreshFromCore();
    refreshDepth();
    notice.set("已移出自选。");
  } catch (error) {
    notice.set(String(error));
  }
}

export async function clearWatchlist() {
  try {
    await Core.clearWatchlist();
    refreshFromCore();
    refreshDepth();
    notice.set("自选已清空。当前界面不展示模拟成交价。");
  } catch (error) {
    notice.set(String(error));
  }
}

export function lookupDraftContract() {
  try {
    const lookup = Core.lookupContract(draftSymbol() || rows()[0]?.symbol || "");
    contractNote.set(
      `${lookup.symbol} ${lookup.name} · ${lookup.market || "市场未知"} · 小数位 ${lookup.decimal} · 最小变动 ${lookup.minPrice}。${lookup.note}`,
    );
  } catch (error) {
    contractNote.set(String(error));
  }
}

export function setHistoryPeriod(next: string) {
  historyPeriod.set(next);
}

export function setChartOverlay(next: ChartOverlay) {
  overlay.set(next);
}

export function setChartStudy(next: ChartStudy) {
  study.set(next);
}

export function setChartHover(index: number | null) {
  const next = index === null || index < 0 || index >= chartBars().length ? null : index;
  if (next !== chartHoverIndex()) chartHoverIndex.set(next);
}

function nearestKlineGear(pitch: number) {
  let best = 0;
  let dist = Number.POSITIVE_INFINITY;
  for (let index = 0; index < KLINE_GEAR_WIDTHS.length; index += 1) {
    const gap = Math.abs(KLINE_GEAR_WIDTHS[index] - pitch);
    if (gap < dist) {
      dist = gap;
      best = index;
    }
  }
  return best;
}

/** Zooming the timeshare chart changes its number of days. */
function zoomTimeshare(direction: "in" | "out" | "all"): boolean {
  if (historyPeriod() !== "分时") return false;
  const count = timeshareDayCount();
  setTimeshareDayCount(direction === "all" ? TIMESHARE_DAYS_MAX : direction === "in" ? count - 1 : count + 1);
  return true;
}

export function zoomChart(direction: "in" | "out" | "all") {
  if (zoomTimeshare(direction)) return;
  const total = allBars().length;
  if (total === 0) return;
  if (direction === "all") {
    windowSize.set(total);
    windowEnd.set(total);
    applyWindow();
    chartAction.set("已缩放");
    return;
  }
  const size = Math.min(Math.max(windowSize(), 10), total);
  const width = klinePlotWidth;
  const pitch = width > 0 ? width / size : 6;
  const gear = nearestKlineGear(pitch);
  if (direction === "in") {
    if (gear >= KLINE_GEAR_WIDTHS.length - 1 || pitch >= KLINE_GEAR_WIDTHS[KLINE_GEAR_WIDTHS.length - 1]) {
      chartAction.set("已达到k线最大宽度，无法继续放大");
      return;
    }
    const nextPitch = KLINE_GEAR_WIDTHS[gear + 1];
    const nextSize = width > 0 ? Math.round(width / nextPitch) : Math.round(size * pitch / nextPitch);
    windowSize.set(Math.min(total, Math.max(10, nextSize)));
  } else {
    if (gear <= 0 && size >= total) {
      chartAction.set("已到最小K线宽度");
      return;
    }
    const nextPitch = KLINE_GEAR_WIDTHS[Math.max(0, gear - 1)];
    const nextSize = width > 0 ? Math.round(width / nextPitch) : Math.round(size * pitch / nextPitch);
    const capped = Math.min(total, Math.max(size + 1, nextSize));
    if (capped <= size) {
      chartAction.set(size >= total ? "已显示全部K线" : "已到最小K线宽度");
      return;
    }
    windowSize.set(capped);
  }
  if (windowEnd() < windowSize()) windowEnd.set(Math.min(total, windowSize()));
  applyWindow();
  chartAction.set("已缩放");
}

let olderHistoryBusy = false;
let olderHistoryExhausted = false;
const sideTickNote = signal("");
export const klineSideTickNote = () => sideTickNote();

function beijingDayStart(date: string): number | null {
  if (!/^\d{4}-\d{2}-\d{2}$/.test(date)) return null;
  const unix = Date.parse(`${date}T00:00:00+08:00`);
  return Number.isFinite(unix) ? Math.floor(unix / 1000) : null;
}

function rangeBounds(): { from: number | null; to: number | null } {
  return {
    from: rangeFrom() ? beijingDayStart(rangeFrom()) : null,
    to: rangeTo() ? (beijingDayStart(rangeTo()) ?? 0) + 86400 : null,
  };
}

function barInRange(bar: HistoryBarDto, from: number | null, to: number | null): boolean {
  const time = Number(bar.timeUnix);
  if (!Number.isFinite(time)) return false;
  if (from !== null && time < from) return false;
  if (to !== null && time >= to) return false;
  return true;
}

async function refreshChartIndicators(symbol: string, sequence: number) {
  try {
    const points = await Core.chartIndicators(symbol, historyPeriod());
    if (sequence !== querySequence) return;
    indicators.set(points);
  } catch {
    if (sequence !== querySequence) return;
    indicators.set([]);
  }
}

function applyHistoryRange(bars: HistoryBarDto[], points: IndicatorPointDto[]): {
  bars: HistoryBarDto[];
  points: IndicatorPointDto[];
} {
  const { from, to } = rangeBounds();
  if (from === null && to === null) return { bars, points };
  const keptBars: HistoryBarDto[] = [];
  const keptPoints: IndicatorPointDto[] = [];
  bars.forEach((bar, index) => {
    if (!barInRange(bar, from, to)) return;
    keptBars.push(bar);
    if (points[index]) keptPoints.push(points[index]);
  });
  return { bars: keptBars, points: keptPoints.length === keptBars.length ? keptPoints : [] };
}

async function coverHistoryRange(symbol: string, sequence: number) {
  const { from } = rangeBounds();
  if (from === null) return;
  for (let page = 0; page < 8; page += 1) {
    if (sequence !== querySequence) return;
    const current = allBars();
    const first = Number(current[0]?.timeUnix);
    if (!Number.isFinite(first) || first <= from || current.length === 0) return;
    const next = await Core.marketRequestOlderKlines(
      symbol,
      historyPeriod(),
      String(Math.trunc(first)),
      String(current.length),
    );
    if (sequence !== querySequence) return;
    if (next.length <= current.length) return;
    allBars.set(next);
  }
}

function mergeHistoryBars(current: HistoryBarDto[], page: HistoryBarDto[]): HistoryBarDto[] {
  const byTime = new Map<number, HistoryBarDto>();
  for (const bar of [...page, ...current]) {
    byTime.set(Number(bar.timeUnix), bar);
  }
  return [...byTime.values()].sort((left, right) => Number(left.timeUnix) - Number(right.timeUnix));
}

let sideTickBusy = false;

let sideTickAt = 0;
/** Contract the ticks on screen belong to. */
let tickSymbol = "";
const TICK_POLL_MS = 1000;
const SIDE_TICK_POLL_MS = 5000;

function showTicks(symbol: string, ticks: LiveTickDto[]) {
  tickSymbol = symbol;
  historicalTicks.set(
    ticks.map((tick) => ({
      time: beijingTime(Number(tick.timeUnix)),
      price: String(tick.price),
      volume: String(tick.volume),
      openInterest: String(tick.openInterest),
      side: `Raw(${tick.flag})`,
    })),
  );
}

/** Another contract's ticks go at once; the same contract's stay until the new ones come. */
function dropOtherTicks(symbol: string | undefined) {
  if (symbol && symbol === tickSymbol) return;
  tickSymbol = "";
  historicalTicks.set([]);
}

function refreshSideTicks() {
  const symbol = chartSymbol();
  if (!symbol || historyPeriod() === "分时" || sideTickBusy) return;
  if (queryState() === "加载中") return;
  const now = Date.now();
  if (now - sideTickAt < (historyPeriod() === "Tick" ? TICK_POLL_MS : SIDE_TICK_POLL_MS)) return;
  sideTickAt = now;
  sideTickBusy = true;
  void Core.marketRequestLiveTicks(symbol)
    .then((liveTicks) => {
      if (liveTicks.length > 0 && symbol === chartSymbol()) showTicks(symbol, liveTicks);
    })
    .catch(() => {
      // Keep the last side ticks when a live refresh misses.
    })
    .finally(() => {
      sideTickBusy = false;
    });
}

async function loadSideTicks(symbol: string, sequence: number) {
  try {
    const liveTicks = await Core.marketRequestLiveTicks(symbol);
    if (sequence !== querySequence) return;
    showTicks(symbol, liveTicks);
    sideTickNote.set(
      liveTicks.length > 0
        ? `${Core.marketLiveKlineNote()}。原始方向不解释为主动买卖。`
        : Core.marketLiveKlineNote() || "分笔明细没有返回记录",
    );
  } catch (error) {
    if (sequence !== querySequence) return;
    historicalTicks.set([]);
    sideTickNote.set(String(error));
  }
}

async function loadOlderHistory() {
  if (olderHistoryBusy || olderHistoryExhausted) return;
  const symbol = chartSymbol() || rows()[0]?.symbol;
  const current = allBars();
  if (!symbol || current.length === 0) return;
  const first = Number(current[0]?.timeUnix);
  if (!Number.isFinite(first) || first <= 0) {
    chartAction.set("当前最早K线没有可用时间，未申请更早历史");
    return;
  }
  olderHistoryBusy = true;
  const sequence = querySequence;
  chartAction.set("正在申请更早历史");
  try {
    const page = await Core.marketRequestOlderKlines(
      symbol,
      historyPeriod(),
      String(Math.trunc(first)),
      String(current.length),
    );
    if (sequence !== querySequence) return;
    const merged = page.length >= current.length ? page : mergeHistoryBars(current, page);
    const added = merged.length - current.length;
    if (added <= 0) {
      olderHistoryExhausted = true;
      chartAction.set(Core.marketLiveKlineNote() || "没有更早的服务器K线");
      return;
    }
    allBars.set(merged);
    await refreshChartIndicators(symbol, sequence);
    if (sequence !== querySequence) return;
    windowEnd.set(Math.min(merged.length, windowEnd() + added));
    if (klinePanActive) klinePanOriginEnd = Math.min(merged.length, klinePanOriginEnd + added);
    applyWindow();
    historyNote.set(
      `${symbol.toUpperCase()} ${historyPeriod()} ${merged.length} 根，${Core.marketLiveKlineNote()}。时间为北京时间。末根 ${merged[merged.length - 1]?.time ?? ""} 收 ${merged[merged.length - 1]?.close ?? ""}。`,
    );
    chartAction.set(`已补入更早K线 ${added} 根`);
  } catch (error) {
    if (sequence !== querySequence) return;
    chartAction.set(String(error));
  } finally {
    olderHistoryBusy = false;
  }
}

const rangeMode = signal(false);
const rangeStart = signal<number | null>(null);
export const klineRangeMode = () => rangeMode();

export function toggleRangeSelect() {
  const next = !rangeMode();
  rangeMode.set(next);
  rangeStart.set(null);
  chartAction.set(next ? "区间统计/放大：在图上点选起点和终点" : "已退出区间统计/放大");
}

export function pickRangeBar(visibleIndex: number | null) {
  if (!rangeMode() || visibleIndex == null) return;
  const bars = allBars();
  if (bars.length === 0) return;
  const size = Math.min(Math.max(windowSize(), 10), bars.length);
  const end = Math.min(Math.max(windowEnd(), size), bars.length);
  const start = end - size;
  const abs = start + visibleIndex;
  if (abs < 0 || abs >= bars.length) return;
  const anchor = rangeStart();
  if (anchor == null) {
    rangeStart.set(abs);
    chartAction.set(`区间起点 ${bars[abs]?.time ?? ""}`);
    return;
  }
  const from = Math.min(anchor, abs);
  const to = Math.max(anchor, abs);
  const slice = bars.slice(from, to + 1);
  let high = Number.NEGATIVE_INFINITY;
  let low = Number.POSITIVE_INFINITY;
  for (const bar of slice) {
    if (bar.highValue > high) high = bar.highValue;
    if (bar.lowValue < low) low = bar.lowValue;
  }
  windowSize.set(Math.max(10, to - from + 1));
  windowEnd.set(to + 1);
  applyWindow();
  rangeMode.set(false);
  rangeStart.set(null);
  chartAction.set(`区间 ${slice.length} 根，高 ${high}，低 ${low}`);
}

export function panChartByBars(delta: number) {
  if (historyPeriod() === "分时") return;
  const total = allBars().length;
  if (total === 0 || delta === 0) return;
  const size = Math.min(Math.max(windowSize(), 10), total);
  const next = Math.min(total, Math.max(size, windowEnd() + delta));
  if (next === windowEnd()) {
    if (delta > 0 && windowEnd() >= total) chartAction.set("已到最新K线");
    else if (delta < 0 && windowEnd() <= size) {
      if (olderHistoryExhausted) chartAction.set("已到最早K线");
      else void loadOlderHistory();
    }
    return;
  }
  batch(() => {
    windowEnd.set(next);
    applyWindow();
  });
  if (delta < 0) keepOlderHistoryReady();
}

/** Fetches the next older page before the drag reaches the oldest bar, so the drag never waits for it. */
function keepOlderHistoryReady() {
  const size = Math.min(windowSize(), allBars().length);
  if (windowEnd() - size < size / 2) void loadOlderHistory();
}

/** `dragBars` > 0 means the mouse moved right. The candles follow the drag. */
export function panKlineByGrab(dragBars: number) {
  if (historyPeriod() === "分时") return;
  const total = allBars().length;
  if (total === 0) return;
  const size = Math.min(Math.max(windowSize(), 10), total);
  const origin = klinePanActive ? klinePanOriginEnd : windowEnd();
  const next = Math.min(total, Math.max(size, origin - dragBars));
  panChartByBars(next - windowEnd());
  if (next >= total && dragBars < 0) chartAction.set("已到最新K线");
  else if (next <= size && olderHistoryExhausted) chartAction.set("已到最早K线");
}

export function showRecentBars(count: number | "all") {
  const total = allBars().length;
  if (total === 0) return;
  if (count === "all") {
    windowSize.set(total);
    windowEnd.set(total);
  } else {
    const size = Math.min(total, Math.max(10, count));
    windowSize.set(size);
    windowEnd.set(total);
  }
  applyWindow();
}

/** 最近时间范围: bars that fall on the last `days` trading dates of the chart. */
export function showRecentDays(days: number) {
  const bars = allBars();
  if (bars.length === 0) return;
  const lastDay = (bars[bars.length - 1].time || "").slice(0, 10);
  const last = Date.parse(`${lastDay}T00:00:00Z`);
  if (!Number.isFinite(last)) return;
  const cutoff = new Date(last - (Math.max(1, days) - 1) * 86400000).toISOString().slice(0, 10);
  const recent = new Set(bars.map((bar) => (bar.time || "").slice(0, 10)).filter((day) => day && day >= cutoff));
  const count = bars.filter((bar) => recent.has((bar.time || "").slice(0, 10))).length;
  showRecentBars(Math.max(10, count || bars.length));
  chartAction.set(`最近${days}天`);
}

export function panChart(direction: "left" | "right") {
  if (historyPeriod() === "分时") return;
  const total = allBars().length;
  if (total === 0) return;
  const step = Math.max(1, Math.floor(windowSize() / 4));
  if (direction === "left") {
    const nextEnd = Math.max(Math.min(windowSize(), total), windowEnd() - step);
    const atOldest = windowEnd() <= Math.min(windowSize(), total);
    windowEnd.set(nextEnd);
    applyWindow();
    if (atOldest) {
      chartAction.set("已到最早K线，准备申请更早历史");
      void loadOlderHistory();
    } else {
      chartAction.set("已左移");
    }
  } else {
    if (windowEnd() >= total) {
      chartAction.set("已到最新K线");
      return;
    }
    windowEnd.set(Math.min(total, windowEnd() + step));
    applyWindow();
    chartAction.set(windowEnd() >= total ? "已到最新K线" : "已右移");
  }
}

const hyperDrawingTarget = signal<string | null>(null);
let drawingLoadSequence = 0;

function drawingSymbol() {
  const target = hyperDrawingTarget();
  return target !== null && workspace() === "quotes" ? target : klineSymbol();
}

export function setHyperDrawingTarget(target: string | null) {
  const before = drawingSymbol();
  hyperDrawingTarget.set(target);
  syncDrawingTarget(before);
}

function syncDrawingTarget(before: string) {
  const next = drawingSymbol();
  if (before === next) return;
  batch(() => {
    drawings.set([]);
    selectedDrawingId.set(null);
    drawingPreview.set(null);
    cancelDrawing();
    drawTool.set("选择");
    rangeMode.set(false);
    rangeStart.set(null);
  });
  void reloadDrawings();
}

async function reloadDrawings() {
  const symbol = drawingSymbol();
  const sequence = ++drawingLoadSequence;
  if (!symbol) {
    drawings.set([]);
    return;
  }
  try {
    const loaded = await Core.listDrawings(symbol);
    if (sequence === drawingLoadSequence && symbol === drawingSymbol()) drawings.set(loaded);
  } catch (error) {
    if (sequence === drawingLoadSequence && symbol === drawingSymbol()) {
      drawings.set([]);
      historyNote.set(String(error));
    }
  }
}

const chartSymbol = signal("");
const chartBoard = signal<string[]>([]);
/** Symbols of the quote board the chart was opened from, in board order. */
export function setChartBoardSymbols(symbols: string[]) {
  chartBoard.set([...symbols]);
}
export const klineSymbol = () => chartSymbol() || rows()[0]?.symbol || "";

/** Shows the contract above (-1) or below (1) the current one in the board list. */
export function stepContract(delta: number) {
  const board = chartBoard().map((symbol) => ({ symbol }));
  const list = board.length > 0 ? board : rows();
  if (list.length === 0) {
    noteChartAction("当前行情列表没有可切换的合约");
    return;
  }
  const current = klineSymbol().toUpperCase();
  const index = list.findIndex((row) => row.symbol.toUpperCase() === current);
  const next = list[(index < 0 ? 0 : index + delta + list.length) % list.length];
  void loadLocalHistory(next.symbol);
  noteChartAction(`${delta < 0 ? "上翻合约" : "下翻合约"} ${next.symbol}`);
}

const browseSymbols = signal<string[]>([]);
export const quoteBrowseSymbols = () => browseSymbols();
export function rememberBrowse(symbol: string) {
  const next = [symbol, ...browseSymbols().filter((item) => item !== symbol)].slice(0, 40);
  browseSymbols.set(next);
}

const timeshareNote = signal("");
export const klineTimeshareNote = () => timeshareNote();

/** Loaded trading days, oldest first. */
const timeshareLoaded = signal<TimeshareDaySource[]>([]);
const timeshareDayCount = signal(TIMESHARE_DAYS_DEFAULT);
/** The days on show: the latest `timeshareDayCount` of the loaded ones. */
export const klineTimeshareDays = () => timeshareLoaded().slice(-timeshareDayCount());
export const klineTimeshareDayCount = () => timeshareDayCount();

let querySequence = 0;
const activeRequest = signal("");
const queryState = signal("未查询");
const querySource = signal("");
const queryCoverage = signal("");
const queryError = signal("");
const rangeFrom = signal("");
const rangeTo = signal("");
const historicalTicks = signal<Record<string, string>[]>([]);
const providerStatus = signal("");

export const historyQueryState = () => queryState();
export const historyQuerySource = () => querySource();
export const historyQueryCoverage = () => queryCoverage();
export const historyQueryError = () => queryError();
export const historyRangeFrom = () => rangeFrom();
export const historyRangeTo = () => rangeTo();
export const historyTickRows = () => historicalTicks();
export const historicalProviderStatus = () => providerStatus();
export const historyActiveRequest = () => activeRequest();

export function setHistoryRangeFrom(value: string) {
  rangeFrom.set(value);
}

export function setHistoryRangeTo(value: string) {
  rangeTo.set(value);
}

function nextRequestId() {
  querySequence += 1;
  const id = `history-${querySequence}`;
  activeRequest.set(id);
  return id;
}

function parsePayload(dto: MarketQueryDto): Record<string, any> {
  try {
    const value = JSON.parse(dto.payloadJson || "null");
    return value && typeof value === "object" ? value : {};
  } catch {
    return {};
  }
}

function beijingTime(seconds: number) {
  const date = new Date((seconds + 8 * 3600) * 1000);
  const pad = (value: number) => String(value).padStart(2, "0");
  return `${date.getUTCFullYear()}-${pad(date.getUTCMonth() + 1)}-${pad(date.getUTCDate())} ${pad(date.getUTCHours())}:${pad(date.getUTCMinutes())}:${pad(date.getUTCSeconds())}`;
}

function sourceLabel(dto: MarketQueryDto) {
  if (dto.result === "Unverified") return "Unverified";
  return dto.source || "—";
}

export function resultStateLabel(result: string) {
  switch (result) {
    case "Data":
      return "有数据";
    case "NoData":
      return "NoData";
    case "Unverified":
      return "未核实";
    case "Error":
      return "错误";
    default:
      return result;
  }
}

export function refreshHistoricalProviderStatus() {
  try {
    const dto = Core.marketQueryHistoricalStatus();
    const payload = parsePayload(dto);
    const state = String(payload.state ?? "");
    const generation = payload.generation == null ? "无" : String(payload.generation);
    const label = state === "Ready" ? "Ready" : state === "Closed" ? "Closed" : "Disconnected";
    const days = Array.isArray(payload.datasets?.local_historical_timeshare)
      ? payload.datasets.local_historical_timeshare
      : [];
    const coverage = days
      .map((day: any) => `${day.trading_date} ${day.points} 点`)
      .join("，");
    providerStatus.set(
      `HistoricalProvider ${label} · Generation ${generation} · 数据集 ${payload.dataset_state ?? "—"}${coverage ? ` · J2701 历史分时覆盖：${coverage}` : ""}`,
    );
    return state;
  } catch (error) {
    providerStatus.set(`HistoricalProvider 状态读取失败：${String(error)}`);
    return "Error";
  }
}

export function closeHistoricalProvider() {
  cancelHistoricalQuery();
  Core.marketHistoricalProviderDisconnect();
  refreshHistoricalProviderStatus();
  allBars.set([]);
  chartBars.set([]);
  indicators.set([]);
  timeshareLoaded.set([]);
  historicalTicks.set([]);
  queryState.set("NotConnected");
  querySource.set("");
  queryCoverage.set("");
  historyNote.set("HistoricalProvider 已关闭，当前没有有效的历史查询会话。");
  timeshareNote.set("HistoricalProvider 已关闭，当前没有有效的历史查询会话。");
}

export function openHistoricalProvider() {
  Core.marketHistoricalProviderConnect();
  refreshHistoricalProviderStatus();
}

export function cancelHistoricalQuery() {
  const id = activeRequest();
  if (id) Core.marketQueryCancel(id);
  querySequence += 1;
  activeRequest.set("");
  queryState.set("Cancelled");
  queryError.set("");
  historyNote.set("历史查询已取消。");
  timeshareNote.set("历史查询已取消。");
}

function applyFailure(dto: MarketQueryDto, target: "kline" | "timeshare") {
  queryState.set(dto.result === "Error" ? `Error ${dto.errorCode}` : resultStateLabel(dto.result));
  querySource.set(dto.result === "Unverified" ? "Unverified" : dto.source);
  const message =
    dto.result === "NoData"
      ? `NoData：${dto.message || "没有历史数据"}`
      : dto.result === "Error"
        ? `加载失败（${dto.errorCode}）：${dto.message}`
        : dto.message;
  if (target === "timeshare") {
    const liveNote = Core.marketLiveKlineNote();
    timeshareNote.set(liveNote ? `${message}。${liveNote}` : message);
  }
  else {
    const liveNote = Core.marketLiveKlineNote();
    historyNote.set(liveNote ? `${message}。${liveNote}` : message);
  }
  if (dto.result === "Error") queryError.set(message);
  if (target === "kline") {
    allBars.set([]);
    indicators.set([]);
    chartBars.set([]);
  }
}

type TimeshareDaySource = HistoricalTimeshareDto & { nightBefore: boolean };

/** A night session leads to a day unless a holiday lies before it. */
function timeshareDay(symbol: string, day: HistoricalTimeshareDto): TimeshareDaySource {
  const before = Core.previousTradingDate(symbol, day.tradeDate);
  const gap = (Date.parse(day.tradeDate) - Date.parse(before)) / 86400000;
  const monday = new Date(Date.parse(day.tradeDate)).getUTCDay() === 1;
  return { ...day, nightBefore: gap === (monday ? 3 : 1) };
}

/** Days kept on this machine, read without a connection. */
function storedTimeshare(symbol: string, date: string, requestId: string): HistoricalTimeshareDto | null {
  const dto = Core.marketQueryHistoricalTimeshareRequest(symbol, "", date, requestId);
  if (dto.result !== "Data" && dto.result !== "Unverified") {
    if (!date) applyFailure(dto, "timeshare");
    return null;
  }
  return { ...Core.marketQueryTimesharePoints(symbol, "", date, requestId), source: sourceLabel(dto) };
}

async function extendTimeshare(symbol: string, sequence: number) {
  while (timeshareLoaded().length < timeshareDayCount()) {
    const first = timeshareLoaded()[0];
    const date = first ? Core.previousTradingDate(symbol, first.tradeDate) : "";
    if (!date) return;
    const day = first.source === "HistoricalNetwork"
      ? await Core.marketRequestLiveTimeshare(symbol, date)
      : storedTimeshare(symbol, date, activeRequest());
    if (sequence !== querySequence) return;
    if (!day || day.points.length === 0 || day.tradeDate >= timeshareLoaded()[0].tradeDate) return;
    timeshareLoaded.set([timeshareDay(symbol, day), ...timeshareLoaded()]);
  }
}

export async function loadLocalTimeshare() {
  const symbol = klineSymbol();
  timeshareLoaded.set([]);
  queryError.set("");
  if (!symbol) {
    timeshareNote.set("未选择合约，无法查询分时。");
    queryState.set("NoData");
    return;
  }
  const requestId = nextRequestId();
  const sequence = querySequence;
  queryState.set("加载中");
  try {
    startLiveQuotes(chartLiveSymbols(symbol));
    const live = await Core.marketRequestLiveTimeshare(symbol, "");
    if (sequence !== querySequence) return;
    const latest = live.points.length > 0 ? live : storedTimeshare(symbol, "", requestId);
    refreshHistoricalProviderStatus();
    if (!latest) return;
    if (latest.points.length === 0) {
      queryState.set("NoData");
      timeshareNote.set(`${symbol.toUpperCase()} 没有分时记录。${latest.note}`);
      return;
    }
    timeshareLoaded.set([timeshareDay(symbol, latest)]);
    queryState.set(latest.source === "Unverified" ? "未核实" : "Data");
    querySource.set(latest.source);
    await extendTimeshare(symbol, sequence);
    if (sequence !== querySequence) return;
    const days = timeshareLoaded();
    const coverage = `${days[0].tradeDate} 至 ${days[days.length - 1].tradeDate}，共 ${days.length} 个交易日`;
    queryCoverage.set(coverage);
    timeshareNote.set(`数据来源 ${latest.source} · ${symbol} · ${coverage}。${latest.note}`);
  } catch (error) {
    if (sequence !== querySequence) return;
    queryState.set("Error");
    queryError.set(String(error));
    timeshareNote.set(`加载失败：${String(error)}`);
  }
}

let timeshareRefreshing = false;

/** Reads the latest day again while its session is open. */
export async function refreshLatestTimeshare() {
  const symbol = klineSymbol();
  const sequence = querySequence;
  const last = timeshareLoaded()[timeshareLoaded().length - 1];
  if (!last || last.source !== "HistoricalNetwork" || timeshareRefreshing) return;
  timeshareRefreshing = true;
  try {
    const live = await Core.marketRequestLiveTimeshare(symbol, "");
    if (sequence !== querySequence || live.points.length === 0) return;
    const kept = timeshareLoaded().filter((day) => day.tradeDate < live.tradeDate);
    timeshareLoaded.set([...kept, timeshareDay(symbol, live)]);
  } finally {
    timeshareRefreshing = false;
  }
}

function applyTimeshareDayCount(count: number) {
  timeshareDayCount.set(Math.min(TIMESHARE_DAYS_MAX, Math.max(1, Math.round(count))));
}

export function setTimeshareDayCount(count: number) {
  applyTimeshareDayCount(count);
  chartAction.set(`分时图显示 ${timeshareDayCount()} 个交易日`);
  void Core.saveTimeshareDays(String(timeshareDayCount())).catch((error) => chartAction.set(String(error)));
  void extendTimeshare(klineSymbol(), querySequence).catch((error) => chartAction.set(String(error)));
}

export async function restoreTimeshareDayCount() {
  const saved = Number(await Core.loadTimeshareDays());
  if (saved >= 1) applyTimeshareDayCount(saved);
}

export async function loadHistoricalTicks() {
  const symbol = klineSymbol();
  dropOtherTicks(symbol);
  allBars.set([]);
  chartBars.set([]);
  indicators.set([]);
  const requestId = nextRequestId();
  const sequence = querySequence;
    queryState.set("加载中");
    queryError.set("");
    if (!symbol) {
      queryState.set("NoData");
      historyNote.set("未选择合约，无法查询历史 Tick。");
      return;
    }
    try {
      startLiveQuotes(chartLiveSymbols(symbol));
      const liveTicks = await Core.marketRequestLiveTicks(symbol);
      if (sequence !== querySequence) return;
      if (liveTicks.length > 0) {
        showTicks(symbol, liveTicks);
        queryState.set("Data");
        querySource.set("LivePush");
        queryCoverage.set(`历史 Tick ${liveTicks.length} 条`);
        historyNote.set(
          `${symbol} 历史 Tick ${liveTicks.length} 条。${Core.marketLiveKlineNote()}。时间为北京时间。原始方向不解释为主动买卖。`,
        );
        return;
      }
      const dto = Core.marketQueryHistoricalTicks(symbol, "", "", "", "", "", requestId);
    if (sequence !== querySequence) return;
    refreshHistoricalProviderStatus();
    if (dto.result !== "Data" && dto.result !== "Unverified") {
      applyFailure(dto, "kline");
      return;
    }
    const payload = parsePayload(dto);
    const ticks = Array.isArray(payload.ticks) ? payload.ticks : [];
    tickSymbol = symbol;
    historicalTicks.set(
      ticks.map((tick: any) => ({
        time: beijingTime(Math.floor(Number(tick.time_unix_ms) / 1000)),
        price: String(tick.price ?? "—"),
        volume: String(tick.volume ?? "—"),
        openInterest: tick.open_interest == null ? "" : String(tick.open_interest),
        side: tick.side == null ? "—" : String(tick.side),
      })),
    );
    queryState.set(resultStateLabel(dto.result));
    querySource.set(sourceLabel(dto));
    const coverage = payload.coverage ?? {};
    queryCoverage.set(`历史 Tick ${coverage.returned_count ?? ticks.length} 条 · 时间区间 [from, to)`);
    historyNote.set(
      `${symbol} 历史 Tick ${ticks.length} 条，${dto.result === "Unverified" ? "来源未核实（Unverified）" : `来源 ${dto.source}`}。${dto.message}`,
    );
  } catch (error) {
    if (sequence !== querySequence) return;
    queryState.set("Error");
    historyNote.set(`加载失败：${String(error)}`);
  }
}

/** Puts a freshly opened series on the chart, at its newest bars. */
function showLoadedBars(bars: HistoryBarDto[]) {
  batch(() => {
    allBars.set(bars);
    windowSize.set(Math.min(KLINE_DEFAULT_BARS, Math.max(bars.length, 10)));
    windowEnd.set(bars.length);
    cancelDrawing();
    selectedDrawingId.set(null);
    drawingPreview.set(null);
    chartAction.set("图表窗口未调整");
    applyWindow();
  });
}

function finishLiveHistory(symbol: string, note: string) {
  const shown = allBars();
  const last = shown[shown.length - 1];
  queryState.set("Data");
  querySource.set("LivePush");
  historyNote.set(
    `${symbol.toUpperCase()} ${historyPeriod()} ${shown.length} 根，${note}。时间为北京时间。末根 ${last?.time ?? ""} 收 ${last?.close ?? ""}。`,
  );
  keepOlderHistoryReady();
}

export async function loadLocalHistory(symbolOverride?: string) {
  if (symbolOverride) chartSymbol.set(symbolOverride);
  const opened = symbolOverride || klineSymbol();
  if (opened) rememberBrowse(opened);
  if (historyPeriod() === "分时") {
    allBars.set([]);
    indicators.set([]);
    chartBars.set([]);
    await loadLocalTimeshare();
    historyNote.set(timeshareNote());
    return;
  }
  if (historyPeriod() === "Tick") {
    await loadHistoricalTicks();
    return;
  }
  sideTickNote.set("");
  olderHistoryExhausted = false;
  const symbol = chartSymbol() || rows()[0]?.symbol;
  dropOtherTicks(symbol);
  queryCoverage.set("");
  queryError.set("");
  if (!symbol) {
    allBars.set([]);
    indicators.set([]);
    chartBars.set([]);
    drawings.set([]);
    historyNote.set("自选为空，无法读取K线。");
    queryState.set("NoData");
    return;
  }
  const requestId = nextRequestId();
  const sequence = querySequence;
  queryState.set("加载中");
  historyNote.set(`${symbol.toUpperCase()} ${historyPeriod()} 正在读取服务器K线。`);
  try {
    Core.clearLiveChartSeries();
    startLiveQuotes(chartLiveSymbols(symbol));
    historyNeedsLiveReload = !Core.quantfalconMarketStatus().authenticated;
    // A series seen before is drawn at once and brought up to date by the reply.
    const known = Core.reopenChartSeries(symbol, historyPeriod());
    if (known.length > 0) {
      showLoadedBars(known);
      void refreshChartIndicators(symbol, sequence);
      void reloadDrawings();
    }
    const liveBars = known.length > 0
      ? await Core.marketRequestRecentKlines(symbol, historyPeriod())
      : await Core.marketRequestLiveKlines(symbol, historyPeriod());
    if (sequence !== querySequence) return;
    if (known.length > 0) {
      showLiveBars(symbol, liveBars);
      finishLiveHistory(symbol, liveBars.length > 0 ? Core.marketLiveKlineNote() : "服务器没有返回，显示的是上次读取的K线");
      await loadSideTicks(symbol, sequence);
      return;
    }
    if (liveBars.length === 0) {
      allBars.set([]);
      indicators.set([]);
      chartBars.set([]);
    }
    if (liveBars.length > 0) {
      const { from, to } = rangeBounds();
      if (from === null && to === null) {
        // The candles do not wait for the indicators, the drawings and the ticks.
        indicators.set([]);
        showLoadedBars(liveBars);
        finishLiveHistory(symbol, Core.marketLiveKlineNote());
        await Promise.all([refreshChartIndicators(symbol, sequence), reloadDrawings(), loadSideTicks(symbol, sequence)]);
        return;
      }
      allBars.set(liveBars);
      await coverHistoryRange(symbol, sequence);
      if (sequence !== querySequence) return;
      await refreshChartIndicators(symbol, sequence);
      if (sequence !== querySequence) return;
      const ranged = applyHistoryRange(allBars(), indicators());
      indicators.set(ranged.points);
      showLoadedBars(ranged.bars);
      finishLiveHistory(symbol, Core.marketLiveKlineNote());
      await Promise.all([reloadDrawings(), loadSideTicks(symbol, sequence)]);
      return;
    }
    const liveNote = Core.marketLiveKlineNote();
    const local = await Core.marketQueryLocalHistory(
      symbol,
      historyPeriod(),
      rangeFrom(),
      rangeTo(),
      requestId,
    );
    if (sequence !== querySequence) return;
    const dto = local.query;
    refreshHistoricalProviderStatus();
    if (dto.result !== "Data" && dto.result !== "Unverified") {
      applyFailure(dto, "kline");
      return;
    }
    const payload = parsePayload(dto);
    const bars = local.bars;
    batch(() => {
      allBars.set(bars);
      indicators.set(local.indicators);
    });
    windowSize.set(Math.min(KLINE_DEFAULT_BARS, Math.max(bars.length, 10)));
    windowEnd.set(bars.length);
    cancelDrawing();
    selectedDrawingId.set(null);
    drawingPreview.set(null);
    chartAction.set("图表窗口未调整");
    applyWindow();
    await reloadDrawings();
    if (sequence !== querySequence) return;
    const source = sourceLabel(dto);
    queryState.set(resultStateLabel(dto.result));
    querySource.set(source);
    const coverage = payload.coverage ?? {};
    const availableStart = coverage.available_start ? beijingTime(Number(coverage.available_start)) : "—";
    const availableEnd = coverage.available_end ? beijingTime(Number(coverage.available_end)) : "—";
    const returnedStart = coverage.returned_start ? beijingTime(Number(coverage.returned_start)) : "—";
    const returnedEnd = coverage.returned_end ? beijingTime(Number(coverage.returned_end)) : "—";
    queryCoverage.set(
      `时间区间 [from, to) · 可用 ${availableStart} 至 ${availableEnd} · 返回 ${returnedStart} 至 ${returnedEnd} · 匹配 ${coverage.matched_count ?? bars.length} 根 · 返回 ${coverage.returned_count ?? bars.length} 根`,
    );
    const location = dto.result === "Unverified"
      ? `来源未核实（Unverified）${dto.location.includes("SQLite") ? "，来自 sqlite" : ""}，位置 ${dto.location}`
      : source === "LocalFile" && payload.file
        ? `来自 ${payload.file}，来源 LocalFile`
        : `来源 ${source}`;
    const windowText = historyNote();
    historyNote.set(
      `${String(payload.symbol ?? symbol).toUpperCase()} ${historyPeriod()} ${bars.length} 根，${location}。${liveNote ? `${liveNote}。` : ""}时间为北京时间。当前窗口显示末尾。末根 ${bars[bars.length - 1]?.time ?? ""} 收 ${bars[bars.length - 1]?.close ?? ""}。`,
    );
    await loadSideTicks(symbol, sequence);
  } catch (error) {
    if (sequence !== querySequence) return;
    allBars.set([]);
    indicators.set([]);
    chartBars.set([]);
    queryState.set("Error");
    queryError.set(String(error));
    historyNote.set(`加载失败：${String(error)}`);
  }
}

export function setDrawTool(tool: DrawTool) {
  batch(() => {
    drawTool.set(tool);
    cancelDrawing();
    if (tool !== "选择") selectedDrawingId.set(null);
  });
  chartAction.set(tool === "选择" ? "画线工具：选择" : `画线工具：${tool}，在K线图上点选位置`);
}

export function setDrawNote(value: string) {
  drawNote.set(value);
}

export function setDrawColor(value: string) {
  drawColor.set(value);
}

export function selectDrawing(id: number | null) {
  selectedDrawingId.set(id);
  if (id == null) {
    chartAction.set("未选中画线");
    return;
  }
  const item = drawings().find((row) => row.id === id);
  chartAction.set(item ? `已选中 ${item.label}` : "未选中画线");
}

/** Gives the drawing just added the default colour, line type and width. */
async function colorized(symbol: string, rows: DrawingDto[], style = drawColor().trim()): Promise<DrawingDto[]> {
  if (!style || rows.length === 0) return rows;
  const last = rows.reduce((newest, row) => (row.id > newest.id ? row : newest));
  try {
    return await Core.updateDrawingProps(symbol, last.id, style, last.text);
  } catch {
    return rows;
  }
}

export async function addHorizontalLine(priceOverride?: number) {
  const symbol = drawingSymbol();
  const bars = chartBars();
  const typed = drawPrice().trim();
  const price = priceOverride ?? (typed ? Number(typed) : bars[bars.length - 1]?.closeValue);
  if (!symbol || price === undefined || !Number.isFinite(price)) {
    historyNote.set("请先读取本地K线，或输入水平线价格。");
    return;
  }
  try {
    drawings.set(await colorized(symbol, await Core.addHline(symbol, price)));
    historyNote.set(`已在 ${symbol} 画水平线 ${price}。画线只保存在本地。`);
  } catch (error) {
    historyNote.set(String(error));
  }
}

/** Anchors a tool needs. 折线 takes any number and ends with a double click. */
function anchorsNeeded(tool: DrawTool): number {
  if (tool === "折线") return Number.POSITIVE_INFINITY;
  if (tool === "通道线" || tool === "三角形") return 3;
  if (tool === "水平线" || tool === "压力线" || tool.includes("标注") || MARK_KIND[tool]) return 1;
  return 2;
}

function drawKind(tool: DrawTool): string {
  if (tool === "水平线" || tool === "压力线") return "hline";
  if (tool === "趋势线") return "trend";
  if (tool === "射线") return "ray";
  if (tool === "通道线") return "parallel";
  if (tool === "三角形") return "triangle";
  if (tool === "折线") return "fold";
  if (tool === "价格标注") return "pricenote";
  if (tool === "标注" || tool === "文字标注") return "note";
  return MARK_KIND[tool] ?? SPAN_KIND[tool] ?? "";
}

function drawingFrom(kind: string, anchors: DrawAnchor[]): DrawingDto {
  const [a, b = a, c] = kind === "fold" ? [anchors[0], anchors[anchors.length - 1]] : anchors;
  return {
    id: 0,
    kind,
    label: "",
    price: a.price,
    price2: b.price,
    price3: c?.price ?? 0,
    timeUnix: kind === "hline" ? 0 : a.timeUnix,
    timeUnix2: kind === "hline" ? 0 : b.timeUnix,
    timeUnix3: c?.timeUnix ?? 0,
    text: kind === "fold" ? anchors.map((point) => `${point.timeUnix}:${point.price}`).join(",") : "",
    color: drawColor().trim(),
  };
}

/** The drawing in progress, its next anchor following the pointer. */
export function klinePendingDrawing(): DrawingDto | null {
  const anchors = drawAnchors();
  const pointer = drawPointer();
  if (anchors.length === 0 || !pointer) return null;
  return drawingFrom(drawKind(drawTool()), [...anchors, pointer]);
}

export function moveDrawPointer(anchor: DrawAnchor | null) {
  const now = drawPointer();
  if (now?.timeUnix === anchor?.timeUnix && now?.price === anchor?.price) return;
  drawPointer.set(anchor);
}

export function cancelDrawing() {
  drawAnchors.set([]);
  drawPointer.set(null);
}

function storeDrawing(symbol: string, item: DrawingDto): Promise<DrawingDto[]> {
  const { kind, timeUnix, price, timeUnix2, price2, timeUnix3, price3, text } = item;
  if (kind === "hline") return Core.addHline(symbol, price);
  if (kind === "trend") return Core.addTrend(symbol, timeUnix, price, timeUnix2, price2);
  if (kind === "ray") return Core.addRay(symbol, timeUnix, price, timeUnix2, price2);
  if (kind === "parallel") return Core.addParallel(symbol, timeUnix, price, timeUnix2, price2, timeUnix3, price3);
  if (kind === "triangle") return Core.addTriangle(symbol, timeUnix, price, timeUnix2, price2, timeUnix3, price3);
  if (kind === "fold") return Core.addFold(symbol, text);
  if (kind === "note") return Core.addNote(symbol, timeUnix, price, text || "标注");
  if (kind === "pricenote") return Core.addPriceNote(symbol, timeUnix, price);
  if (Object.values(MARK_KIND).includes(kind)) return Core.addMarker(symbol, kind, timeUnix, price);
  return Core.addSpan(symbol, kind, timeUnix, price, timeUnix2, price2);
}

/** Saves a drawing and returns its id. */
export async function addDrawing(item: DrawingDto): Promise<number | null> {
  const symbol = drawingSymbol();
  if (!symbol) return null;
  try {
    const rows = await colorized(symbol, await storeDrawing(symbol, item), item.color);
    if (symbol !== drawingSymbol()) return null;
    drawings.set(rows);
    return rows.reduce((newest, row) => Math.max(newest, row.id), 0);
  } catch (error) {
    historyNote.set(String(error));
    chartAction.set(String(error));
    return null;
  }
}

export async function addDrawAnchor(anchor: DrawAnchor): Promise<{ id: number; kind: string } | null> {
  const tool = drawTool();
  const kind = drawKind(tool);
  if (!kind || !drawingSymbol()) return null;
  const anchors = drawAnchors();
  const last = anchors[anchors.length - 1];
  const again = last?.timeUnix === anchor.timeUnix;
  if (kind === "fold" && again && anchors.length > 1) return finishDrawing(kind, anchors);
  // Two anchors on one bar give no line: wait for another bar.
  if (again) return null;
  const next = [...anchors, anchor];
  if (next.length >= anchorsNeeded(tool)) return finishDrawing(kind, next);
  drawAnchors.set(next);
  drawPointer.set(anchor);
  chartAction.set(kind === "fold" ? `${tool}：继续点选，双击结束` : `${tool}：再点选下一个位置，Esc 取消`);
  return null;
}

async function finishDrawing(kind: string, anchors: DrawAnchor[]) {
  const item = drawingFrom(kind, anchors);
  if (kind === "note") item.text = drawNote().trim();
  setDrawTool("选择");
  const id = await addDrawing(item);
  if (id == null) return null;
  chartAction.set("画线已保存，单击画线可选中，右键可删除");
  return { id, kind };
}

export async function removeSelectedDrawing() {
  const symbol = drawingSymbol();
  const id = selectedDrawingId();
  if (!symbol || id == null) {
    historyNote.set("请先选中一条画线。");
    return;
  }
  try {
    drawings.set(await Core.removeDrawing(symbol, id));
    selectedDrawingId.set(null);
    historyNote.set("已删除选中画线。");
  } catch (error) {
    historyNote.set(String(error));
  }
}

export async function applyDrawingProps() {
  const id = selectedDrawingId();
  if (id == null) {
    historyNote.set("请先选中一条画线再改属性。");
    return;
  }
  await setDrawingProps(id, drawColor().trim(), drawNote().trim());
}

export async function setDrawingProps(id: number, style: string, text: string) {
  const symbol = drawingSymbol();
  if (!symbol) return;
  try {
    drawings.set(await Core.updateDrawingProps(symbol, id, style, text));
    historyNote.set("已更新画线属性。");
  } catch (error) {
    historyNote.set(String(error));
  }
}

export function previewDrawingMove(next: DrawingDto) {
  const source = drawingPreview() ?? drawings();
  drawingPreview.set(
    source.map((row) => (row.id === next.id ? { ...next, label: row.label } : row)),
  );
}

export function cancelDrawingPreview() {
  drawingPreview.set(null);
}

export async function commitDrawingMove(next: DrawingDto) {
  const symbol = drawingSymbol();
  drawingPreview.set(null);
  if (!symbol) return;
  try {
    drawings.set(
      await Core.moveDrawing(
        symbol,
        next.id,
        next.timeUnix,
        next.price,
        next.timeUnix2,
        next.price2,
        next.timeUnix3,
        next.price3,
      ),
    );
    if (next.kind === "fold" || next.kind === "pricenote") {
      drawings.set(await Core.updateDrawingProps(symbol, next.id, next.color, next.text));
    }
    selectedDrawingId.set(next.id);
    historyNote.set("画线位置已保存。");
  } catch (error) {
    historyNote.set(String(error));
  }
}

export async function moveSelectedToHover() {
  const symbol = drawingSymbol();
  const id = selectedDrawingId();
  const item = drawings().find((row) => row.id === id);
  const bars = chartBars();
  const bar = bars[chartHoverIndex() ?? bars.length - 1] ?? bars[bars.length - 1];
  if (!symbol || !item || !bar) {
    historyNote.set("请先选中画线，并悬停到目标K线。");
    return;
  }
  try {
    const typed = drawPrice().trim();
    const price = typed ? Number(typed) : bar.closeValue;
    if (item.kind === "hline") {
      drawings.set(
        await Core.moveDrawing(symbol, item.id, item.timeUnix, price, item.timeUnix2, price, item.timeUnix3, item.price3),
      );
    } else if (item.kind === "note") {
      drawings.set(
        await Core.moveDrawing(symbol, item.id, bar.timeUnix, price, bar.timeUnix, price, 0, 0),
      );
    } else {
      // Shift the first anchor to the hovered bar; keep relative second/third times.
      const dt = bar.timeUnix - item.timeUnix;
      drawings.set(
        await Core.moveDrawing(
          symbol,
          item.id,
          bar.timeUnix,
          price,
          item.timeUnix2 + dt,
          item.price2,
          item.timeUnix3 === 0 ? 0 : item.timeUnix3 + dt,
          item.price3,
        ),
      );
    }
    historyNote.set("已按数据坐标移动画线锚点。缩放平移不会改写这些时间/价格。");
  } catch (error) {
    historyNote.set(String(error));
  }
}

export async function clearLocalDrawings() {
  const symbol = drawingSymbol();
  if (!symbol) return;
  try {
    drawings.set(await Core.clearDrawings(symbol));
    cancelDrawing();
    selectedDrawingId.set(null);
    historyNote.set("本地画线已清除。");
  } catch (error) {
    historyNote.set(String(error));
  }
}

export async function refreshDrawings() {
  await reloadDrawings();
}

export async function runLocalFormula() {
  const symbol = klineSymbol() || activeSymbol();
  if (!symbol) {
    formulaNote.set("自选为空，公式没有本地K线可算。");
    formulaRun.set({ times: [], lines: [] });
    return;
  }
  try {
    await Core.loadHistory(symbol, historyPeriod());
    const run = await Core.runFormula(symbol, historyPeriod(), formulaSource());
    formulaRun.set(run);
    const summary = run.lines.map((line) => `${line.name}=${line.last}`).join("，");
    formulaNote.set(`${symbol} ${historyPeriod()} 本地公式结果：${summary}`);
  } catch (error) {
    formulaRun.set({ times: [], lines: [] });
    formulaNote.set(String(error));
  }
}

export async function refreshConditions() {
  try {
    conditionRows.set(await Core.localConditions());
  } catch (error) {
    toolsNote.set(String(error));
  }
}

export async function addLocalCondition() {
  const symbol = activeSymbol() || draftSymbol();
  const price = Number(conditionPrice());
  const quantity = Number(conditionQty());
  try {
    conditionRows.set(
      await Core.addLocalCondition(symbol, conditionSide(), conditionCompare(), price, quantity),
    );
    toolsNote.set("条件单草稿已保存在本地。行情未接入，草稿不会触发。");
  } catch (error) {
    toolsNote.set(String(error));
  }
}

export async function removeLocalCondition(id: number) {
  try {
    conditionRows.set(await Core.removeLocalCondition(id));
  } catch (error) {
    toolsNote.set(String(error));
  }
}

export const newsClasses = () => newsClassRows();
export const settlementSummary = () => settlementNote();

export async function loadNewsClasses() {
  try {
    newsClassRows.set(await Core.newsClasses());
    toolsNote.set(`已读取本地资讯分类 ${newsClassRows().length} 项。正文仍不请求资讯服务器。`);
  } catch (error) {
    newsClassRows.set([]);
    toolsNote.set(String(error));
  }
}

export function bytesToBase64(bytes: Uint8Array): string {
  const table = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
  let out = "";
  for (let i = 0; i < bytes.length; i += 3) {
    const a = bytes[i];
    const b = i + 1 < bytes.length ? bytes[i + 1] : 0;
    const c = i + 2 < bytes.length ? bytes[i + 2] : 0;
    const triple = (a << 16) | (b << 8) | c;
    out += table[(triple >> 18) & 63];
    out += table[(triple >> 12) & 63];
    out += i + 1 < bytes.length ? table[(triple >> 6) & 63] : "=";
    out += i + 2 < bytes.length ? table[triple & 63] : "=";
  }
  return out;
}

export async function parseSettlementBytes(name: string, bytes: Uint8Array) {
  try {
    const summary = Core.parseSettlementBase64(name, bytesToBase64(bytes));
    settlementNote.set(summary);
    toolsNote.set(summary.split("\n")[0] ?? summary);
  } catch (error) {
    settlementNote.set(String(error));
    toolsNote.set(String(error));
  }
}

export function checkLocalConditions() {
  try {
    Core.evaluateLocalConditions();
  } catch (error) {
    toolsNote.set(String(error));
  }
}

export async function importWatchlistText(raw: string) {
  try {
    rows.set(await Core.importWatchlistJson(raw));
    refreshFromCore();
    refreshDepth();
    toolsNote.set(`已导入 ${rows().length} 个本地代码。价格栏保持空白。`);
    notice.set("自选已从本地文件导入。价格栏保持空白，直到行情通道接入。");
  } catch (error) {
    toolsNote.set(String(error));
  }
}

export function connectQuotes() {
  startLiveQuotes(rows().map((row) => row.symbol));
}

export function visibleGroups() {
  return groups().filter((group) => group.section === section());
}
