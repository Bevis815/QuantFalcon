// SPDX-License-Identifier: GPL-3.0-only
import { signal } from "nsh";
import { Core, type ContractLookupDto } from "quantfalcon-native";
import { addSymbolsToWatchlist, liveQuoteNote, loadLocalHistory, rememberBrowse, setHistoryPeriod, setMonitorSymbols, setWorkspace } from "../store";
import { klineChartPage } from "../pages/kline-chart-state";
import { LIVE_BOARD_LIMIT } from "../pages/quote-board";
import { setNotice } from "../pages/trade-store";
import { addRunDay, fire, holds, ruleText, type MarketSample, type Rule } from "./alert-engine";
import {
  alertRecords,
  alerts,
  options,
  radarRecords,
  radars,
  runDays,
  statusQuotes,
  type AlertRecord,
  type MarketRadar,
  type TriggerMode,
} from "./state";

const RADAR_MS = 2000;
const REPEAT_MS = 10_000;
const RECORD_LIMIT = 500;

export function stamp(date = new Date()): string {
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())} ${pad(date.getHours())}:${pad(date.getMinutes())}:${pad(date.getSeconds())}`;
}

export function lookup(symbol: string): ContractLookupDto | null {
  try {
    const row = Core.lookupContract(symbol);
    return row.resolved ? row : null;
  } catch {
    return null;
  }
}

const number = (text: string) => Number(text) || 0;

export function sampleOf(row: ContractLookupDto): MarketSample {
  return {
    last: number(row.last),
    high: number(row.high),
    low: number(row.low),
    base: number(row.previousSettlement) || number(row.previousClose),
    riseLimit: number(row.riseLimit),
    fallLimit: number(row.fallLimit),
    bidVolume: number(row.bidVolume),
    askVolume: number(row.askVolume),
    trade: number(row.deltaVolume),
    volume: number(row.volume),
    openInterest: number(row.openInterest),
    // The feed sends 速涨 as a ratio.
    speed: number(row.speed) * 100,
  };
}

/** What a radar can cover. Each range is a board page, an option market or a stock group. */
const FUTURES: Record<string, string> = {
  郑州商品: "郑商所",
  上海能源: "上能INE",
  大连商品: "大商所",
  广州期货: "广期所",
  上期所: "上期所",
  中金所: "中金所",
};
const MARKETS: Record<string, string> = { 郑州商品: "CZCE", 上海能源: "INE", 大连商品: "DCE", 广州期货: "GFEX", 上期所: "SHFE", 中金所: "CFFEX" };
const OPTION_MARKETS = ["郑州期权", "能源期权", "大连期权", "广州期权", "上海期权", "中金期权", "上证期权", "深证期权"];
const STOCK_GROUPS = ["主板", "创业板", "科创板", "北证A股"];
/** Tabs of a futures page that repeat its contracts or list related markets. */
const NOT_PRODUCTS = ["主力", "加权", "主连", "外盘关联", "现货", "相关市场", "ETF基金", "TAS"];

export function radarRanges(tab: string): string[] {
  if (tab === "期权范围") return OPTION_MARKETS;
  if (tab === "股票范围") return STOCK_GROUPS;
  try {
    const abroad = Core.quotePages("外盘").map((page) => page.label);
    return [...Object.keys(FUTURES), ...abroad.filter((page) => Core.quoteTabs("外盘", page).some((item) => item.label === "主力"))];
  } catch {
    return Object.keys(FUTURES);
  }
}

export const productOf = (symbol: string) => symbol.replace(/\d.*$/, "").toUpperCase();

function rangeContracts(range: string, mainOnly: boolean): ContractLookupDto[] {
  if (OPTION_MARKETS.includes(range)) return Core.optionMainContracts(0).filter((row) => row.market === range);
  if (STOCK_GROUPS.includes(range)) return Core.quoteContracts("股票", "国内股票", range);
  const category = FUTURES[range] ? "期货" : "外盘";
  const page = FUTURES[range] ?? range;
  const market = MARKETS[range];
  const rows = market ? Core.mainFuturesContracts(0).filter((row) => row.market === market) : Core.quoteContracts(category, page, "主力");
  if (mainOnly) return rows;
  for (const tab of Core.quoteTabs(category, page)) {
    if (rows.length >= LIVE_BOARD_LIMIT) break;
    if (!NOT_PRODUCTS.includes(tab.label)) rows.push(...Core.quoteContracts(category, page, tab.label));
  }
  return rows;
}

/** Contracts a radar watches, main contracts first. */
export function radarSymbols(radar: MarketRadar): string[] {
  const exclude = radar.exclude.map((item) => item.trim().toUpperCase()).filter(Boolean);
  const found = new Set<string>();
  for (const range of radar.ranges) {
    try {
      for (const row of rangeContracts(range, radar.mainOnly)) {
        const symbol = row.symbol.toUpperCase();
        if (!exclude.includes(symbol) && !exclude.includes(productOf(symbol))) found.add(row.symbol);
      }
    } catch {
      // A range without local contracts adds nothing.
    }
  }
  return [...found];
}

const previous = new Map<string, MarketSample>();
const radarBefore = new Map<string, MarketSample>();
const radarFired = new Map<string, Set<string>>();
const lastRang = new Map<string, number>();
let radarDay = "";
let radarAt = 0;
let radarList: { radar: MarketRadar; symbols: string[] }[] = [];
let minuteAt = 0;
let cpuBusy = 0;
let cpuSamples = 0;
let wasConnected = false;
/** The latest goings-off, shown in the 预警 window. */
export const popupRows = signal<AlertRecord[]>([]);

/** Tells the quote channel which contracts the alerts, radars and status bar need. */
export function syncMonitor() {
  radarList = radars.get().map((radar) => ({ radar, symbols: radarSymbols(radar) }));
  setMonitorSymbols(
    [...statusQuotes.get().map((row) => row.symbol), ...alerts.get().map((row) => row.symbol)],
    radarList.flatMap((item) => item.symbols),
  );
}

function hits(key: string, rules: Rule[], now: MarketSample, before: MarketSample | undefined, fired: Set<string>, mode: TriggerMode) {
  if (mode !== "always") return fire(rules, now, before, fired, mode);
  return rules.filter((rule) => {
    if (!holds(rule, now, before)) return false;
    const id = `${key}|${rule.kind}`;
    if (Date.now() - (lastRang.get(id) ?? 0) < REPEAT_MS) return false;
    lastRang.set(id, Date.now());
    return true;
  });
}

function report(target: typeof alertRecords, found: AlertRecord[], sound: string) {
  target.set([...found.slice().reverse(), ...target.get()].slice(0, RECORD_LIMIT));
  if (sound) Core.playSound(sound);
  const latest = found[found.length - 1];
  setNotice(`预警触发：${latest.name} ${latest.text}`);
  if (options.get().alertPopup) popupRows.set([...found.slice().reverse(), ...popupRows()].slice(0, 100));
}

function checkAlerts() {
  const list = alerts.get();
  if (list.length === 0) return;
  let changed = false;
  const next = list.map((alert) => {
    const row = lookup(alert.symbol);
    if (!row) return alert;
    const now = sampleOf(row);
    const key = `alert${alert.id}`;
    const before = previous.get(key);
    if (now.last > 0) previous.set(key, now);
    const found = hits(key, alert.rules, now, before, new Set(alert.fired), alert.trigger);
    if (found.length === 0) return alert;
    report(
      alertRecords,
      found.map((rule) => ({ time: stamp(), symbol: row.symbol, name: alert.name, text: `${ruleText(rule)}，最新 ${row.last}${alert.note ? `（${alert.note}）` : ""}` })),
      alert.sound,
    );
    if (alert.trigger !== "once") return alert;
    changed = true;
    return { ...alert, fired: [...alert.fired, ...found.map((rule) => rule.kind)] };
  });
  if (changed) alerts.set(next);
}

function checkRadars() {
  if (radarList.length === 0 || Date.now() < radarAt) return;
  radarAt = Date.now() + RADAR_MS;
  const today = stamp().slice(0, 10);
  if (today !== radarDay) {
    radarDay = today;
    radarFired.clear();
    radarBefore.clear();
  }
  const samples = new Map<string, { row: ContractLookupDto; now: MarketSample }>();
  for (const { radar, symbols } of radarList) {
    const found: AlertRecord[] = [];
    for (const symbol of symbols) {
      let item = samples.get(symbol);
      if (!item) {
        const row = lookup(symbol);
        if (!row) continue;
        item = { row, now: sampleOf(row) };
        samples.set(symbol, item);
      }
      const key = `radar${radar.id}|${symbol}`;
      const fired = radarFired.get(key) ?? new Set<string>();
      for (const rule of hits(key, radar.rules, item.now, radarBefore.get(symbol), fired, radar.trigger)) {
        fired.add(rule.kind);
        found.push({ time: stamp(), symbol, name: item.row.name || symbol, text: `${ruleText(rule)}，最新 ${item.row.last}` });
      }
      radarFired.set(key, fired);
    }
    if (found.length) report(radarRecords, found, radar.sound);
  }
  for (const [symbol, item] of samples) if (item.now.last > 0) radarBefore.set(symbol, item.now);
}

function measureRun() {
  const connected = liveQuoteNote().startsWith("行情已连接");
  // The server now and then refuses a repeated login and accepts the next one: not a network failure.
  const drop = wasConnected && !connected && !liveQuoteNote().startsWith("登录被服务器拒绝");
  wasConnected = connected;
  const cpu = Core.cpuPercent();
  if (cpu >= 0) {
    cpuSamples++;
    if (cpu > 50) cpuBusy++;
  }
  const day = stamp().slice(0, 10);
  if (drop) runDays.set(addRunDay(runDays.get(), day, { drops: 1 }));
  if (!minuteAt) minuteAt = Date.now() + 60_000;
  if (Date.now() < minuteAt) return;
  minuteAt = Date.now() + 60_000;
  runDays.set(addRunDay(runDays.get(), day, { minutes: 1, cpuMinutes: cpuBusy * 2 > cpuSamples ? 1 : 0 }));
  cpuBusy = 0;
  cpuSamples = 0;
}

let measureAt = 0;
/** Called after every quote refresh. */
export function monitorTick() {
  checkAlerts();
  checkRadars();
  if (Date.now() < measureAt) return;
  measureAt = Date.now() + 1000;
  measureRun();
}

/** A changed alert starts over: its first new quote is a first sample again. */
export function forgetAlert(id: number) {
  previous.delete(`alert${id}`);
}

export function saveAlerts(next: ReturnType<typeof alerts.get>) {
  alerts.set(next);
  syncMonitor();
  if (options.get().warnToWatch && next.length) void addSymbolsToWatchlist(next.map((row) => row.symbol));
}

export function saveRadars(next: MarketRadar[]) {
  radars.set(next);
  syncMonitor();
}

export function openContract(symbol: string) {
  rememberBrowse(symbol);
  klineChartPage.set("K线图");
  setWorkspace("kline");
  setHistoryPeriod("日线");
  void loadLocalHistory(symbol);
}
