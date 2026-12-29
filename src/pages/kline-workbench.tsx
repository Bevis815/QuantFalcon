// SPDX-License-Identifier: GPL-3.0-only
import { computed, effect, Image, keymap, List, pixelRatio, signal, View } from "nsh";
import { Canvas, Text } from "../ui/localized";
import { language, tr } from "../i18n";
import type { CanvasRenderingContext2D, CanvasSize } from "nsh";
import handGrab from "../assets/cursor/hand-grab.png";
import { openCommonIndex } from "./indicator-dialogs";
import { KlineChartMenu } from "./kline-chart-menu";
import {
  addKlineSubPane,
  klineChartPage,
  klineChartStyle,
  klineChartToolsOpen,
  klineDrawColorDialogOpen,
  klineDrawManagerOpen,
  klineDrawPropsId,
  klineEnlargeMain,
  klineHideDrawings,
  klineHideMainIndicators,
  klineLogCoord,
  klineMainOverlays,
  klineQuotePanelOpen,
  klineReverseCoord,
  klineShowDaySplit,
  klineShowLimitLines,
  klineShowOvernightBox,
  klineShowOvernightGap,
  klineShowPressureLines,
  klineShowSwingPrices,
  klineShowUnfilledGap,
  klineShowXAxis,
  klineShowXGrid,
  klineShowYAxis,
  klineShowYearLine,
  klineShowYGrid,
  klineShowWarningLines,
  klineIncludeOverlayInScale,
  klineSubPaneHeights,
  parseSubPaneHeights,
  SUB_PANE_MAX,
  SUB_PANE_MIN,
  klineSubPanes,
  klineVerticalScale,
  klineWarningOpen,
  PERIOD_CODE_PERIODS,
  removeKlineSubPane,
  showKlineWarningList,
  toggleFlag,
} from "./kline-chart-state";
import { wizardAccept, wizardClose, wizardOpen, wizardType } from "./keyboard-wizard";
import {
  DrawColorDialog,
  DrawManagerDialog,
  DrawPropsDialog,
  DrawToolbox,
  SymbolPicker,
  symbolPickerOpen,
} from "./kline-drawbar";
import { latestSwingLevels, swingLabels } from "./kline-swing";
import {
  maPeriods, commonFormulasOf, klineStudyTarget, klineStudyTargetPinned, libraryEntry, overlayFormulaLines, paneFormulaLines, pinStudyTarget, reloadAppliedFormulas, replaceChartStudy, userStudies } from "./kline-studies";
import {
  axisText,
  CHART,
  clipTo,
  FORMULA_LINE_COLORS,
  formulaLineColor,
  formulaStick,
  hairline,
  interestAxisTop,
  interestBars,
  mainPriceTicks,
  noInterest,
  averageBy,
  paintBamboo,
  paintBars,
  paintCandles,
  paintFormulas,
  paintGridColumns,
  paintGridRows,
  paintInterestLine,
  paintPaneBorder,
  paintSeries,
  paintText,
  paintTower,
  strokePoints,
  strokeSegment,
  studyTicks,
  volumeAxisTop,
  volumeBars,
  volumeTicks,
  type CandlePaint,
  type FormulaView,
  type PaneFrame,
} from "./kline-paint";
import { TimeshareChart } from "./timeshare-chart";
import {
  chartTitleText,
  contractCode,
  DelayBadge,
  MenuName,
  PeriodMenu,
  popupColumns,
  popupHeight,
  TitleParts,
  TitlePeriod,
  TitlePopup,
  type TitlePart,
  closeTitlePopups,
} from "./chart-title";
import { IndexContribution } from "./index-contribution";
import { TickChart, tickSeries } from "./tick-chart";
import { Loading } from "../ui/loading";
import type { FormulaLineDto, HistoryBarDto, IndicatorPointDto, LiveTickDto } from "quantfalcon-native";
import { Core } from "quantfalcon-native";
import { bandCenterX, bandStep, isMarkKind, nearestBandIndex, priceToY, snapPrice, yDomainForChart, yToPrice } from "../chart-geom";
import { barIndexAt, parseDrawStyle } from "../drawing-shapes";
import { barSecondsLeft, clockText, secondsText } from "./clock";
import { changeBase } from "./quote-display";
import {
  bindDrawingAxis,
  clickBeside,
  drawingBusy,
  drawingCursor,
  moveDrawing,
  paintDrawings,
  plotSize,
  pressDrawing,
  releaseDrawing,
  takesPress,
} from "./kline-drawings";
import type { DataTableColumn } from "../ui/data-table";
import { Empty } from "../ui/empty";
import { Badge } from "../ui/badge";
import { ToolbarLabel } from "../ui/toolbar-label";
import { Input } from "../ui/input";
import { QuoteTable } from "../ui/data-table";
import { F10Workbench } from "./f10-workbench";
import { NewsWorkbench } from "./news-workbench";
import { maAlgorithm, options } from "../menus/state";
import { setNotice } from "./trade-store";
import { fillTickAnalysis, openTickAnalysis } from "./tick-analysis";
import { clockText as tradeClock, mergeSessionTicks, priceLabelStep, priceLevels, sessionTrades, type SessionTrade } from "./tick-trades";
import { showQuoteBoard } from "./quote-workbench";
import {
  addHorizontalLine,
  applyDrawingProps,
  klineAllBars,
  klineChartBars,
  klineChartAction,
  klineChartHoverIndex,
  klineRangeMode,
  pickRangeBar,
  klineDrawColor,
  klineDrawNote,
  klineDrawPrice,
  klineDrawTool,
  klineDrawings,
  klineHistoryNote,
  klineHistoryPeriod,
  klineTimeshareDays,
  restoreTimeshareDayCount,
  klineTimeshareNote,
  formulaResults,
  klineOverlay,
  klineSelectedDrawingId,
  klineStudy,
  klineSymbol,
  loadLocalHistory,
  liveQuoteTick,
  localPriceWarningRows,
  chartLiveSymbols,
  startLiveQuotes,
  cancelHistoricalQuery,
  closeHistoricalProvider,
  historicalProviderStatusText,
  historyActiveRequest,
  historyQueryCoverage,
  historyQueryError,
  historyQuerySource,
  historyQueryState,
  historyRangeFrom,
  historyRangeTo,
  historyTickRows,
  klineSideTickNote,
  openHistoricalProvider,
  refreshHistoricalProviderStatus,
  setHistoryRangeFrom,
  setHistoryRangeTo,
  setWorkspace,
  moveSelectedToHover,
  klineWindowEnd,
  panChart,
  panChartByBars,
  beginKlinePan,
  endKlinePan,
  panKlineByGrab,
  showRecentBars,
  setKlinePlotWidth,
  removeSelectedDrawing,
  setChartHover,
  setChartOverlay,
  setChartStudy,
  setDrawColor,
  setDrawNote,
  setDrawPrice,
  setDrawTool,
  setHistoryPeriod,
  visibleIndicators,
  zoomChart,
  type DrawTool,
  stepContract,
} from "../store";

const periods = [
  "分时",
  "Tick",
  "5秒",
  "10秒",
  "15秒",
  "30秒",
  "1分钟",
  "3分钟",
  "5分钟",
  "10分钟",
  "15分钟",
  "30分钟",
  "60分钟",
  "2小时",
  "3小时",
  "4小时",
  "日线",
  "周线",
  "月线",
];
const axisWidth = signal(0);
const CHART_PAD_LEFT = 80;
/** Sub panes share the main chart's x range. Axis labels sit inside CHART_PAD_LEFT. */
const CHART_AXIS = 0;
const CHART_PAD_RIGHT = 36;
/** The title row sits above the main pane's top border. */
const MAIN_TITLE_H = 18;
const SUB_TITLE_H = 18;
const DATE_AXIS_H = 24;
const chartRoot = signal({ width: 0, height: 0 });
const paneResize = signal<{ index: number; startY: number | null; startHeight: number } | null>(null);
const chartHoverY = signal<number | null>(null);
const chartHoverPrice = signal<number | null>(null);
function subPaneHeight(index: number) {
  return klineSubPaneHeights()[index] ?? (index === 0 ? 168 : 188);
}

function beginPaneResize(index: number, y: number) {
  paneResize.set({ index, startY: y, startHeight: subPaneHeight(index) });
}

function movePaneResize(y: number) {
  const drag = paneResize();
  if (!drag || drag.startY == null) return;
  const next = Math.min(SUB_PANE_MAX, Math.max(SUB_PANE_MIN, Math.round(drag.startHeight - (y - drag.startY))));
  const heights = [...klineSubPaneHeights()];
  while (heights.length <= drag.index) heights.push(subPaneHeight(heights.length));
  heights[drag.index] = next;
  klineSubPaneHeights.set(heights);
}

function stopPaneResize() {
  const drag = paneResize();
  if (!drag) return;
  paneResize.set(null);
  if (subPaneHeight(drag.index) === drag.startHeight) return;
  void Core.saveSubPaneHeights(JSON.stringify(klineSubPaneHeights())).catch((error) => setNotice(String(error)));
}

export async function restoreSubPaneHeights() {
  try {
    const heights = parseSubPaneHeights(await Core.loadSubPaneHeights());
    if (heights) klineSubPaneHeights.set(heights);
  } catch (error) {
    setNotice(String(error));
  }
}
const chartPage = klineChartPage;
export { klineChartPage, klineChartToolsOpen, showKlineWarningList };
export const klineMoreOpen = signal(false);
const studyMenu = signal<{ pane: "main" | number } | null>(null);
/** The strip over the active sub pane: the usual indicators, then the user's own. */
const paneShortcuts = () => ["MACD", "MV", "CJL", "CCL", ...userStudies(0).slice(0, 6)];
const panDrag = signal<{ screenX: number; startY: number; scale: number; moved: boolean; vertical: boolean } | null>(null);
const axisDrag = signal<{ startY: number; startScale: number } | null>(null);
/** The candles are being dragged: the grabbing hand replaces the pointer. */
const panning = computed(() => panDrag()?.moved === true);
const handAt = signal({ x: 0, y: 0 });
let pointerAt = { x: 0, y: 0 };
let panMoved = false;
let panTimer: ReturnType<typeof setInterval> | null = null;
const chartTabs = ["分时图", "K线图", "资讯链", "F10资料"] as const;
function quoteChange(last: string, previous: string): string {
  const lastValue = Number(last);
  const previousValue = Number(previous);
  if (!last || !previous || !Number.isFinite(lastValue) || !Number.isFinite(previousValue)) return "";
  if (lastValue <= 0 || previousValue <= 0) return "";
  const change = lastValue - previousValue;
  return Number.isInteger(change) ? String(change) : change.toFixed(4).replace(/0+$/, "").replace(/\.$/, "");
}

function quoteChangePct(change: string, previous: string): string {
  const changeValue = Number(change);
  const previousValue = Number(previous);
  if (!change || !Number.isFinite(changeValue) || !Number.isFinite(previousValue) || previousValue <= 0) return "";
  return `${((changeValue / previousValue) * 100).toFixed(2)}%`;
}

function sideVolumePair(outer: string, inner: string): { outer: number; inner: number } | null {
  if (!outer || !inner) return null;
  const outerValue = Number(outer);
  const innerValue = Number(inner);
  if (!Number.isFinite(outerValue) || !Number.isFinite(innerValue)) return null;
  return { outer: outerValue, inner: innerValue };
}

function quotePanelValue(field: string): string {
  liveQuoteTick();
  const symbol = klineSymbol();
  if (!symbol) return "—";
  try {
    const row = Core.lookupContract(symbol);
    const base = changeBase(row);
    const change = quoteChange(row.last, base);
    const volumes = sideVolumePair(row.outerVolume, row.innerVolume);
    const volumeSum = volumes ? volumes.outer + volumes.inner : 0;
    const values: Record<string, string> = {
      最新: quotePriceText(row.last),
      涨跌: change && quoteChangePct(change, base) ? `${Number(change).toFixed(quoteDecimals())}/${quoteChangePct(change, base).replace(/^-/, "")}` : "----",
      涨幅: quoteChangePct(change, base),
      现手: row.deltaVolume || "----",
      总量: row.volume,
      持仓: row.openInterest,
      日增: row.todayDeltaOpi,
      外盘: !volumes ? "" : volumeSum > 0 ? volumes.outer.toFixed(0) : "-----",
      内盘: !volumes ? "" : volumeSum > 0 ? volumes.inner.toFixed(0) : "-----",
      外盘比例: !volumes ? "" : volumeSum > 0 ? `${((volumes.outer / volumeSum) * 100).toFixed(1)}%` : "-----",
      内盘比例: !volumes ? "" : volumeSum > 0 ? `${((volumes.inner / volumeSum) * 100).toFixed(1)}%` : "-----",
      开盘: quotePriceText(row.open),
      最高: quotePriceText(row.high),
      最低: quotePriceText(row.low),
      均价: quotePriceText(row.average),
      结算: quotePriceText(row.settlement),
      昨结: quotePriceText(row.previousSettlement),
      昨收: quotePriceText(row.previousClose),
      涨停: quotePriceText(row.riseLimit),
      跌停: quotePriceText(row.fallLimit),
    };
    return values[field] || "—";
  } catch {
    return "—";
  }
}

function ChartSideTabs() {
  return (
    <View class={`${language() === "zh-CN" ? "w-7" : "w-16"} shrink-0 bg-sidebar`}>
      {chartTabs.map((tab) => (
        <View
          class={`${language() === "zh-CN" ? "w-7" : "w-16"} items-center gap-1 py-4 ${chartPage() === tab ? "bg-accent" : "bg-sidebar hover:bg-muted active:bg-accent"}`}
          accessibilityLabel={tab}
          onPress={() => {
            chartPage.set(tab);
            if (tab === "分时图" || tab === "K线图") {
              setHistoryPeriod(tab === "分时图" ? "分时" : "日线");
              void loadLocalHistory();
            }
          }}
        >
          {(language() === "zh-CN" ? tab.split("") : [tr(tab)]).map((char) => (
            <Text class={`text-sm ${chartPage() === tab ? "text-accent-foreground" : "text-sidebar-foreground"}`} style={{ lineHeight: 20 }}>{char}</Text>
          ))}
        </View>
      ))}
    </View>
  );
}

function quoteDecimals(): number {
  const digits = Number(quoteLookup()?.decimal);
  return Number.isFinite(digits) && digits >= 0 ? digits : 1;
}

function quotePriceText(value: string | undefined): string {
  const number = Number(value);
  if (!value || !Number.isFinite(number) || number <= 0) return "----";
  return number.toFixed(quoteDecimals());
}

function quoteCountText(value: string | undefined): string {
  const number = Number(value);
  if (!value || !Number.isFinite(number) || number === 0) return "----";
  return value;
}

function quoteTick(): number {
  const tick = Number(quoteLookup()?.minPrice);
  return Number.isFinite(tick) && tick > 0 ? tick : 1;
}

function drawnPrice(price: number): number {
  const tick = Number(quoteLookup()?.minPrice);
  return snapPrice(price, Number.isFinite(tick) ? tick : 0, quoteDecimals());
}

function limitRatio(symbol: string): number | null {
  const code = symbol.replace(/[0-9]/g, "").toLowerCase();
  if (code === "j" || code === "jm") return 0.08;
  return null;
}

function limitPrice(side: "up" | "down"): string {
  const live = quotePanelValue(side === "up" ? "涨停" : "跌停");
  if (live && live !== "----" && live !== "—") return live;
  const symbol = klineSymbol();
  const ratio = symbol ? limitRatio(symbol) : null;
  const previous = Number(quoteLookup()?.previousSettlement);
  const tick = quoteTick();
  if (ratio == null || !Number.isFinite(previous) || previous <= 0) return "----";
  const raw = previous * (side === "up" ? 1 + ratio : 1 - ratio);
  const steps = raw / tick;
  const rounded = side === "up" ? Math.floor(steps + 1e-8) : Math.ceil(steps - 1e-8);
  return (rounded * tick).toFixed(quoteDecimals());
}

function priceTone(value: string): string {
  const price = Number(value);
  const base = Number(changeBase(quoteLookup()));
  if (!Number.isFinite(price) || !Number.isFinite(base) || base <= 0) return "text-[#f0f0f0]";
  if (price > base) return "text-up";
  if (price < base) return "text-down";
  return "text-[#f0f0f0]";
}

function speedRiseText(): string {
  const raw = quoteLookup()?.speed;
  if (raw == null || raw === "") return "----";
  const speed = Number(raw);
  if (!Number.isFinite(speed)) return "----";
  return `${(speed * 100).toFixed(2)}%`;
}

function panelValueClass(field: string): string {
  if (field === "涨停") return "text-up";
  if (field === "跌停") return "text-down";
  if (["昨收", "昨结", "杠杆"].includes(field)) return "text-[#f0f0f0]";
  if (field === "速涨") {
    const speed = Number(speedRiseText().replace("%", ""));
    if (speed > 0) return "text-up";
    if (speed < 0) return "text-down";
    return "text-[#f0f0f0]";
  }
  if (["现手", "总量", "持仓", "日增", "外盘", "内盘", "比例"].includes(field)) return "text-[#d8d800]";
  if (field === "涨跌" || field === "涨幅") {
    const change = Number(quoteChange(quoteLookup()?.last || "", changeBase(quoteLookup())));
    if (change > 0) return "text-up";
    if (change < 0) return "text-down";
    return "text-[#f0f0f0]";
  }
  if (["最新", "开盘", "最高", "最低", "均价", "结算", "结算价"].includes(field)) {
    return priceTone(quotePanelValue(field === "结算价" ? "结算" : field));
  }
  return "text-[#d8d800]";
}

function quoteLookup() {
  liveQuoteTick();
  const symbol = klineSymbol();
  if (!symbol) return null;
  try {
    return Core.lookupContract(symbol);
  } catch {
    return null;
  }
}

function displayCode(): string {
  return contractCode(quoteLookup(), klineSymbol() || "");
}

const quotePanelTabs = ["明细", "分价", "分笔", "统计"] as const;
const quotePanelTab = signal<(typeof quotePanelTabs)[number]>("分笔");
const quotePanelTrades = signal<SessionTrade[]>([]);
const quotePanelSessionTicks = signal<LiveTickDto[]>([]);
const quotePanelTickSymbol = signal("");
const quotePanelSessionBusy = signal(false);
const quotePanelSessionAt = signal(0);
const quoteOnlyBigOrders = signal(false);

type QuoteStats = {
  bigOuter: number;
  bigInner: number;
  smallOuter: number;
  smallInner: number;
  outerAvg: number;
  innerAvg: number;
  duoHuan: number;
  kongHuan: number;
  shuangKai: number;
  shuangPing: number;
  duoKai: number;
  kongKai: number;
  kongPing: number;
  duoPing: number;
  /** Volume beyond the open-interest change, by class. */
  turnover: Record<string, number>;
  total: number;
};

function loadQuotePanelTicks() {
  const symbol = klineSymbol();
  if (!symbol) {
    quotePanelTrades.set([]);
    quotePanelSessionTicks.set([]);
    quotePanelTickSymbol.set("");
    return;
  }
  const fresh = quotePanelTickSymbol() !== symbol;
  if (!fresh && (quotePanelSessionBusy() || Date.now() - quotePanelSessionAt() < 4000)) return;
  if (fresh) {
    quotePanelTickSymbol.set(symbol);
    quotePanelSessionTicks.set([]);
    quotePanelTrades.set([]);
  }
  quotePanelSessionBusy.set(true);
  quotePanelSessionAt.set(Date.now());
  startLiveQuotes(chartLiveSymbols(symbol));
  const request = fresh || quotePanelSessionTicks().length === 0
    ? Core.marketRequestSessionTicks(symbol)
    : Core.marketRequestLiveTicks(symbol);
  void request
    .then((live) => {
      if (klineSymbol() !== symbol) return;
      const merged = fresh ? live : mergeSessionTicks(quotePanelSessionTicks(), live);
      quotePanelSessionTicks.set(merged);
      quotePanelTrades.set(sessionTrades(merged, quotePreviousInterest()));
      fillTickAnalysis(tickAnalysisSource());
    })
    .catch(() => {
      if (fresh) {
        quotePanelTrades.set([]);
        quotePanelSessionTicks.set([]);
      }
    })
    .finally(() => {
      quotePanelSessionBusy.set(false);
    });
}

function tickAnalysisSource() {
  return {
    name: quoteLookup()?.name || klineSymbol().toUpperCase(),
    decimals: quoteDecimals(),
    settlement: Number(changeBase(quoteLookup())) || 0,
    trades: quotePanelTrades(),
  };
}

function quotePreviousInterest(): number | null {
  const row = quoteLookup();
  const interest = Number.parseFloat(row?.openInterest ?? "");
  const change = Number.parseFloat(row?.todayDeltaOpi ?? "");
  if (!(interest > 0) || !Number.isFinite(change)) return null;
  return interest - change;
}

function quotePanelStats(onlyBig: boolean): QuoteStats | null {
  const trades = quotePanelTrades();
  if (trades.length === 0) return null;
  const totalVolume = trades.reduce((sum, trade) => sum + trade.volume, 0);
  if (!(totalVolume > 0)) return null;
  const bigLimit = (totalVolume / trades.length) * 5;
  // The opening trade has no class until the previous open interest is known.
  const classified = trades.filter((trade) => trade.kind !== "");
  const used = onlyBig ? classified.filter((trade) => trade.volume >= bigLimit) : classified;
  const stats: QuoteStats = {
    bigOuter: 0,
    bigInner: 0,
    smallOuter: 0,
    smallInner: 0,
    outerAvg: Number.NaN,
    innerAvg: Number.NaN,
    duoHuan: 0,
    kongHuan: 0,
    shuangKai: 0,
    shuangPing: 0,
    duoKai: 0,
    kongKai: 0,
    kongPing: 0,
    duoPing: 0,
    turnover: {},
    total: 0,
  };
  let outerAmount = 0;
  let innerAmount = 0;
  let outerVolume = 0;
  let innerVolume = 0;
  for (const trade of trades) {
    const big = trade.volume >= bigLimit;
    if (trade.flag === 0) {
      if (big) stats.bigOuter += trade.volume;
      else stats.smallOuter += trade.volume;
    } else if (trade.flag === 1) {
      if (big) stats.bigInner += trade.volume;
      else stats.smallInner += trade.volume;
    }
  }
  for (const trade of trades) {
    if (trade.flag === 0) {
      outerVolume += trade.volume;
      outerAmount += trade.volume * trade.price;
    } else if (trade.flag === 1) {
      innerVolume += trade.volume;
      innerAmount += trade.volume * trade.price;
    }
  }
  for (const trade of used) {
    stats.total += trade.volume;
    const kind = trade.kind;
    stats.turnover[kind] = (stats.turnover[kind] ?? 0) + Math.max(0, trade.volume - Math.abs(trade.openInterestDelta));
    if (kind === "多换") stats.duoHuan += trade.volume;
    else if (kind === "空换") stats.kongHuan += trade.volume;
    else if (kind === "双开") stats.shuangKai += trade.volume;
    else if (kind === "双平") stats.shuangPing += trade.volume;
    else if (kind === "多开") stats.duoKai += trade.volume;
    else if (kind === "空开") stats.kongKai += trade.volume;
    else if (kind === "空平") stats.kongPing += trade.volume;
    else if (kind === "多平") stats.duoPing += trade.volume;
  }
  stats.outerAvg = outerVolume > 0 ? Math.trunc(outerAmount / outerVolume) : Number.NaN;
  stats.innerAvg = innerVolume > 0 ? Math.trunc(innerAmount / innerVolume) : Number.NaN;
  return stats;
}

function quotePct(part: number, total: number) {
  if (!(total > 0) || !Number.isFinite(part)) return "----";
  return `${((part / total) * 100).toFixed(1)}%`;
}

function quoteAvgText(value: number) {
  return Number.isFinite(value) && value > 0 ? String(value) : "----";
}

/** Trades are behind the quote, or have not arrived yet. */
function quotePanelNeedsTicks(): boolean {
  const ticks = quotePanelSessionTicks();
  const last = ticks[ticks.length - 1];
  if (!last || quotePanelTickSymbol() !== klineSymbol()) return true;
  return Number.parseFloat(quoteLookup()?.volume ?? "") > Number(last.volume);
}

function QuoteSidePanel() {
  const current = quoteLookup;
  effect(() => {
    liveQuoteTick();
    klineSymbol();
    void Promise.resolve().then(() => {
      if (quotePanelNeedsTicks()) loadQuotePanelTicks();
    });
  });
  const pair = (left: string, leftValue: string, right: string, rightValue: string) => (
    <View class="flex-row py-0.5">
      <View class="flex-1 flex-row justify-between pr-2">
        <Text class="text-xs text-[#f0f0f0]">{left === "外盘" && language() === "en" ? "Buy Vol." : left}</Text>
        <Text class={`text-xs ${panelValueClass(left)}`}>{leftValue || "----"}</Text>
      </View>
      <View class="flex-1 flex-row justify-between">
        <Text class="text-xs text-[#f0f0f0]">{right}</Text>
        <Text class={`text-xs ${panelValueClass(right)}`}>{rightValue || "----"}</Text>
      </View>
    </View>
  );
  const book = (label: string, price: string | undefined, volume: string | undefined, bar?: { ratio: number; color: string }) => (
    <View class="flex-row items-center py-0.5">
      <Text class="w-10 text-xs text-[#f0f0f0]">{label}</Text>
      <Text class={`flex-1 text-sm ${quotePriceText(price) === "----" ? "text-[#f0f0f0]" : priceTone(quotePriceText(price))}`}>{quotePriceText(price)}</Text>
      <Text class="w-10 text-right text-xs text-[#d8d800]">{quoteCountText(volume)}</Text>
      {bar ? (
        <View class="ml-1 w-10 items-end">
          <View class="h-2" style={{ width: Math.trunc(bar.ratio * 40), backgroundColor: bar.color }} />
        </View>
      ) : (
        <View class="ml-1 w-10" />
      )}
    </View>
  );
  const green = "#00e000";
  const red = "#ff3c3c";
  const count = (value: string | undefined) => {
    const number = Number(value);
    return Number.isFinite(number) && number > 0 ? number : 0;
  };
  const totalRatio = (value: string | undefined) =>
    count(value) / Math.max(count(current()?.totalBidVolume), count(current()?.totalAskVolume), 1);
  const depth = computed(() => {
    liveQuoteTick();
    const symbol = klineSymbol();
    if (!symbol) return [];
    try {
      return Core.depthRows(symbol);
    } catch {
      return [];
    }
  });
  // All ten levels share one scale, also while only the first is shown.
  const depthPeak = computed(() => depth().reduce((peak, level) => Math.max(peak, count(level.volume)), 1));
  const shownLevels = (side: string) =>
    depth().filter((level) => level.side === side && (quotePanelTab() === "明细" || level.level === 1));
  const depthRow = (level: { side: string; level: number; price: string; volume: string }) => {
    const label = level.level === 1 && quotePanelTab() !== "明细"
      ? (level.side === "卖" ? "卖出" : "买入")
      : `${level.side}${"一二三四五"[level.level - 1] ?? ""}`;
    return book(label, level.price, level.volume, {
      ratio: count(level.volume) / depthPeak(),
      color: level.side === "卖" ? green : red,
    });
  };
  const divider = () => <View class="h-px bg-[#802020]" />;
  return (
    <View class="w-80 shrink-0 border-l border-[#402020] bg-background">
      <View class="border border-[#c04040] px-1 pb-1">
        <View class="flex-row items-center py-1">
          {current()?.delayed ? <DelayBadge /> : null}
          {current()?.isMainContract ? <Text class="mr-0.5 text-xs text-[#ff3030]">M</Text> : null}
          <Text class="text-base text-[#d8d800]">{`${current()?.name || "未选择合约"}  ${displayCode()}`}</Text>
        </View>
        {shownLevels("卖").map(depthRow)}
        {quotePanelTab() === "明细" ? divider() : null}
        {shownLevels("买").map(depthRow)}
        {quotePanelTab() === "明细" ? divider() : null}
        {quotePanelTab() === "明细" ? book("总卖", current()?.totalAskPrice, current()?.totalAskVolume, {
          ratio: totalRatio(current()?.totalAskVolume),
          color: green,
        }) : null}
        {quotePanelTab() === "明细" ? book("总买", current()?.totalBidPrice, current()?.totalBidVolume, {
          ratio: totalRatio(current()?.totalBidVolume),
          color: red,
        }) : null}
        {quotePanelTab() === "分价" ? null : (
          <View>
        {divider()}
        {pair("最新", quotePanelValue("最新"), "涨跌", quotePanelValue("涨跌"))}
        {pair("现手", quotePanelValue("现手"), "速涨", speedRiseText())}
        {pair("总量", quotePanelValue("总量"), "开盘", quotePanelValue("开盘"))}
        {pair("持仓", quotePanelValue("持仓"), "最高", quotePanelValue("最高"))}
        {pair("日增", quotePanelValue("日增"), "最低", quotePanelValue("最低"))}
        {pair("外盘", quotePanelValue("外盘"), "结算价", quotePanelValue("结算"))}
        {pair("比例", quotePanelValue("外盘比例"), "昨收", quotePanelValue("昨收"))}
        {pair("内盘", quotePanelValue("内盘"), "昨结", quotePanelValue("昨结"))}
        {pair("比例", quotePanelValue("内盘比例"), "涨停", limitPrice("up"))}
        {pair("杠杆", "----", "跌停", limitPrice("down"))}
          </View>
        )}
      </View>
      <View class="min-h-0 flex-1 px-1">
        {quotePanelTab() === "明细" ? <QuoteTradeList /> : null}
        {quotePanelTab() === "分价" ? <QuotePriceChart /> : null}
        {quotePanelTab() === "分笔" ? <QuoteStatsBlock /> : null}
      </View>
      <View class="h-6 shrink-0 flex-row items-center border-t border-[#402020]">
        {quotePanelTabs.map((tab) => (
          <View
            class="h-full flex-1 items-center justify-center hover:bg-[#202020] active:bg-[#3a3a3a]"
            accessibilityLabel={tab}
            onPress={() => {
              // 统计 opens the trade analysis window and leaves the page as it is.
              if (tab === "统计") openTickAnalysis(tickAnalysisSource());
              else quotePanelTab.set(tab);
            }}
          >
            <Text class={`text-xs ${quotePanelTab() === tab ? "text-[#d8d800]" : "text-[#c8c8c8]"}`}>{tab}</Text>
          </View>
        ))}
      </View>
    </View>
  );
}

const PRICE_LABEL_WIDTH = 48;
const PRICE_CHART_PAD = 8;

function QuotePriceChart() {
  const box = signal({ width: 0, height: 0 });
  // A press starts following the pointer; another press or leaving the chart stops it.
  const picked = signal<number | null>(null);
  const levels = computed(() => priceLevels(quotePanelTrades()));
  const scale = computed(() => {
    const rows = levels();
    // The axis spans the day's high and low, which can lie outside the received trades.
    const dayHigh = Number(quoteLookup()?.high);
    const dayLow = Number(quoteLookup()?.low);
    const high = Math.max(rows[0]?.price ?? 0, dayHigh > 0 ? dayHigh : 0);
    const low = Math.min(rows[rows.length - 1]?.price ?? high, dayLow > 0 ? dayLow : high);
    // Currencies trade finer than the listed price step.
    const gaps = rows.slice(1).map((row, index) => rows[index].price - row.price);
    const tick = Math.max(10 ** -(quoteDecimals() + 1), Math.min(quoteTick(), ...gaps));
    const count = Math.round((high - low) / tick);
    const usable = Math.max(0, box().height - PRICE_CHART_PAD * 2);
    return { high, tick, count, rowHeight: count > 0 ? usable / count : 0 };
  });
  const topOf = (price: number) =>
    PRICE_CHART_PAD + Math.round((scale().high - price) / scale().tick) * scale().rowHeight;
  const priceAt = (y: number) => {
    const { high, tick, count, rowHeight } = scale();
    const row = rowHeight > 0 ? Math.round((y - PRICE_CHART_PAD) / rowHeight) : 0;
    return high - Math.min(count, Math.max(0, row)) * tick;
  };
  const labels = () => {
    const { high, tick, count } = scale();
    // Labels stand on whole listed steps, or rounding would space them unevenly.
    const whole = Math.max(1, Math.round(quoteTick() / tick));
    const step = priceLabelStep(Math.floor(count / whole)) * whole;
    return Array.from({ length: Math.floor(count / step) + 1 }, (_, index) => high - index * step * tick);
  };
  const plotWidth = () => Math.max(0, box().width - PRICE_LABEL_WIDTH);
  const peak = computed(() => levels().reduce((most, level) => Math.max(most, level.volume), 1));
  const barWidth = (volume: number) => (volume / peak()) * plotWidth() * 0.9;
  const last = () => Number(quoteLookup()?.last);
  const shownPrice = () => picked() ?? last();
  const shown = computed(() => {
    const price = shownPrice();
    return levels().find((level) => Math.abs(level.price - price) < scale().tick / 2);
  });
  // Every trade changes the bars, so they are drawn and not built as views.
  const paintLevels = (cx: CanvasRenderingContext2D, size: CanvasSize) => {
    if (levels().length === 0) return;
    const px = 1 / (pixelRatio() || 1);
    const rowOf = (price: number) => Math.round(topOf(price) / px) * px;
    const thick = Math.max(px, Math.min(1, scale().rowHeight));
    cx.fillStyle = "#a02020";
    cx.fillRect(PRICE_LABEL_WIDTH, 0, px, size.height);
    for (const price of labels()) paintText(cx, price.toFixed(quoteDecimals()), 1, topOf(price), "#c02020", "left");
    for (const level of levels()) {
      const y = rowOf(level.price);
      const sold = barWidth(level.sell.volume);
      cx.fillStyle = "#00a000";
      cx.fillRect(PRICE_LABEL_WIDTH + 1, y, sold, thick);
      cx.fillStyle = "#e03030";
      cx.fillRect(PRICE_LABEL_WIDTH + 1 + sold, y, barWidth(level.volume - level.sell.volume), thick);
    }
    if (picked() != null) {
      cx.fillStyle = "#f0f0f0";
      cx.fillRect(PRICE_LABEL_WIDTH + 1, rowOf(picked() ?? 0), size.width, px);
    }
    if (last() > 0) {
      cx.fillStyle = "#d8d800";
      cx.fillRect(size.width - 14, rowOf(last()), 14, 1);
    }
  };
  const side = (label: string, value: () => { volume: number; count: number } | undefined, tone: string) => (
    <View class="flex-row items-center py-0.5">
      <Text class="text-xs text-[#f0f0f0]" style={{ width: 60 }}>{label}</Text>
      <Text class={`flex-1 text-xs ${tone}`}>
        {`${value()?.volume ?? 0} / ${(((value()?.volume ?? 0) / Math.max(1, shown()?.volume ?? 0)) * 100).toFixed(2)}%`}
      </Text>
      <Text class="text-right text-xs text-[#d8d800]" style={{ width: 56 }}>{`${value()?.count ?? 0}笔`}</Text>
    </View>
  );
  return (
    <View class="min-h-0 flex-1">
      <View
        class="relative min-h-0 flex-1 overflow-hidden"
        accessibilityLabel="分价图"
        onLayout={(event) => box.set({ width: event.bounds.size.width, height: event.bounds.size.height })}
        onPressDown={(event) => picked.set(picked() == null ? priceAt(event.position.y) : null)}
        onMouseMove={(event) => {
          if (picked() != null) picked.set(priceAt(event.position.y));
        }}
        onMouseLeave={() => picked.set(null)}
      >
        <Canvas class="absolute inset-0" style={{ pointerEvents: "none" }} draw={(cx, size) => paintLevels(cx, size)} />
        <If when={levels().length === 0}>
          <Text class="px-1 py-1 text-xs text-[#808080]">暂无分价</Text>
        </If>
      </View>
      <View class="shrink-0 border-t border-[#a02020] py-0.5" accessibilityLabel="分价明细">
        <View class="flex-row items-center py-0.5">
          <Text class="text-xs text-[#f0f0f0]" style={{ width: 60 }}>价格</Text>
          <Text class={`text-xs ${priceTone(String(shownPrice()))}`} style={{ width: 72 }}>{quotePriceText(String(shownPrice()))}</Text>
          <Text class="flex-1 text-xs text-[#f0f0f0]">手数</Text>
          <Text class="text-right text-xs text-[#d8d800]" style={{ width: 56 }}>{String(shown()?.volume ?? 0)}</Text>
        </View>
        {side("多方成交", () => shown()?.buy, "text-up")}
        {side("空方成交", () => shown()?.sell, "text-down")}
      </View>
    </View>
  );
}

function QuoteTradeList() {
  const cell = (width: number) => ({ width });
  return (
    <View class="min-h-0 flex-1">
      <View class="flex-row py-0.5">
        <Text class="text-xs text-[#909090]" style={cell(64)}>时间</Text>
        <Text class="flex-1 text-right text-xs text-[#909090]">价位</Text>
        <Text class="text-right text-xs text-[#909090]" style={cell(48)}>现手</Text>
        <Text class="text-right text-xs text-[#909090]" style={cell(48)}>增仓</Text>
        <Text class="text-right text-xs text-[#909090]" style={cell(40)}>开平</Text>
      </View>
      <If when={quotePanelTrades().length === 0}>
        <Text class="px-1 py-1 text-xs text-[#808080]">暂无成交明细</Text>
      </If>
      <If when={quotePanelTrades().length > 0}>
        <List
          class="min-h-0 flex-1"
          accessibilityLabel="成交明细"
          each={quotePanelTrades()}
          estimatedItemSize={20}
          initialScrollAtEnd
          maintainVisibleContentPosition={{ autoscrollToBottomThreshold: 20 }}
        >
          {(trade) => (
            <View class="h-5 w-full flex-row items-center">
              <Text class="text-xs text-[#909090]" style={cell(64)}>{tradeClock(trade().timeUnix)}</Text>
              <Text class={`flex-1 text-right text-xs ${priceTone(trade().price.toFixed(quoteDecimals()))}`}>{trade().price.toFixed(quoteDecimals())}</Text>
              <Text class={`text-right text-xs ${trade().flag === 0 ? "text-up" : "text-down"}`} style={cell(48)}>{String(trade().volume)}</Text>
              <Text class="text-right text-xs text-[#d8d800]" style={cell(48)}>{trade().kind ? String(trade().openInterestDelta) : "----"}</Text>
              <Text class="text-right text-xs text-[#d8d800]" style={cell(40)}>{trade().kind || "----"}</Text>
            </View>
          )}
        </List>
      </If>
    </View>
  );
}

function QuoteStatsBlock() {
  // The body runs once, so the figures are read through accessors.
  const full = computed(() => quotePanelStats(false));
  const stats = computed(() => quotePanelStats(quoteOnlyBigOrders()));
  const sessionTotal = () => {
    const all = full();
    return all ? all.bigOuter + all.bigInner + all.smallOuter + all.smallInner : 0;
  };
  const share = (part: number) => {
    const all = full();
    const peak = all ? Math.max(all.bigOuter + all.smallOuter, all.bigInner + all.smallInner) : 0;
    return peak > 0 ? Math.max(0.02, part / peak) : 0;
  };
  const line = (left: string, label: string, right: string, leftPart: number, rightPart: number) => (
    <View class="flex-row items-center py-0.5">
      <Text class="text-xs text-[#ffff00]" style={{ width: 48 }}>{left}</Text>
      <View class="mx-1 h-2 flex-1 flex-row justify-end">
        <View class="h-2 bg-[#ff3c3c]" style={{ width: `${Math.round(share(leftPart) * 100)}%` }} />
      </View>
      <Text class="text-center text-xs text-[#f0f0f0]" style={{ width: language() === "zh-CN" ? 36 : 44 }}>{label}</Text>
      <View class="mx-1 h-2 flex-1 flex-row">
        <View class="h-2 bg-[#00e000]" style={{ width: `${Math.round(share(rightPart) * 100)}%` }} />
      </View>
      <Text class="text-right text-xs text-[#ffff00]" style={{ width: 48 }}>{right}</Text>
    </View>
  );
  // 只统计大单 keeps the whole session as the base; only the class volumes shrink.
  const usedTotal = () => full()?.total ?? 0;
  // The widest side fills 57.6 units and the other bars scale with it.
  const barPeak = () => {
    const used = stats();
    if (!used) return 0;
    return Math.max(
      used.duoHuan,
      used.kongHuan,
      used.shuangKai,
      used.shuangPing,
      used.duoKai + (used.turnover["多开"] ?? 0),
      used.kongKai + (used.turnover["空开"] ?? 0),
      used.kongPing + (used.turnover["空平"] ?? 0),
      used.duoPing + (used.turnover["多平"] ?? 0),
    );
  };
  const barWidth = (part: number) => (part > 0 && barPeak() > 0 ? Math.max(1, Math.round((part / barPeak()) * 57.6)) : 0);
  const barSide = (side: "left" | "right", bars: { color: string; part: number }[]) => (
    <View class={`h-2 flex-1 flex-row overflow-hidden ${side === "left" ? "justify-end" : "justify-start"}`} style={{ gap: 1 }}>
      {bars.filter((bar) => bar.part > 0).map((bar) => (
        <View class="h-2 shrink-0" style={{ width: barWidth(bar.part), backgroundColor: bar.color }} />
      ))}
    </View>
  );
  const pair = (
    leftLabel: string,
    leftValue: string,
    rightValue: string,
    rightLabel: string,
    leftBars: { color: string; part: number }[],
    rightBars: { color: string; part: number }[],
  ) => (
    <View class="flex-row items-center py-0.5">
      <Text class="text-xs text-[#f0f0f0]" style={{ width: language() === "zh-CN" ? 32 : 76 }}>{leftLabel}</Text>
      <Text class="text-xs text-[#ffff00]" style={{ width: 44 }}>{leftValue}</Text>
      <View class="h-2 flex-1 flex-row" style={{ gap: 1 }}>
        {barSide("left", leftBars)}
        {barSide("right", rightBars)}
      </View>
      <Text class="text-right text-xs text-[#ffff00]" style={{ width: 44 }}>{rightValue}</Text>
      <Text class="text-right text-xs text-[#f0f0f0]" style={{ width: language() === "zh-CN" ? 32 : 76 }}>{rightLabel}</Text>
    </View>
  );
  const red = "#ff3c3c";
  const green = "#00e000";
  const yellow = "#e0e010";
  const turnover = (kind: string) => stats()?.turnover[kind] ?? 0;
  return (
    <View class="px-1 py-1">
      {line(quotePct(full()?.bigOuter ?? Number.NaN, sessionTotal()), "大单", quotePct(full()?.bigInner ?? Number.NaN, sessionTotal()), full()?.bigOuter ?? 0, full()?.bigInner ?? 0)}
      {line(quotePct(full()?.smallOuter ?? Number.NaN, sessionTotal()), "散单", quotePct(full()?.smallInner ?? Number.NaN, sessionTotal()), full()?.smallOuter ?? 0, full()?.smallInner ?? 0)}
      {line(
        quotePct((full()?.bigOuter ?? 0) + (full()?.smallOuter ?? 0), sessionTotal()),
        "合计",
        quotePct((full()?.bigInner ?? 0) + (full()?.smallInner ?? 0), sessionTotal()),
        (full()?.bigOuter ?? 0) + (full()?.smallOuter ?? 0),
        (full()?.bigInner ?? 0) + (full()?.smallInner ?? 0),
      )}
      <View class="flex-row items-center py-0.5">
        <Text class="text-xs text-[#f0f0f0]" style={{ width: language() === "zh-CN" ? 64 : 84 }}>多方均价</Text>
        <Text class="text-xs text-[#d8d800]" style={{ width: 56 }}>{quoteAvgText(stats()?.outerAvg ?? Number.NaN)}</Text>
        <View class="flex-1" />
        <Text class="text-right text-xs text-[#d8d800]" style={{ width: 56 }}>{quoteAvgText(stats()?.innerAvg ?? Number.NaN)}</Text>
        <Text class="text-right text-xs text-[#f0f0f0]" style={{ width: language() === "zh-CN" ? 64 : 84 }}>空方均价</Text>
      </View>
      <View class="my-1 h-px bg-[#802020]" />
      {pair("多换", quotePct(stats()?.duoHuan ?? Number.NaN, usedTotal()), quotePct(stats()?.kongHuan ?? Number.NaN, usedTotal()), "空换",
        [{ color: red, part: stats()?.duoHuan ?? 0 }],
        [{ color: green, part: stats()?.kongHuan ?? 0 }])}
      {pair("双开", quotePct(stats()?.shuangKai ?? Number.NaN, usedTotal()), quotePct(stats()?.shuangPing ?? Number.NaN, usedTotal()), "双平",
        [{ color: yellow, part: stats()?.shuangKai ?? 0 }],
        [{ color: yellow, part: stats()?.shuangPing ?? 0 }])}
      {pair("多开", quotePct(stats()?.duoKai ?? Number.NaN, usedTotal()), quotePct(stats()?.kongKai ?? Number.NaN, usedTotal()), "空开",
        [{ color: yellow, part: turnover("多开") }, { color: red, part: stats()?.duoKai ?? 0 }],
        [{ color: green, part: stats()?.kongKai ?? 0 }, { color: yellow, part: turnover("空开") }])}
      {pair("空平", quotePct(stats()?.kongPing ?? Number.NaN, usedTotal()), quotePct(stats()?.duoPing ?? Number.NaN, usedTotal()), "多平",
        [{ color: yellow, part: turnover("空平") }, { color: red, part: stats()?.kongPing ?? 0 }],
        [{ color: green, part: stats()?.duoPing ?? 0 }, { color: yellow, part: turnover("多平") }])}
      <View
        class="mt-1 flex-row items-center justify-end"
        accessibilityLabel="只统计大单"
        onPress={() => quoteOnlyBigOrders.set(!quoteOnlyBigOrders())}
      >
        <View class="mr-1 h-3 w-3 items-center justify-center border border-[#c8c8c8]">
          {quoteOnlyBigOrders() ? <Text class="text-[#f0f0f0]" style={{ fontSize: 9, lineHeight: 10 }}>✓</Text> : null}
        </View>
        <Text class="text-xs text-[#c8c8c8]">只统计大单</Text>
      </View>
    </View>
  );
}

function headerBar(data: HistoryBarDto[]) {
  const index = klineChartHoverIndex();
  if (index != null && index >= 0 && index < data.length) return data[index];
  return data[data.length - 1];
}

function signedDelta(value: number, digits: number) {
  if (!Number.isFinite(value)) return "----";
  const text = digits <= 0 ? String(Math.round(value)) : value.toFixed(digits);
  return value > 0 ? `+${text}` : text;
}

function hoverStamp(bar: HistoryBarDto) {
  const stamp = (bar.time || "").replaceAll("-", "").replaceAll(" ", "").replaceAll(":", "");
  return stamp.slice(0, 8);
}

function formatInterest(value: number) {
  if (!Number.isFinite(value)) return "----";
  if (Math.abs(value) >= 10000) return `${(value / 10000).toFixed(1)}万`;
  return String(Math.round(value));
}

function hoverPriceClass(value: number, base: number | undefined) {
  if (base == null || !Number.isFinite(base) || value === base) return "text-[#f0f0f0]";
  return value > base ? "text-[#ff3030]" : "text-[#00c000]";
}

type HoverRow = { text: string; tone: string };
const HOVER_ROWS = Array.from({ length: 19 }, (_, slot) => slot);

const hoverQuoteRows = computed((): HoverRow[] => {
  const data = klineChartBars();
  const index = klineChartHoverIndex();
  if (index == null || index < 0 || index >= data.length) return [];
  const bar = data[index];
  const prev = data[index - 1];
  const digits = quoteDecimals();
  const base = prev?.closeValue;
  const change = base != null && Number.isFinite(base) ? bar.closeValue - base : Number.NaN;
  const pct = base != null && base !== 0 && Number.isFinite(change) ? (change / base) * 100 : Number.NaN;
  const volumeChange = prev ? bar.volumeValue - prev.volumeValue : Number.NaN;
  const interestChange = prev ? bar.openInterestValue - prev.openInterestValue : Number.NaN;
  const white = "text-[#f0f0f0]";
  const yellow = "text-[#d8d800]";
  const delta = (value: number) => (!Number.isFinite(value) || value === 0 ? white : value > 0 ? "text-[#ff3030]" : "text-[#00c000]");
  const row = (text: string, tone = white): HoverRow => ({ text, tone });
  return [
    row(hoverStamp(bar)),
    row("开盘"),
    row(bar.openValue.toFixed(digits), hoverPriceClass(bar.openValue, base)),
    row("最高"),
    row(bar.highValue.toFixed(digits), "text-[#ff3030]"),
    row("最低"),
    row(bar.lowValue.toFixed(digits), "text-[#00c000]"),
    row("收盘"),
    row(bar.closeValue.toFixed(digits), hoverPriceClass(bar.closeValue, base)),
    row(signedDelta(change, digits), delta(change)),
    row(Number.isFinite(pct) ? `${pct > 0 ? "+" : ""}${pct.toFixed(2)}%` : "----", delta(pct)),
    row("成交量"),
    row(String(Math.round(bar.volumeValue)), yellow),
    row(signedDelta(volumeChange, 0), delta(volumeChange)),
    row("持仓量"),
    row(formatInterest(bar.openInterestValue), yellow),
    row(signedDelta(interestChange, 0), delta(interestChange)),
    row("结算"),
    row(bar.settlementValue > 0 ? String(Math.round(bar.settlementValue)) : "----", yellow),
  ];
});
const hoverVisible = computed(() => hoverQuoteRows().length > 0);

/** The rows stay mounted; moving to another bar only changes their text. */
function HoverQuoteBox() {
  return (
    <View class="absolute left-1 z-30 border border-[#f0f0f0] bg-[#000000] px-1 py-0.5" style={{ top: MAIN_TITLE_H + 4, width: 88, pointerEvents: "none" }}>
      {HOVER_ROWS.map((slot) => (
        <Text class={`text-xs ${hoverQuoteRows()[slot]?.tone ?? ""}`}>{hoverQuoteRows()[slot]?.text ?? ""}</Text>
      ))}
    </View>
  );
}

function hoverIndexFromX(x: number, width: number, count: number) {
  if (count <= 0 || width <= 0) return null;
  return nearestBandIndex(x, count, width);
}

const chartCrossLeft = computed(() => {
  const data = klineChartBars();
  const index = klineChartHoverIndex();
  if (index == null || index < 0 || index >= data.length || plotSize().width <= 0) return null;
  return CHART_PAD_LEFT + bandCenterX(index, data.length, plotSize().width);
});
const crossVisible = computed(() => chartCrossLeft() != null);
const openMenuPane = computed(() => studyMenu()?.pane ?? null);

function periodSpanMinutes(period: string) {
  if (period === "1分钟") return 1;
  if (period === "3分钟") return 3;
  if (period === "5分钟") return 5;
  if (period === "10分钟") return 10;
  if (period === "15分钟") return 15;
  if (period === "30分钟") return 30;
  if (period === "60分钟") return 60;
  if (period === "2小时") return 120;
  if (period === "3小时") return 180;
  if (period === "4小时") return 240;
  return 0;
}

function hoverAxisLabel(bar: HistoryBarDto | undefined) {
  const stamp = (bar?.time || "").replaceAll("-", "/");
  if (!stamp) return "";
  const period = klineHistoryPeriod();
  if (period === "日线" || period === "周线" || period === "月线") return stamp.slice(0, 10);
  const start = stamp.slice(0, 16);
  const span = periodSpanMinutes(period);
  if (span <= 0 || start.length < 16) return start;
  const hour = Number(start.slice(11, 13));
  const minute = Number(start.slice(14, 16));
  if (!Number.isFinite(hour) || !Number.isFinite(minute)) return start;
  const endTotal = hour * 60 + minute + span;
  const endHour = Math.floor(endTotal / 60) % 24;
  const endMinute = endTotal % 60;
  const end = `${String(endHour).padStart(2, "0")}:${String(endMinute).padStart(2, "0")}`;
  const weekday = new Date(Date.UTC(Number(start.slice(0, 4)), Number(start.slice(5, 7)) - 1, Number(start.slice(8, 10)))).getUTCDay();
  return `${start}～${end} ${"日一二三四五六"[weekday] ?? ""}`;
}

const columns: DataTableColumn[] = [
  { key: "time", title: "时间", width: 170, fixed: true },
  { key: "open", title: "开盘", width: 90, align: "end" },
  { key: "high", title: "最高", width: 90, align: "end" },
  { key: "low", title: "最低", width: 90, align: "end" },
  { key: "close", title: "收盘", width: 90, align: "end" },
  { key: "volume", title: "成交量", width: 100, align: "end" },
];

function candleSide(bar: HistoryBarDto) {
  return bar.closeValue >= bar.openValue ? "上涨" : "下跌";
}

function markText(item: { kind: string; text: string; label: string }) {
  if (item.kind === "arrowup") return "↑";
  if (item.kind === "arrowdown") return "↓";
  if (item.kind === "arrowleftup") return "↖";
  if (item.kind === "arrowrightup") return "↗";
  if (item.kind === "arrowleftdown") return "↙";
  if (item.kind === "arrowrightdown") return "↘";
  if (item.kind === "circle" || item.kind === "hollowcircle") return "○";
  if (item.kind === "solidcircle") return "●";
  if (item.kind === "vline") return "竖线";
  if (item.kind === "pricenote") return item.text || item.label;
  return item.text || item.label;
}

function formulaWindowTexts(line: FormulaLineDto, bars: HistoryBarDto[]) {
  const all = klineAllBars();
  const end = Math.min(Math.max(klineWindowEnd(), bars.length), all.length);
  const start = Math.max(0, end - bars.length);
  const source = line.texts ?? [];
  if (source.length === all.length) return source.slice(start, end);
  if (source.length > bars.length) return source.slice(source.length - bars.length);
  return source;
}

function axisMarks(bars: HistoryBarDto[]) {
  if (bars.length === 0) return [];
  const marks: { label: string; index: number }[] = [];
  const period = klineHistoryPeriod();
  const intraday = period !== "日线" && period !== "周线" && period !== "月线";
  const oneDay = intraday && bars.every((bar) => barDay(bar) === barDay(bars[0]));
  let lastKey = "";
  bars.forEach((bar, index) => {
    const stamp = (bar.time ?? "").replaceAll("-", "/");
    const day = stamp.slice(0, 10);
    const label = intraday ? (oneDay ? stamp.slice(11, 16) : day) : day;
    const key = intraday ? (oneDay ? stamp.slice(0, 16) : day) : bars.length <= 40 ? day : day.slice(0, 7);
    if (key !== lastKey) {
      if (!marks.some((mark) => mark.label === label)) marks.push({ label, index });
    }
    lastKey = key;
  });
  return marks;
}

function visibleAxisMarks(bars: HistoryBarDto[], width: number) {
  if (width <= 0) return [];
  const count = Math.max(bars.length, 1);
  const innerW = Math.max(width - CHART_PAD_LEFT - CHART_AXIS - CHART_PAD_RIGHT, 1);
  const placed = axisMarks(bars).map((mark) => {
    const raw = CHART_PAD_LEFT + CHART_AXIS + bandCenterX(mark.index, count, innerW) - 32;
    const left = Math.min(Math.max(raw, 8), Math.max(8, width - 96));
    return { label: mark.label, index: mark.index, left, labelW: mark.label.length * 7 };
  });
  const kept: { label: string; index: number; left: number }[] = [];
  let lastRight = -Infinity;
  for (const mark of placed) {
    if (mark.left < lastRight + 10) continue;
    kept.push({ label: mark.label, index: mark.index, left: mark.left });
    lastRight = mark.left + mark.labelW;
  }
  const latest = placed[placed.length - 1];
  if (latest && kept[kept.length - 1]?.label !== latest.label) {
    while (kept.length > 0 && latest.left < kept[kept.length - 1].left + kept[kept.length - 1].label.length * 7 + 10) {
      kept.pop();
    }
    kept.push({ label: latest.label, index: latest.index, left: latest.left });
  }
  return kept;
}

/** Study values carry the decimals of the price, and at least two. */
function studyDecimals() {
  return Math.max(2, quoteDecimals());
}

function formatPane(value: number | undefined) {
  if (value == null || !Number.isFinite(value)) return "—";
  return value.toFixed(studyDecimals());
}

function barDay(bar: HistoryBarDto | undefined) {
  return (bar?.time ?? "").slice(0, 10);
}

const TITLE_LABEL = "#c0c0c0";
const TITLE_VALUE = "#ffffff";

function interestTitle(data: HistoryBarDto[]): TitlePart[] {
  const last = headerBar(data);
  const prev = data[data.indexOf(last) - 1];
  const interest = [
    { text: "持仓量", color: TITLE_LABEL },
    { text: formatPane(last?.openInterestValue), color: TITLE_VALUE },
  ];
  if (!last || !prev) return interest;
  const change = last.openInterestValue - prev.openInterestValue;
  if (!Number.isFinite(change) || change === 0) return interest;
  const up = last.closeValue >= prev.closeValue;
  const label = up ? (change > 0 ? "多头增仓" : "空头减仓") : change > 0 ? "空头增仓" : "多头减仓";
  const color = up ? "#ff3c3c" : "#00e000";
  return [{ text: label, color }, { text: formatPane(Math.abs(change)), color: TITLE_VALUE }, ...interest];
}

/** Every average over the whole history, so that panning only slices it. */
const maSeries = computed(() => {
  const closes = klineAllBars().map((bar) => bar.closeValue);
  return maPeriods().map((period) => averageBy(maAlgorithm.get(), closes, period));
});

function visibleRange(bars: HistoryBarDto[]) {
  const start = formulaWindowStart(bars);
  return [start, start + bars.length] as const;
}

/** Indicators drawn on the main pane, by the name the pane shows. */
function mainIndicatorNames(): string[] {
  if (klineHideMainIndicators()) return [];
  const names = klineMainOverlays().map((name) => (name === "MA" ? "均线" : name));
  const builtin = klineOverlay();
  if ((builtin === "均线" || builtin === "BOLL") && !names.includes(builtin)) names.unshift(builtin);
  return [...new Set(names)].filter((name) => name !== "无");
}

function hoverVisibleIndex(count: number) {
  const index = klineChartHoverIndex();
  if (index != null && index >= 0 && index < count) return index;
  return Math.max(0, count - 1);
}

const BOLL_LINES = [
  { name: "MID", color: "#f2f2f2", pick: (point: IndicatorPointDto) => point.bollMid },
  { name: "UPPER", color: "#ffff00", pick: (point: IndicatorPointDto) => point.bollUpper },
  { name: "LOWER", color: "#ff00ff", pick: (point: IndicatorPointDto) => point.bollLower },
];

type BuiltinLine = { name: string; color: string; pick: (point: IndicatorPointDto) => number };
const PANE_LINES: Record<string, BuiltinLine[]> = {
  MACD: [
    { name: "DIFF", color: "#f2f2f2", pick: (point) => point.macdDif },
    { name: "DEA", color: "#ffff00", pick: (point) => point.macdDea },
  ],
  RSI: [{ name: "RSI", color: "#f2f2f2", pick: (point) => point.rsi }],
  KDJ: [
    { name: "K", color: "#f2f2f2", pick: (point) => point.k },
    { name: "D", color: "#ffff00", pick: (point) => point.d },
    { name: "J", color: "#ff00ff", pick: (point) => point.j },
  ],
  ATR: [{ name: "ATR", color: "#f2f2f2", pick: (point) => point.atr }],
  CCI: [{ name: "CCI", color: "#f2f2f2", pick: (point) => point.cci }],
};

function builtinTitle(lines: BuiltinLine[]): TitlePart[] {
  const points = visibleIndicators();
  const point = points[hoverVisibleIndex(points.length)];
  return lines.map((line) => {
    const value = point ? line.pick(point) : Number.NaN;
    return { text: `${line.name} ${Number.isFinite(value) ? value.toFixed(studyDecimals()) : "----"}`, color: line.color };
  });
}

function formulaTitle(name: string): TitlePart[] {
  const bars = klineChartBars();
  const hover = hoverVisibleIndex(bars.length);
  const lines = paneFormulaLines(name);
  return formulaTitleLines(lines).map((line) => {
    const value = formulaWindowValues(line, bars)[hover];
    return {
      text: `${line.name} ${value != null && Number.isFinite(value) ? value.toFixed(studyDecimals()) : "----"}`,
      color: formulaLineColor(line, lines.indexOf(line)),
    };
  });
}

function mainTitleParts(): TitlePart[] {
  const bars = klineChartBars();
  if (bars.length === 0) return [];
  return mainIndicatorNames().flatMap((name, order) => {
    const heading = order === 0 ? [] : [{ text: name === "均线" ? "MA组合" : name, color: CHART.yellow }];
    if (name === "BOLL" && paneFormulaLines(name).length === 0) return [...heading, ...builtinTitle(BOLL_LINES)];
    if (name !== "均线") return [...heading, ...formulaTitle(name)];
    const at = visibleRange(bars)[0] + hoverVisibleIndex(bars.length);
    const digits = studyDecimals();
    return [...heading, ...maPeriods().map((period, index) => {
      const value = maSeries()[index]?.[at];
      return { text: `MA${period} ${Number.isFinite(value) ? value.toFixed(digits) : "----"}`, color: FORMULA_LINE_COLORS[index] };
    })];
  });
}

function mainMenuTitle() {
  const first = mainIndicatorNames()[0];
  if (!first) return "";
  return first === "均线" ? `MA组合(${maPeriods().join(",")})` : first;
}

function paneTitleParts(pane: string): TitlePart[] {
  const bars = klineChartBars();
  if (pane === "CJL") {
    const bar = headerBar(bars);
    return [
      { text: "成交量", color: TITLE_LABEL },
      { text: formatPane(bar?.volumeValue), color: TITLE_VALUE },
      { text: "持仓量", color: TITLE_LABEL },
      { text: formatPane(bar?.openInterestValue), color: TITLE_VALUE },
    ];
  }
  if (pane === "CCL" || pane === "持仓量") return interestTitle(bars);
  if (paneFormulaLines(pane).length > 0) return formulaTitle(pane);
  return PANE_LINES[pane] ? builtinTitle(PANE_LINES[pane]) : [];
}

function menuCategories(pane: "main" | number) {
  if (pane === "main") return ["趋势分析", "K线形态"];
  const name = klineSubPanes()[pane];
  return name === "CJL" || name === "CCL" ? ["量仓分析"] : ["摆动分析", "量仓分析"];
}

function menuNames(pane: "main" | number) {
  const common = menuCategories(pane).flatMap((category) => commonFormulasOf(category).map((entry) => entry.name));
  return [...new Set([...common, ...userStudies(pane === "main" ? 1 : 0)])];
}


/** Below the pane's title, moved up when the chart is too short for it. */
function menuTop(pane: "main" | number, height: number) {
  if (pane === "main") return MAIN_TITLE_H;
  let top = chartRoot().height - (klineShowXAxis() ? DATE_AXIS_H : 0);
  for (let index = pane; index < klineSubPanes().length; index += 1) top -= subPaneHeight(index);
  return Math.max(0, Math.min(top + SUB_TITLE_H, chartRoot().height - height));
}

function StudyMenu(props: { pane: "main" | number }) {
  // Read once: closing the menu changes the prop before the choice is applied.
  const { pane } = props;
  const names = menuNames(pane);
  const current = pane === "main" ? mainIndicatorNames() : [klineSubPanes()[pane]];
  const items = [...names, ">>>"];
  const choose = (name: string) => {
    studyMenu.set(null);
    if (name === ">>>") openCommonIndex(menuCategories(pane)[0]);
    else void replaceChartStudy(name, pane);
  };
  return (
    <TitlePopup
      name="指标菜单"
      columns={popupColumns(items)}
      left={CHART_PAD_LEFT}
      top={menuTop(pane, popupHeight(items))}
      on={(name) => current.includes(name)}
      label={(name) => (name === ">>>" ? "更多指标" : `切换指标 ${name}`)}
      text={(name) => (libraryEntry(name)?.encrypted ? `${name} [加密]` : name)}
      onChoose={choose}
      onClose={() => studyMenu.set(null)}
    />
  );
}

function toggleStudyMenu(pane: "main" | number) {
  activatePane(pane);
  studyMenu.set(studyMenu()?.pane === pane ? null : { pane });
}

/** The active pane has the red corner. The main pane is not pinned: a sub
 *  indicator picked in the context menu still goes to a sub pane. */
function activatePane(pane: "main" | number) {
  if (pane !== "main") {
    pinStudyTarget(pane);
    return;
  }
  klineStudyTarget.set("main");
  klineStudyTargetPinned.set(false);
}

function PaneShortcutStrip(props: { pane: number }) {
  return (
    <View class="flex-row gap-2">
      {paneShortcuts().map((name) => (
        <View
          accessibilityLabel={`副图快捷 ${name}`}
          onPress={() => {
            studyMenu.set(null);
            pinStudyTarget(props.pane);
            void replaceChartStudy(name, props.pane);
          }}
        >
          <Text class={`text-xs ${klineSubPanes()[props.pane] === name ? "text-[#dcdc0a]" : "text-[#d0d0d0]"}`}>{name}</Text>
        </View>
      ))}
    </View>
  );
}

function stopChartPan() {
  if (panTimer) {
    clearInterval(panTimer);
    panTimer = null;
  }
  if (panDrag()) endKlinePan();
  panDrag.set(null);
}

/** One timer drives the drag. It reads the pointer's absolute position, so a
 *  slow frame is skipped instead of being replayed later. */
function beginChartPan() {
  panMoved = false;
  beginKlinePan();
  panDrag.set({ screenX: Core.cursorScreenX(), startY: Core.cursorScreenY(), scale: pixelRatio() || 1, moved: false, vertical: false });
  if (panTimer) clearInterval(panTimer);
  panTimer = setInterval(() => {
    if (!panDrag()) return;
    moveChartPan();
    if (!Core.leftButtonDown()) stopChartPan();
  }, 16);
}

function moveChartPan() {
  const drag = panDrag();
  if (!drag) return;
  const dx = (Core.cursorScreenX() - drag.screenX) / drag.scale;
  const dy = (Core.cursorScreenY() - drag.startY) / drag.scale;
  if (!drag.moved) {
    if (Math.abs(dy) >= 24 && Math.abs(dy) > Math.abs(dx)) {
      panMoved = true;
      setChartHover(null);
      chartHoverY.set(null);
      chartHoverPrice.set(null);
      panDrag.set({ ...drag, moved: true, vertical: true, startY: Core.cursorScreenY() });
      stepContract(dy < 0 ? 1 : -1);
      return;
    }
    const pitch = bandStep(klineChartBars().length, plotSize().width);
    if (pitch <= 0) return;
    const dragBars = Math.round(dx / pitch);
    if (dragBars === 0) return;
    panMoved = true;
    handAt.set(pointerAt);
    setChartHover(null);
    chartHoverY.set(null);
    chartHoverPrice.set(null);
    panDrag.set({ ...drag, moved: true });
    panKlineByGrab(dragBars * Number(options.get().panSpeed));
    return;
  }
  if (drag.vertical) return;
  const pitch = bandStep(klineChartBars().length, plotSize().width);
  if (pitch <= 0) return;
  const dragBars = Math.round(dx / pitch);
  panKlineByGrab(dragBars * Number(options.get().panSpeed));
}

function beginAxisDrag() {
  axisDrag.set({ startY: Core.cursorScreenY(), startScale: klineVerticalScale() });
  if (panTimer) clearInterval(panTimer);
  panTimer = setInterval(() => {
    const drag = axisDrag();
    if (!drag) return;
    const dy = (Core.cursorScreenY() - drag.startY) / (pixelRatio() || 1);
    const next = Math.min(4, Math.max(0.2, drag.startScale * (1 + dy * 0.004)));
    klineVerticalScale.set(Number(next.toFixed(3)));
    if (!Core.leftButtonDown()) stopAxisDrag();
  }, 16);
}

function stopAxisDrag() {
  if (panTimer) {
    clearInterval(panTimer);
    panTimer = null;
  }
  axisDrag.set(null);
}

let wheelRest = 0;
/** Sideways wheel travel in pixels, turned into whole bars. */
function wheelPan(pixels: number) {
  const pitch = bandStep(klineChartBars().length, plotSize().width);
  if (pitch <= 0) return;
  wheelRest += pixels / pitch;
  const whole = Math.trunc(wheelRest);
  if (whole === 0) return;
  wheelRest -= whole;
  panChartByBars(whole);
}

function trackPointer(point: { x: number; y: number }) {
  pointerAt = { x: point.x, y: point.y };
  if (panning()) handAt.set(pointerAt);
}

function hoverMainPane(point: { x: number; y: number }) {
  if (panning()) return;
  const index = hoverIndexFromX(point.x, plotSize().width, klineChartBars().length);
  if (index != null) setChartHover(index);
  chartHoverY.set(point.y);
  const [yMin, yMax] = chartDomain();
  chartHoverPrice.set(yToPrice(point.y, plotSize().height, yMin, yMax));
}

/** The canvas draws the lines; these name the horizontal ones for screen readers. */
function horizontalLineNodes(bars: HistoryBarDto[]) {
  if (klineHideDrawings() || bars.length === 0) return null;
  const size = plotSize();
  const [yMin, yMax] = chartDomain();
  if (size.width <= 0 || size.height <= 0) return null;
  return klineDrawings()
    .filter((drawing) => drawing.kind === "hline" && drawing.price >= yMin && drawing.price <= yMax)
    .map((drawing) => (
      <View
        class="absolute left-0 right-0 h-px"
        style={{ top: priceToY(drawing.price, size.height, yMin, yMax), pointerEvents: "none" }}
        accessibilityLabel="水平线"
      />
    ));
}

/** Shared by everything on the main pane; recomputed once per window. */
const chartDomain = computed((): [number, number] => {
  // Drawings do not stretch the axis: one far from the bars would flatten the candles.
  const [min, max] = yDomainForChart(klineChartBars(), []);
  let lo = min;
  let hi = max;
  if (klineShowPressureLines()) {
    const levels = latestSwingLevels(klineChartBars());
    if (levels.resistance != null) hi = Math.max(hi, levels.resistance);
    if (levels.support != null) lo = Math.min(lo, levels.support);
  }
  if (klineIncludeOverlayInScale()) {
    for (const point of overlayLineData(klineChartBars())) {
      if (!Number.isFinite(point.value)) continue;
      lo = Math.min(lo, point.value);
      hi = Math.max(hi, point.value);
    }
  }
  const pad = (hi - lo) * 0.05 * klineVerticalScale() || 1;
  const domain: [number, number] = [lo - pad, hi + pad];
  return klineReverseCoord() ? [domain[1], domain[0]] : domain;
});
bindDrawingAxis(chartDomain, drawnPrice);

function paintSwingLabels(cx: CanvasRenderingContext2D, frame: PaneFrame, bars: HistoryBarDto[]) {
  if (!klineShowSwingPrices()) return;
  const [yMin, yMax] = chartDomain();
  for (const label of swingLabels(bars, quoteDecimals())) {
    const half = Math.max(14, label.text.length * 3.5);
    const x = frame.left + bandCenterX(label.index, bars.length, frame.width);
    const y = priceToY(label.price, frame.height, yMin, yMax) + (label.kind === "high" ? -8 : 9);
    paintText(
      cx,
      label.text,
      Math.min(Math.max(frame.left + half + 2, x), frame.right - half - 2),
      Math.min(Math.max(8, y), frame.height - 8),
      label.kind === "high" ? CHART.up : CHART.down,
      "center",
    );
  }
}

const mainTicks = computed(() => {
  let low = Number.POSITIVE_INFINITY;
  let high = Number.NEGATIVE_INFINITY;
  for (const bar of klineChartBars()) {
    if (bar.lowValue > 0) low = Math.min(low, bar.lowValue);
    if (bar.highValue > 0) high = Math.max(high, bar.highValue);
  }
  return mainPriceTicks(low, high);
});

/** The yellow count at the bottom left: trading days, or bars of a long period. */
function dayCountText(bars: HistoryBarDto[]) {
  const period = klineHistoryPeriod();
  if (period === "日线" || period === "周线" || period === "月线") return `${bars.length}天`;
  return `${new Set(bars.map(barDay)).size}天`;
}

function paneFrame(size: CanvasSize, top: number): PaneFrame {
  return {
    left: CHART_PAD_LEFT,
    top,
    width: Math.max(1, size.width - CHART_PAD_LEFT - CHART_PAD_RIGHT),
    height: Math.max(1, size.height - top),
    right: size.width,
    px: 1 / (pixelRatio() || 1),
  };
}

function gridColumns(bars: HistoryBarDto[], frame: PaneFrame) {
  if (!klineShowXGrid()) return [];
  return visibleAxisMarks(bars, frame.right).map((mark) => frame.left + bandCenterX(mark.index, bars.length, frame.width));
}

function formulaViews(lines: FormulaLineDto[], bars: HistoryBarDto[]): FormulaView[] {
  const start = formulaWindowStart(bars);
  return lines.map((line, index) => ({
    line,
    color: formulaLineColor(line, index),
    values: formulaWindowValues(line, bars),
    from: formulaWindowSeries(line.stickFrom, bars),
    to: formulaWindowSeries(line.stickTo, bars),
    colors: (line.colors ?? []).slice(start, start + bars.length),
    texts: formulaWindowTexts(line, bars),
    segments: formulaWindowSegments(line, bars),
  }));
}

function candleOverrides(views: FormulaView[], count: number): (CandlePaint | null)[] | undefined {
  const lines = views.filter((view) => view.line.style === "DRAWCOLORKLINE");
  if (lines.length === 0) return undefined;
  const paints: (CandlePaint | null)[] = Array.from({ length: count }, () => null);
  for (const view of lines) {
    for (let index = 0; index < count; index += 1) {
      const hollow = view.from[index];
      if (view.colors[index]) paints[index] = { color: view.colors[index], hollow: Number.isFinite(hollow) && hollow !== 0 };
    }
  }
  return paints;
}

function paintMainPane(cx: CanvasRenderingContext2D, size: CanvasSize) {
  const frame = paneFrame(size, 0);
  const bars = klineChartBars();
  if (bars.length === 0) return;
  const domain = chartDomain();
  const [start, end] = visibleRange(bars);
  const names = mainIndicatorNames();
  const views = klineHideMainIndicators() ? [] : formulaViews(overlayFormulaLines(), bars);
  const rowOf = (price: number) => priceToY(price, frame.height, domain[0], domain[1]);
  paintGridColumns(cx, frame, gridColumns(bars, frame));
  if (klineShowYGrid()) paintGridRows(cx, frame, mainTicks().map(rowOf));
  clipTo(cx, frame, () => {
    const style = klineChartStyle();
    if (style === "竹线") paintBamboo(cx, frame, bars, domain);
    else if (style === "宝塔线") paintTower(cx, frame, bars, domain);
    else if (style === "收盘线") paintSeries(cx, frame, bars.map((bar) => bar.closeValue), bars.length, domain, CHART.line);
    else paintCandles(cx, frame, bars, domain, candleOverrides(views, bars.length));
    if (names.includes("均线")) {
      maSeries().forEach((values, index) =>
        paintSeries(cx, frame, values.slice(start, end), bars.length, domain, FORMULA_LINE_COLORS[index]));
    }
    if (names.includes("BOLL") && paneFormulaLines("BOLL").length === 0) {
      const points = visibleIndicators();
      for (const line of BOLL_LINES) paintSeries(cx, frame, points.map(line.pick), bars.length, domain, line.color);
    }
    paintFormulas(cx, frame, views, bars, domain, false);
    paintFormulas(cx, frame, formulaViews(formulaResults().slice(0, 1), bars), bars, domain, false);
    paintDrawings(cx, frame);
    paintSwingLabels(cx, frame, bars);
  });
  paintPaneBorder(cx, frame, 0, klineStudyTarget() === "main");
  paintText(cx, dayCountText(bars), frame.left + 2, frame.height - 9, CHART.yellow);
  const all = klineAllBars();
  const last = rowOf(all[all.length - 1]?.closeValue ?? Number.NaN);
  if (last >= 0 && last <= frame.height) {
    const y = hairline(last, frame.px);
    strokeSegment(cx, CHART.flat, frame.px, frame.right - 20, y, frame.right, y);
  }
}

/** The value range and the labelled lines of a sub pane. */
function paneScale(pane: string): { domain: [number, number]; ticks: number[] } {
  const bars = klineChartBars();
  if (pane === "CJL") {
    const top = volumeAxisTop(bars);
    return { domain: [0, top], ticks: volumeTicks(top, top * 0.95) };
  }
  if (pane === "CCL" || pane === "持仓量") {
    if (noInterest(bars)) return { domain: [-1, 1], ticks: [0] };
    const top = interestAxisTop(bars);
    return { domain: [0, top], ticks: studyTicks(0, top, top * 0.95) };
  }
  const domain = PANE_LINES[pane] && paneFormulaLines(pane).length === 0
    ? paneStudyDomain(pane, visibleIndicators())
    : paneFormulaDomain(pane, bars);
  return { domain, ticks: studyTicks(domain[0], domain[1], domain[1] - (domain[1] - domain[0]) * 0.05) };
}

function paintSubPane(cx: CanvasRenderingContext2D, size: CanvasSize, pane: string, index: number, scale: ReturnType<typeof paneScale>) {
  const frame = paneFrame(size, SUB_TITLE_H);
  const bars = klineChartBars();
  if (bars.length === 0) return;
  const { domain, ticks } = scale;
  paintGridColumns(cx, frame, gridColumns(bars, frame));
  if (klineShowYGrid()) {
    paintGridRows(cx, frame, ticks.map((value) => frame.top + priceToY(value, frame.height, domain[0], domain[1])));
  }
  clipTo(cx, frame, () => {
    if (pane === "CJL") {
      paintBars(cx, frame, volumeBars(bars), bars.length, domain);
      paintInterestLine(cx, frame, bars);
    } else if (pane === "CCL" || pane === "持仓量") {
      if (noInterest(bars)) return;
      paintBars(cx, frame, interestBars(bars), bars.length, domain);
      paintInterestLine(cx, frame, bars);
    } else if (PANE_LINES[pane] && paneFormulaLines(pane).length === 0) {
      const points = visibleIndicators();
      if (pane === "MACD") {
        paintBars(cx, frame, points.flatMap(({ macdHist }, at) => Number.isFinite(macdHist)
          ? [{ index: at, from: 0, to: macdHist, color: macdHist >= 0 ? CHART.up : CHART.down, hollow: false }]
          : []), bars.length, domain);
      }
      for (const line of PANE_LINES[pane]) paintSeries(cx, frame, points.map(line.pick), bars.length, domain, line.color);
    } else {
      paintFormulas(cx, frame, formulaViews(paneFormulaLines(pane), bars), bars, domain, true);
    }
  });
  paintPaneBorder(cx, frame, frame.left, klineStudyTarget() === index);
}

function AxisLabels(props: { ticks: () => { y: number; text: string }[]; bold?: boolean }) {
  return (
    <>
      {props.ticks().map((tick) => (
        <View class="absolute left-0 flex-row justify-end" style={{ top: tick.y - 8, width: CHART_PAD_LEFT - 4, pointerEvents: "none" }}>
          <Text class={`text-xs text-[#808080] ${props.bold ? "font-bold" : ""}`}>{tick.text}</Text>
        </View>
      ))}
    </>
  );
}

/** Yellow notes on the right of the main pane: late quotes, and the time left in the bar. */
function ChartNotes() {
  const left = computed(() => {
    clockText();
    const bars = klineAllBars();
    const last = bars[bars.length - 1];
    if (!last) return "";
    const seconds = barSecondsLeft(klineHistoryPeriod(), last.timeUnix, Math.floor(Date.now() / 1000), quoteLookup()?.delayed);
    return seconds == null ? "" : secondsText(seconds);
  });
  return (
    <>
      <Text class="absolute right-1 top-0 z-10 text-xs" style={{ color: CHART.yellow, pointerEvents: "none" }}>
        {quoteLookup()?.delayed ? "Delay" : ""}
      </Text>
      <Text class="absolute bottom-0.5 right-1 z-10 text-xs" style={{ color: CHART.yellow, pointerEvents: "none" }}>{left()}</Text>
    </>
  );
}

function SubPane(props: { pane: string; index: number }) {
  const { pane, index } = props;
  const height = signal(0);
  const scale = computed(() => paneScale(pane));
  const interest = pane === "CCL" || pane === "持仓量";
  return (
    <View
      class="relative shrink-0 overflow-hidden"
      style={{ height: subPaneHeight(index) }}
      onMouseMove={(event) => {
        if (panning()) return;
        const at = hoverIndexFromX(event.position.x - CHART_PAD_LEFT, plotSize().width, klineChartBars().length);
        if (at != null) setChartHover(at);
      }}
      onLayout={(event) => height.set(event.bounds.size.height)}
      onPress={() => activatePane(index)}
    >
      <Canvas
        class="absolute inset-0"
        style={{ pointerEvents: "none" }}
        accessibilityLabel={pane === "CJL" ? "本地成交量" : interest ? "本地持仓量" : `本地${pane}`}
        draw={(cx, size) => paintSubPane(cx, size, pane, index, scale())}
      />
      <AxisLabels
        ticks={() => {
          const { domain, ticks } = scale();
          const plot = height() - SUB_TITLE_H;
          if (plot <= 0 || !klineShowYAxis()) return [];
          return ticks.map((value) => ({ y: SUB_TITLE_H + priceToY(value, plot, domain[0], domain[1]), text: axisText(value, quoteDecimals()) }));
        }}
      />
      <View
        class="absolute left-0 right-0 top-0 z-40 h-2"
        accessibilityLabel={`调节${pane}高度`}
        style={{ cursor: "ns-resize" }}
        onPressDown={(event) => beginPaneResize(index, event.pagePosition.y)}
        onPanStart={(event) => beginPaneResize(index, event.origin.y)}
        onPanEnd={() => stopPaneResize()}
        onMouseMove={(event) => {
          if (event.pressedButton !== "left" && event.pressedButton != null) return;
          if (event.pressedButton == null && !paneResize()) return;
          if (!paneResize()) beginPaneResize(index, event.pagePosition.y);
          else movePaneResize(event.pagePosition.y);
        }}
        onMouseUp={() => stopPaneResize()}
      />
      <View class="absolute z-50 flex-row gap-2" style={{ left: CHART_PAD_LEFT + 4, top: 2 }}>
        <View
          accessibilityLabel={pane === "CJL" ? "成交量指标菜单" : interest ? "持仓量指标菜单" : `${pane}指标菜单`}
          onPress={() => toggleStudyMenu(index)}
        >
          <MenuName text={() => pane} />
        </View>
        <TitleParts parts={() => paneTitleParts(pane)} />
        {klineStudyTarget() === index ? <PaneShortcutStrip pane={index} /> : null}
      </View>
    </View>
  );
}

/** Text of notes, arrows and horizontal lines. */
function drawingLabelNodes(bars: HistoryBarDto[]) {
  if (klineHideDrawings() || bars.length === 0 || klineDrawings().length === 0) return null;
  const size = plotSize();
  const [yMin, yMax] = chartDomain();
  const all = klineAllBars();
  const first = formulaWindowStart(bars);
  return klineDrawings().flatMap((item) => {
    if (item.kind !== "hline" && !isMarkKind(item.kind)) return [];
    if (item.kind === "vline" || item.price < yMin || item.price > yMax) return [];
    const at = item.kind === "hline" ? 0 : barIndexAt(all, item.timeUnix) - first;
    if (at < 0 || at >= bars.length) return [];
    const style = parseDrawStyle(item.color);
    const color = klineSelectedDrawingId() === item.id ? "#ffff00" : item.kind === "solidcircle" ? "#ff3c3c" : item.kind === "hollowcircle" ? "#4f7cff" : style.color;
    return [
      <Text
        class="absolute text-xs"
        style={{ left: item.kind === "hline" ? 2 : bandCenterX(at, bars.length, size.width), top: priceToY(item.price, size.height, yMin, yMax) - 16, color, pointerEvents: "none" }}
      >
        {item.kind === "hline" ? item.label : markText(item)}
      </Text>,
    ];
  });
}

function pressureLineNodes(bars: HistoryBarDto[]) {
  if (!klineShowPressureLines() || bars.length === 0) return null;
  const size = plotSize();
  const [yMin, yMax] = chartDomain();
  if (size.width <= 0 || size.height <= 0) return null;
  const levels = latestSwingLevels(bars);
  return (
    <>
      {levels.resistance != null ? (
        <View
          class="absolute h-px bg-[#ff80ff]"
          style={{ left: 0, top: priceToY(levels.resistance, size.height, yMin, yMax), width: size.width, pointerEvents: "none" }}
          accessibilityLabel={`压力线 ${levels.resistance}`}
        />
      ) : null}
      {levels.support != null ? (
        <View
          class="absolute h-px bg-[#d8d800]"
          style={{ left: 0, top: priceToY(levels.support, size.height, yMin, yMax), width: size.width, pointerEvents: "none" }}
          accessibilityLabel={`支撑线 ${levels.support}`}
        />
      ) : null}
    </>
  );
}

function yearLineNodes(bars: HistoryBarDto[]) {
  if (!klineShowYearLine() || bars.length === 0) return null;
  const size = plotSize();
  if (size.width <= 0 || size.height <= 0) return null;
  return bars.flatMap((bar, index) => {
    if (index === 0) return [];
    const year = barDay(bar).slice(0, 4);
    const prev = barDay(bars[index - 1]).slice(0, 4);
    if (!year || year === prev) return [];
    const left = bandCenterX(index, bars.length, size.width);
    return [
      <View
        class="absolute w-px bg-[#606060]"
        style={{ left, top: 0, height: size.height, pointerEvents: "none" }}
        accessibilityLabel={`年度灰线 ${year}`}
      />,
    ];
  });
}

function daySplitNodes(bars: HistoryBarDto[]) {
  if (!klineShowDaySplit() || bars.length === 0) return null;
  const size = plotSize();
  if (size.width <= 0 || size.height <= 0) return null;
  const lastDay = barDay(bars[bars.length - 1]);
  return bars.flatMap((bar, index) => {
    if (index === 0) return [];
    const day = barDay(bar);
    const prev = barDay(bars[index - 1]);
    if (!day || day === prev) return [];
    if (day !== lastDay && prev !== lastDay) return [];
    const left = bandCenterX(index, bars.length, size.width);
    return [
      <View
        class="absolute w-px bg-[#808080]"
        style={{ left, top: 0, height: size.height, pointerEvents: "none" }}
        accessibilityLabel="今天昨天分割线"
      />,
    ];
  });
}

function overnightBoxNodes(bars: HistoryBarDto[]) {
  const period = klineHistoryPeriod();
  const intraday = period.includes("分钟") || period.includes("小时") || period.includes("秒") || period === "Tick";
  if (!klineShowOvernightBox() || !intraday || bars.length === 0) return null;
  const size = plotSize();
  const [yMin, yMax] = chartDomain();
  if (size.width <= 0 || size.height <= 0) return null;
  const groups: { start: number; end: number; high: number; low: number }[] = [];
  bars.forEach((bar, index) => {
    const day = barDay(bar);
    const last = groups[groups.length - 1];
    if (!last || barDay(bars[last.start]) !== day) {
      groups.push({ start: index, end: index, high: bar.highValue, low: bar.lowValue });
      return;
    }
    last.end = index;
    last.high = Math.max(last.high, bar.highValue);
    last.low = Math.min(last.low, bar.lowValue);
  });
  return groups.map((group) => {
    const left = bandCenterX(group.start, bars.length, size.width);
    const right = bandCenterX(group.end, bars.length, size.width);
    const top = priceToY(group.high, size.height, yMin, yMax);
    const bottom = priceToY(group.low, size.height, yMin, yMax);
    return (
      <View
        class="absolute border border-[#505050]"
        style={{
          left,
          top,
          width: Math.max(2, right - left),
          height: Math.max(2, bottom - top),
          pointerEvents: "none",
        }}
        accessibilityLabel={`隔日框 ${barDay(bars[group.start])}`}
      />
    );
  });
}

function gapNodes(bars: HistoryBarDto[]) {
  if ((!klineShowUnfilledGap() && !klineShowOvernightGap()) || bars.length < 2) return null;
  const size = plotSize();
  const [yMin, yMax] = chartDomain();
  if (size.width <= 0 || size.height <= 0) return null;
  return bars.flatMap((bar, index) => {
    if (index === 0) return [];
    const prev = bars[index - 1];
    const overnight = barDay(bar) !== barDay(prev);
    const minutePeriod = klineHistoryPeriod().includes("分钟") || klineHistoryPeriod().includes("秒");
    if (klineShowOvernightGap() && minutePeriod && overnight && Math.abs(bar.openValue - prev.closeValue) > 0) {
      const top = priceToY(Math.max(bar.openValue, prev.closeValue), size.height, yMin, yMax);
      const bottom = priceToY(Math.min(bar.openValue, prev.closeValue), size.height, yMin, yMax);
      const left = bandCenterX(index, bars.length, size.width);
      return [
        <View
          class="absolute w-1 bg-[#404040]"
          style={{ left, top, height: Math.max(2, bottom - top), pointerEvents: "none" }}
          accessibilityLabel="隔日跳空"
        />,
      ];
    }
    if (!klineShowUnfilledGap()) return [];
    const gapUp = bar.lowValue > prev.highValue;
    const gapDown = bar.highValue < prev.lowValue;
    if (!gapUp && !gapDown) return [];
    const filled = bars.slice(index).some((later) =>
      gapUp ? later.lowValue <= prev.highValue : later.highValue >= prev.lowValue,
    );
    if (filled) return [];
    const high = gapUp ? bar.lowValue : prev.lowValue;
    const low = gapUp ? prev.highValue : bar.highValue;
    const top = priceToY(high, size.height, yMin, yMax);
    const bottom = priceToY(low, size.height, yMin, yMax);
    const left = bandCenterX(index, bars.length, size.width);
    return [
      <View
        class="absolute bg-[#303030]"
        style={{ left: left - 3, top, width: 6, height: Math.max(2, bottom - top), pointerEvents: "none" }}
        accessibilityLabel="未回补跳空"
      />,
    ];
  });
}

function limitLineNodes(bars: HistoryBarDto[]) {
  if (!klineShowLimitLines() || bars.length === 0) return null;
  const size = plotSize();
  const [yMin, yMax] = chartDomain();
  const up = Number(limitPrice("up"));
  const down = Number(limitPrice("down"));
  if (size.width <= 0 || size.height <= 0) return null;
  return (
    <>
      {Number.isFinite(up) ? (
        <View class="absolute h-px bg-[#ff3030]" style={{ left: 0, top: priceToY(up, size.height, yMin, yMax), width: size.width, pointerEvents: "none" }} />
      ) : null}
      {Number.isFinite(down) ? (
        <View class="absolute h-px bg-[#00c8c8]" style={{ left: 0, top: priceToY(down, size.height, yMin, yMax), width: size.width, pointerEvents: "none" }} />
      ) : null}
    </>
  );
}

function warningLineNodes() {
  if (!klineShowWarningLines() || klineHideDrawings()) return null;
  const size = plotSize();
  if (size.width <= 0 || size.height <= 0) return null;
  const [yMin, yMax] = chartDomain();
  const symbol = klineSymbol().toUpperCase();
  const rows = localPriceWarningRows().filter((row) => row.symbol.toUpperCase() === symbol);
  return rows.flatMap((row) => {
    const price = Number(row.triggerPrice);
    if (!Number.isFinite(price) || price <= 0 || price < yMin || price > yMax) return [];
    const top = priceToY(price, size.height, yMin, yMax);
    const up = row.compare === ">=";
    return [
      <View
        class="absolute left-0 right-0"
        style={{ top, pointerEvents: "none" }}
        accessibilityLabel={`价格预警线 ${row.compare} ${row.triggerPrice}`}
      >
        <View class="h-px" style={{ backgroundColor: up ? "#ff3c3c" : "#00e000" }} />
      </View>,
    ];
  });
}

function formulaWindowStart(bars: HistoryBarDto[]) {
  const all = klineAllBars();
  const end = Math.min(Math.max(klineWindowEnd(), bars.length), all.length);
  return Math.max(0, end - bars.length);
}

function formulaWindowSegments(line: FormulaLineDto, bars: HistoryBarDto[]) {
  const start = formulaWindowStart(bars);
  const raw = line.segments ?? [];
  const out: { x1: number; y1: number; x2: number; y2: number }[] = [];
  for (let index = 0; index + 3 < raw.length; index += 4) {
    let x1 = raw[index];
    let y1 = raw[index + 1];
    let x2 = raw[index + 2];
    let y2 = raw[index + 3];
    if (![x1, y1, x2, y2].every((value) => Number.isFinite(value))) continue;
    if (x2 < x1) {
      [x1, x2] = [x2, x1];
      [y1, y2] = [y2, y1];
    }
    const left = start;
    const right = start + bars.length - 1;
    if (x2 < left || x1 > right || bars.length === 0) continue;
    if (x1 < left && x2 !== x1) {
      y1 = y1 + ((y2 - y1) * (left - x1)) / (x2 - x1);
      x1 = left;
    }
    if (x2 > right && x2 !== x1) {
      y2 = y1 + ((y2 - y1) * (right - x1)) / (x2 - x1);
      x2 = right;
    }
    out.push({ x1: x1 - start, y1, x2: x2 - start, y2 });
  }
  return out;
}

function formulaWindowSeries(values: number[] | undefined, bars: HistoryBarDto[]) {
  const source = values ?? [];
  const all = klineAllBars();
  const end = Math.min(Math.max(klineWindowEnd(), bars.length), all.length);
  const start = Math.max(0, end - bars.length);
  if (source.length === all.length) return source.slice(start, end);
  if (source.length > bars.length) return source.slice(source.length - bars.length);
  return source;
}

function formulaTitleLines(lines: FormulaLineDto[]) {
  const outputs = lines.filter((line) => line.output && line.name && line.name !== "输出");
  const status = outputs.filter((line) => line.nodraw);
  return status.length > 0 ? status : outputs;
}

function formulaWindowValues(line: FormulaLineDto, bars: HistoryBarDto[]) {
  const all = klineAllBars();
  const end = Math.min(Math.max(klineWindowEnd(), bars.length), all.length);
  const start = Math.max(0, end - bars.length);
  const source =
    line.values.length === all.length
      ? line.values.slice(start, end)
      : line.values.length > bars.length
        ? line.values.slice(line.values.length - bars.length)
        : line.values;
  return source;
}

function formulaLinePoints(line: FormulaLineDto, bars: HistoryBarDto[]) {
  return formulaWindowValues(line, bars).flatMap((value, index) =>
    index < bars.length && Number.isFinite(value) ? [{ index, value }] : [],
  );
}

function overlayLineData(bars: HistoryBarDto[]) {
  return overlayFormulaLines().flatMap((line) => (line.nodraw ? [] : formulaLinePoints(line, bars)));
}

function paneStudyDomain(pane: string, points: IndicatorPointDto[]): [number, number] {
  const values = points.flatMap((point) => {
    if (pane === "MACD") return [point.macdDif, point.macdDea, point.macdHist];
    if (pane === "RSI") return [point.rsi];
    if (pane === "KDJ") return [point.k, point.d, point.j];
    if (pane === "ATR") return [point.atr];
    if (pane === "CCI") return [point.cci];
    return [];
  }).filter((value) => Number.isFinite(value));
  if (values.length === 0) return [0, 1];
  const low = Math.min(...values);
  const high = Math.max(...values);
  const pad = (high - low) * 0.08 || 1;
  return [low - pad, high + pad];
}

function paneFormulaDomain(name: string, bars: HistoryBarDto[]): [number, number] {
  const drawn = paneFormulaLines(name);
  const lines = drawn.filter((line) => !line.nodraw);
  const values = lines.flatMap((line) => formulaLinePoints(line, bars).map((point) => point.value));
  for (const line of lines) {
    if (line.style !== "STICKLINE" && line.style !== "FILLRGN") continue;
    values.push(
      ...formulaWindowSeries(line.stickFrom, bars).filter((value) => Number.isFinite(value)),
      ...formulaWindowSeries(line.stickTo, bars).filter((value) => Number.isFinite(value)),
    );
  }
  for (const line of drawn) {
    for (const segment of formulaWindowSegments(line, bars)) values.push(segment.y1, segment.y2);
  }
  if (lines.some((line) => formulaStick(line.style) || line.style === "CJLVOL")) values.push(0);
  if (lines.some((line) => line.style === "CJLVOL")) {
    values.push(...bars.map((bar) => bar.openInterestValue).filter((value) => Number.isFinite(value)));
  }
  const finite = values.filter((value) => Number.isFinite(value));
  if (finite.length === 0) return [0, 1];
  const low = Math.min(...finite);
  const high = Math.max(...finite);
  if (!Number.isFinite(low) || !Number.isFinite(high)) return [0, 1];
  const pad = (high - low) * 0.08 || 1;
  return [low - pad, high + pad];
}

function klineKeyBindings() {
  const onChart = () => klineChartPage() === "K线图" || klineChartPage() === "分时图";
  const chartOnly = (run: () => void) => () => {
    if (onChart()) run();
  };
  const bindings: Record<string, () => void> = {};
  for (const digit of ["0", "1", "2", "3", "4", "5", "6", "7", "8", "9"]) {
    bindings[digit] = chartOnly(() => wizardType(digit));
  }
  bindings.enter = chartOnly(() => wizardAccept());
  bindings.escape = () => {
    if (wizardOpen()) {
      wizardClose();
      return;
    }
    if (studyMenu() || closeTitlePopups()) {
      studyMenu.set(null);
      return;
    }
    if (symbolPickerOpen()) {
      symbolPickerOpen.set(false);
      return;
    }
    if (klineDrawTool() !== "选择") {
      setDrawTool("选择");
      return;
    }
    if (klineChartToolsOpen()) {
      klineChartToolsOpen.set(false);
      return;
    }
    if (onChart()) setWorkspace("quotes");
  };
  bindings.f12 = chartOnly(() => klineChartToolsOpen.set(!klineChartToolsOpen()));
  bindings["alt+s"] = chartOnly(() => {
    const symbol = klineSymbol();
    if (!symbol) {
      setNotice("尚未选择合约。");
      return;
    }
    void Core.addWatch(symbol).then(() => setNotice(`已加入自选 ${symbol}`)).catch((error) => setNotice(String(error)));
  });
  bindings["shift+f1"] = chartOnly(() => showKlineWarningList());
  bindings["alt+x"] = chartOnly(() => toggleFlag(klineShowXAxis));
  bindings["alt+y"] = chartOnly(() => toggleFlag(klineShowYAxis));
  bindings["alt+l"] = chartOnly(() => {
    toggleFlag(klineLogCoord);
    setNotice(`对数坐标${klineLogCoord() ? "已开启" : "已关闭"}`);
  });
  bindings["alt+t"] = chartOnly(() => toggleFlag(klineHideDrawings));
  bindings["alt+r"] = chartOnly(() => toggleFlag(klineHideMainIndicators));
  bindings["alt+n"] = chartOnly(() => setNotice("临时隐藏交易日记：本地没有交易日记。真实交易保持关闭。"));
  bindings["alt+u"] = chartOnly(() => toggleFlag(klineIncludeOverlayInScale));
  bindings["alt+m"] = chartOnly(() => toggleFlag(klineShowWarningLines));
  bindings["ctrl+r"] = chartOnly(() => toggleFlag(klineReverseCoord));
  bindings["ctrl+k"] = chartOnly(() => toggleFlag(klineEnlargeMain));
  bindings["ctrl+l"] = chartOnly(() => toggleFlag(klineQuotePanelOpen));
  bindings["ctrl+up"] = chartOnly(() => klineVerticalScale.set(Math.min(4, klineVerticalScale() * 1.2)));
  bindings["ctrl+down"] = chartOnly(() => klineVerticalScale.set(Math.max(0.2, klineVerticalScale() / 1.2)));
  bindings.insert = chartOnly(() => addKlineSubPane("MACD"));
  bindings.delete = chartOnly(() => {
    if (klineSelectedDrawingId() != null) void removeSelectedDrawing();
    else removeKlineSubPane();
  });
  bindings["ctrl+end"] = chartOnly(() => showRecentBars("all"));
  bindings["ctrl+home"] = chartOnly(() => setNotice("指定k线起始日期未接入。"));
  bindings["ctrl+n"] = chartOnly(() => setNotice("交易日记未接入。"));
  bindings["ctrl+m"] = chartOnly(() => setNotice("多股同列未接入。"));
  bindings["ctrl+x"] = chartOnly(() => setNotice("多周期同列未接入。"));
  bindings["ctrl+d"] = chartOnly(() => openTickAnalysis(tickAnalysisSource()));
  bindings["alt+j"] = chartOnly(() => setNotice("分钟K线图只使用当日数据未接入。"));
  bindings["ctrl+j"] = chartOnly(() => setNotice("K线图只显示当年合约的数据未接入。"));
  bindings["alt+k"] = chartOnly(() => setNotice("股票除权/复权未接入。"));
  return bindings;
}

export function KlineWorkbench() {
  const bars = () => klineChartBars();
  // The branch is a value of its own, so that a new window keeps the chart mounted.
  const chartView = computed(() => {
    if (chartPage() === "分时图" && klineTimeshareDays().length > 0) return "timeshare";
    if (klineHistoryPeriod() === "Tick" && tickSeries().length > 0) return "tick";
    if (klineChartBars().length > 0) return "kline";
    return historyQueryState() === "加载中" ? "loading" : "empty";
  });
  effect(() => {
    const period = klineHistoryPeriod();
    if (period === "分时") {
      if (chartPage() !== "分时图") chartPage.set("分时图");
      return;
    }
    if (chartPage() === "分时图") chartPage.set("K线图");
  });
  effect(() => {
    const symbol = klineSymbol();
    if (symbol) startLiveQuotes(chartLiveSymbols(symbol));
  });
  effect(() => {
    const symbol = klineSymbol();
    const period = klineHistoryPeriod();
    const count = klineAllBars().length;
    if (!symbol || !period || count === 0) return;
    void reloadAppliedFormulas();
  });
  void restoreTimeshareDayCount().catch((error) => setNotice(String(error)));
  keymap.bind(klineKeyBindings(), { when: "notEditing", overFocused: true });
  return (
    <View class="relative min-h-0 flex-1 flex-col bg-background">
    <View class="min-h-0 flex-1 flex-row bg-background">
      <ChartSideTabs />
      {chartPage() === "资讯链" ? (
        <NewsWorkbench />
      ) : chartPage() === "F10资料" ? (
        <F10Workbench />
      ) : (
    <View class="min-h-0 min-w-0 flex-1">
      <View class="min-h-0 min-w-0 flex-1 flex-row overflow-hidden">
      <View class="min-h-0 min-w-0 flex-1 overflow-hidden">
      <KlineChartMenu>
      <View
        class="h-full w-full min-h-0 min-w-0 flex-col bg-background"
        accessibilityLabel="本地K线主图"
        onWheel={(event) => {
          // A touchpad's sideways scroll, or Shift with the wheel, moves along the bars.
          const sideways = event.modifiers.shift ? event.delta.y : Math.abs(event.delta.x) > Math.abs(event.delta.y) ? event.delta.x : 0;
          if (sideways !== 0) {
            wheelPan(event.deltaMode === "lines" ? sideways * 24 : sideways);
            return;
          }
          if (event.delta.y === 0) return;
          const wheel = chartPage() === "分时图" ? options.get().timeshareWheel : options.get().wheel;
          if (wheel.startsWith("切换")) stepContract(event.delta.y < 0 ? -1 : 1);
          else zoomChart(event.delta.y < 0 ? "in" : "out");
        }}
      >
      {klineWarningOpen() ? (
        <View class="border-b border-border px-2 py-1">
          {Core.priceWarnings().length === 0 ? (
            <Text class="text-xs text-muted-foreground">暂无价格预警</Text>
          ) : (
            Core.priceWarnings().map((row) => (
              <Text class="text-xs text-foreground">{row.symbol} {row.name} {row.note}</Text>
            ))
          )}
        </View>
      ) : null}
      {chartView() === "timeshare" ? (
        <TimeshareChart />
      ) : chartView() === "tick" ? (
        <TickChart />
      ) : chartView() === "loading" ? (
        <Loading text={`${klineSymbol().toUpperCase()} ${klineHistoryPeriod()} 正在加载…`} />
      ) : chartView() === "empty" ? (
        <Empty
          title={chartPage() === "分时图" ? "分时图无本地数据" : "K线工作台"}
          detail={
            chartPage() === "分时图"
              ? klineTimeshareNote() || "本地分时历史尚未查询。没有真实分时记录时不绘制曲线，时间轴、价格轴和成交量保持为空。"
              : klineHistoryNote() || "暂无K线数据。"
          }
        />
      ) : (
        <View
          class="relative min-h-0 flex-1 flex-col overflow-visible"
          style={{ cursor: panning() ? "none" : drawingCursor() }}
          onLayout={(event) => chartRoot.set({ width: event.bounds.size.width, height: event.bounds.size.height })}
          onMouseMove={(event) => {
            trackPointer(event.position);
            if (paneResize() && (event.pressedButton === "left" || event.pressedButton == null)) {
              movePaneResize(event.pagePosition.y);
            }
          }}
          onMouseUp={() => stopPaneResize()}
          onMouseLeave={() => {
            setChartHover(null);
            chartHoverY.set(null);
            chartHoverPrice.set(null);
          }}
        >
          {crossVisible() ? (
            <View class="absolute z-10 w-px bg-[#d0d0d0]" style={{ left: chartCrossLeft() ?? 0, top: MAIN_TITLE_H, bottom: DATE_AXIS_H, pointerEvents: "none" }} />
          ) : null}
          {hoverVisible() ? <HoverQuoteBox /> : null}
          <View class="z-20 shrink-0 flex-row items-center gap-2 overflow-hidden pl-2" style={{ height: MAIN_TITLE_H }}>
            <Text class="text-xs text-[#d0d0d0]">{chartTitleText(quoteLookup(), displayCode())}</Text>
            <TitlePeriod />
            <View accessibilityLabel="主图指标菜单" onPress={() => toggleStudyMenu("main")}>
              <MenuName text={mainMenuTitle} />
            </View>
            <TitleParts parts={mainTitleParts} />
            {historyQueryState() === "加载中" ? <Text class="text-xs text-[#d8d800]">加载中…</Text> : null}
          </View>
          <View class="relative min-h-0 flex-1" style={{ paddingLeft: CHART_PAD_LEFT, paddingRight: CHART_PAD_RIGHT }}>
            <Canvas class="absolute inset-0" style={{ pointerEvents: "none" }} accessibilityLabel="K线画布" draw={paintMainPane} />
            <ChartNotes />
            <View
              class="absolute left-0 top-0 bottom-0 z-20"
              style={{ width: CHART_PAD_LEFT }}
              accessibilityLabel="纵坐标拖动"
              onPressDown={() => beginAxisDrag()}
              onPressUp={() => {
                if (!Core.leftButtonDown()) stopAxisDrag();
              }}
            />
            <AxisLabels
              bold
              ticks={() => {
                const { height } = plotSize();
                if (height <= 0 || !klineShowYAxis()) return [];
                const [yMin, yMax] = chartDomain();
                return mainTicks().map((price) => ({ y: priceToY(price, height, yMin, yMax), text: price.toFixed(quoteDecimals()) }));
              }}
            />
            <View
              class="relative h-full w-full"
              accessibilityLabel="本地K线主图"
              onPressDown={(event) => {
                if (pressDrawing(event.position)) panMoved = false;
                else beginChartPan();
              }}
              onMouseMove={(event) => {
                moveDrawing(event.position, event.pressedButton === "left");
                hoverMainPane(event.position);
              }}
              onMouseUp={(event) => void releaseDrawing(event.position)}
              onPressUp={(event) => {
                if (drawingBusy()) void releaseDrawing(event.position);
                else if (!Core.leftButtonDown()) stopChartPan();
              }}
              onPress={() => {
                if (panMoved || takesPress()) return;
                clickBeside();
                activatePane("main");
                if (klineRangeMode()) pickRangeBar(klineChartHoverIndex());
              }}
            >
              {chartHoverY() != null ? (
                <View class="absolute left-0 right-0 z-10 h-px bg-[#d0d0d0]" style={{ top: chartHoverY() ?? 0, pointerEvents: "none" }} />
              ) : null}
              {chartHoverPrice() != null && chartHoverY() != null ? (
                <Text class="absolute z-10 border border-[#f0f0f0] bg-[#000000] px-1 text-xs text-[#f0f0f0]" style={{ right: 2, top: Math.max(0, (chartHoverY() ?? 0) - 8), pointerEvents: "none" }}>
                  {(chartHoverPrice() ?? 0).toFixed(quoteDecimals())}
                </Text>
              ) : null}
              <View
                class="absolute inset-0"
                accessibilityLabel="画线手柄层"
                style={{ pointerEvents: "box-none" }}
                onLayout={(event) => {
                  plotSize.set({ width: event.bounds.size.width, height: event.bounds.size.height });
                  setKlinePlotWidth(event.bounds.size.width);
                }}
                onMouseLeave={() => {
                  chartHoverY.set(null);
                  chartHoverPrice.set(null);
                }}
              >
                {horizontalLineNodes(bars())}
                {warningLineNodes()}
                {pressureLineNodes(bars())}
                {limitLineNodes(bars())}
                {yearLineNodes(bars())}
                {daySplitNodes(bars())}
                {overnightBoxNodes(bars())}
                {gapNodes(bars())}
                {drawingLabelNodes(bars())}
              </View>
            </View>
          </View>
          {!klineEnlargeMain() ? klineSubPanes().map((pane, index) => <SubPane pane={pane} index={index} />) : null}
          {paneResize() ? (
            <View
              class="absolute inset-0 z-30"
              accessibilityLabel="调节副图高度"
              onMouseMove={(event) => {
                if (event.pressedButton === "left" || event.pressedButton == null) {
                  movePaneResize(event.pagePosition.y);
                }
              }}
              onMouseUp={() => stopPaneResize()}
              onPanEnd={() => stopPaneResize()}
            />
          ) : null}
          {klineShowXAxis() ? (
            <View
              class="relative z-10 shrink-0 bg-background"
              style={{ height: DATE_AXIS_H }}
              accessibilityLabel="日期轴"
              onLayout={(event) => axisWidth.set(event.bounds.size.width)}
              onPressDown={() => beginChartPan()}
              onPressUp={() => {
                if (!Core.leftButtonDown()) stopChartPan();
              }}
            >
              <View class="absolute right-0 top-0 h-px bg-[#be140a]" style={{ left: CHART_PAD_LEFT, pointerEvents: "none" }} />
              {visibleAxisMarks(bars(), axisWidth()).map((mark) => (
                <Text class="absolute top-0.5 text-xs text-[#808080]" style={{ left: mark.left, pointerEvents: "none" }}>{mark.label}</Text>
              ))}
              {crossVisible() ? (
                <Text class="absolute top-0 border border-[#f0f0f0] bg-[#000000] px-1 text-xs text-[#f0f0f0]" style={{ left: Math.max(0, Math.min(chartCrossLeft() ?? 0, axisWidth() - (periodSpanMinutes(klineHistoryPeriod()) > 0 ? 176 : 80))), pointerEvents: "none" }}>
                  {hoverAxisLabel(headerBar(bars()))}
                </Text>
              ) : null}
            </View>
          ) : null}
          <PeriodMenu top={MAIN_TITLE_H} />
          {openMenuPane() != null ? <StudyMenu pane={openMenuPane() ?? "main"} /> : null}
          {panning() ? (
            <Image
              src={handGrab}
              class="absolute z-50"
              accessibilityLabel="拖动光标"
              style={{ left: handAt().x - 16, top: handAt().y - 18, width: 32, height: 32, pointerEvents: "none" }}
            />
          ) : null}
        </View>
      )}
      </View>
      </KlineChartMenu>
      </View>
      {klineQuotePanelOpen() ? <QuoteSidePanel /> : null}
      </View>
      <IndexContribution />
    </View>
      )}
    </View>
    <If when={klineChartToolsOpen()}><DrawToolbox /></If>
    <If when={symbolPickerOpen()}><SymbolPicker /></If>
    <If when={klineDrawColorDialogOpen()}><DrawColorDialog /></If>
    <If when={klineDrawManagerOpen()}><DrawManagerDialog /></If>
    <If when={klineDrawPropsId() != null}><DrawPropsDialog /></If>
    </View>
  );
}
