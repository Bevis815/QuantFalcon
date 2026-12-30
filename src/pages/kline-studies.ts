// SPDX-License-Identifier: GPL-3.0-only
import { signal, untracked } from "nsh";
import {
  Core,
  type FormulaCommonIndexDto,
  type FormulaLibraryDetailDto,
  type FormulaLibraryEntryDto,
  type FormulaLineDto,
  type FormulaParamDto,
  type FormulaRunDto,
  type LiveTickDto,
} from "quantfalcon-native";
import { klineAllBars, klineHistoryPeriod, klineSymbol } from "../store";
import { klineChartStyle, klineMainOverlays, klineSubPanes, setKlineSubPane, toggleMainOverlay } from "./kline-chart-state";
import { setChartOverlay, setChartStudy, type ChartOverlay, type ChartStudy } from "../store";
import { indicatorParams } from "../menus/state";
import { setNotice } from "./trade-store";
import { activeHyperToolbar } from "./hyperliquid-toolbar";
import {
  hyperMainStudies, hyperStudyRevision, hyperStudyTarget, removeHyperStudy, setHyperStudy,
} from "./hyperliquid-indicators";

const MAIN_BUILTIN: Record<string, ChartOverlay | "K线"> = {
  K线图: "K线",
  只显示K线: "K线",
  均线: "均线",
  MA: "均线",
  MA组合: "均线",
  BOLL: "BOLL",
};

const SUB_BUILTIN: Record<string, ChartStudy | "CJL" | "CCL"> = {
  CJL: "CJL",
  成交量: "CJL",
  CCL: "CCL",
  CL: "CCL",
  持仓量: "CCL",
  MACD: "MACD",
  RSI: "RSI",
  KDJ: "KDJ",
  ATR: "ATR",
  CCI: "CCI",
};

let cachedLibrary: FormulaLibraryEntryDto[] | null = null;
let cachedCommon: FormulaCommonIndexDto[] | null = null;
let cachedGroups: string[] | null = null;
/** Counts changes of the library, so open lists of its groups and formulas follow them. */
const libraryRevision = signal(0);
export const klineFormulaByName = signal<Record<string, FormulaRunDto>>({});
export const klineStudyTarget = signal<"main" | number>("main");
export const klineStudyTargetPinned = signal(false);
export const formulaParamOverrides = (): Record<string, FormulaParamDto[]> => indicatorParams.get();
const MA_DEFAULTS = [5, 10, 20, 40, 60];
/** Periods of MA组合. A period of 0 draws no line. */
export function maPeriods(): number[] {
  const own = formulaParamOverrides()["MA组合"];
  return own ? own.map((param) => Math.round(param.default)).filter((period) => period > 0) : MA_DEFAULTS;
}

export function pinStudyTarget(target: "main" | number) {
  klineStudyTarget.set(target);
  klineStudyTargetPinned.set(true);
}

export function invalidateFormulaLibrary() {
  cachedLibrary = null;
  cachedCommon = null;
  cachedGroups = null;
  libraryRevision.set(untracked(libraryRevision) + 1);
}

export function formulaLibrary(): FormulaLibraryEntryDto[] {
  libraryRevision();
  if (cachedLibrary === null || cachedLibrary.length === 0) {
    try {
      cachedLibrary = Core.formulaLibrary();
    } catch {
      cachedLibrary = [];
    }
  }
  return cachedLibrary;
}

export function formulaCommonIndexes(): FormulaCommonIndexDto[] {
  if (cachedCommon === null) {
    try {
      cachedCommon = Core.formulaCommonIndexes();
    } catch {
      cachedCommon = [];
    }
  }
  return cachedCommon;
}

export function formulasOf(category: string): FormulaLibraryEntryDto[] {
  return formulaLibrary().filter((entry) => entry.category === category);
}

export function commonFormulasOf(category: string): FormulaLibraryEntryDto[] {
  const names = formulaCommonIndexes().find((row) => row.category === category)?.names ?? [];
  const entries = formulasOf(category);
  if (names.length === 0) return [];
  return names.flatMap((name) => {
    const entry = entries.find(
      (item) => item.name === name || item.file.replace(/\.XTRD$/i, "") === name,
    );
    return entry ? [entry] : [];
  });
}

const SYSTEM_CATEGORIES = ["K线形态", "趋势分析", "摆动分析", "量仓分析", "编写示例", "其他"];

/** Every group in display order, those without formulas included. */
export function formulaGroups(): string[] {
  libraryRevision();
  if (cachedGroups === null) {
    try {
      cachedGroups = Core.formulaGroups();
    } catch {
      cachedGroups = [...SYSTEM_CATEGORIES, "自编"];
    }
  }
  return cachedGroups;
}

export const isSystemCategory = (name: string) => SYSTEM_CATEGORIES.includes(name);

export function userCategories(): string[] {
  return [...new Set(formulaLibrary().map((entry) => entry.category))].filter((name) => !SYSTEM_CATEGORIES.includes(name));
}

/** Names of the user's formulas that draw on the main chart (`1`) or in a pane of their own (`0`). */
export function userStudies(property: 0 | 1): string[] {
  const own = userCategories();
  return formulaLibrary().filter((entry) => own.includes(entry.category) && entry.property === property).map((entry) => entry.name);
}

export function libraryEntry(name: string): FormulaLibraryEntryDto | undefined {
  return formulaLibrary().find((item) => item.name === name || item.file.replace(/\.XTRD$/i, "") === name);
}

/** The parameters a formula runs with: the user's own, else those it was written with. */
export function boundParams(detail: FormulaLibraryDetailDto): FormulaParamDto[] {
  const override = formulaParamOverrides()[detail.name];
  if (!override) return detail.params;
  return detail.params.map((param) => {
    const found = override.find((item) => item.name === param.name);
    return found ? { ...param, default: found.default } : param;
  });
}

/** Last bar each formula sound was played for, by contract, period, formula and statement. */
const soundedBars = new Map<string, number>();

/** `条件,SOUND('A')`: plays once when the condition starts to hold on the newest bar. A chart just opened stays silent. */
function playFormulaSounds(chart: string, name: string, { times, lines }: FormulaRunDto) {
  const newest = times[times.length - 1] ?? 0;
  lines.forEach((line, index) => {
    if (!line.style.startsWith("SOUND:")) return;
    const key = `${chart}|${name}|${index}`;
    const known = soundedBars.has(key);
    const value = line.values[line.values.length - 1];
    if (!Number.isFinite(value) || value === 0) {
      if (!known) soundedBars.set(key, 0);
      return;
    }
    if (soundedBars.get(key) === newest) return;
    soundedBars.set(key, newest);
    if (known) Core.playSound("default.wav");
  });
}

async function cacheFormula(name: string): Promise<boolean> {
  const entry = libraryEntry(name);
  if (!entry) {
    setNotice(`${name} 不在本地公式库。`);
    return false;
  }
  if (entry.encrypted) {
    setNotice(`${entry.name} 是加密公式，源码不可读。`);
    return false;
  }
  const symbol = klineSymbol();
  if (!symbol) {
    setNotice("尚未选择合约。");
    return false;
  }
  const detail = Core.formulaLibraryEntry(entry.category, entry.file);
  const period = klineHistoryPeriod();
  const run = await Core.runFormulaParams(symbol, period, detail.code, boundParams(detail));
  // The chart moved on while the formula ran; its own reload brings the right lines.
  if (symbol !== klineSymbol() || period !== klineHistoryPeriod()) return false;
  playFormulaSounds(`${symbol}|${period}`, entry.name, run);
  klineFormulaByName.set({ ...klineFormulaByName(), [entry.name]: run });
  return true;
}

let reloading = false;
let reloadAgain = false;
/** When the last run ended and how long it took. */
let reloadedAt = 0;
let reloadCost = 0;

/** Runs the applied formulas over the bars on screen. A call during a run starts one more run after it. */
export async function reloadAppliedFormulas() {
  if (reloading) {
    reloadAgain = true;
    return;
  }
  reloading = true;
  try {
    do {
      reloadAgain = false;
      const began = Date.now();
      await runAppliedFormulas();
      reloadedAt = Date.now();
      reloadCost = reloadedAt - began;
    } while (reloadAgain);
  } finally {
    reloading = false;
  }
}

let followed: unknown[] = [];

/**
 * Body of an effect that keeps the applied formulas up to the chart. Other bars, formulas or
 * parameters run them at once. While only the newest bar moves they run once a second, and less
 * often when a run takes long, so that quotes do not keep the chart busy.
 */
export function followChartFormulas(): (() => void) | void {
  const bars = klineAllBars();
  const now = [
    klineSymbol(), klineHistoryPeriod(), bars.length, bars[0]?.timeUnix,
    klineMainOverlays(), klineSubPanes(), formulaParamOverrides(), libraryRevision(),
  ];
  const moved = now.some((value, index) => value !== followed[index]);
  followed = now;
  if (!klineSymbol() || !klineHistoryPeriod() || bars.length === 0) return;
  if (moved) {
    untracked(() => void reloadAppliedFormulas());
    return;
  }
  // A run under way counts as not due: asking now would start the next one right behind it.
  const due = () => (reloading ? 1000 : Math.max(0, reloadedAt + Math.max(1000, reloadCost * 3) - Date.now()));
  let timer: ReturnType<typeof setTimeout>;
  const arm = () => {
    timer = setTimeout(() => {
      if (due() > 0) arm();
      else void reloadAppliedFormulas();
    }, due());
  };
  arm();
  return () => clearTimeout(timer);
}

async function runAppliedFormulas() {
  const names = [...new Set([...klineMainOverlays(), ...klineSubPanes()])];
  for (const name of names) {
    if (name === "均线" || name === "MA" || name === "无") continue;
    const builtin = Boolean(MAIN_BUILTIN[name] || SUB_BUILTIN[name]);
    if (builtin && !formulaParamOverrides()[name]) continue;
    try {
      await cacheFormula(name);
    } catch (error) {
      setNotice(String(error));
    }
  }
}

function chartStyleOf(name: string): "K线" | "竹线" | "宝塔线" | "收盘线" | null {
  if (name === "K线图" || name === "K线" || name === "只显示K线") return "K线";
  if (name === "竹线" || name === "BAR") return "竹线";
  if (name === "宝塔线" || name === "TOWER") return "宝塔线";
  if (name === "收盘线" || name === "CLOSE") return "收盘线";
  return null;
}

function canLoadStudy(name: string) {
  if (chartStyleOf(name) || MAIN_BUILTIN[name] || SUB_BUILTIN[name]) return true;
  const entry = libraryEntry(name);
  if (!entry) {
    setNotice(`${name} 不在本地公式库。`);
    return false;
  }
  if (entry.encrypted) {
    setNotice(`${entry.name} 是加密公式，源码不可读。`);
    return false;
  }
  return true;
}

/** Indicators of the Tick chart: a line over the price (`CLOSE` for none) and the pane below. */
export const tickMainStudy = signal("WTD");
export const tickSubStudy = signal("CJL");
export const tickStudyLines = signal<Record<string, FormulaLineDto[]>>({});
let tickCommon: FormulaCommonIndexDto[] | null = null;
let tickBusy = false;
let tickNext: LiveTickDto[] | null = null;

/** What the Tick chart's two menus list. */
export function tickMenuNames(pane: "main" | "sub"): string[] {
  const rows = (tickCommon ??= Core.tickCommonIndexes());
  const wanted = pane === "main" ? ["K线形态", "趋势分析"] : ["量仓分析", "摆动分析"];
  return wanted.flatMap((category) => rows.find((row) => row.category === category)?.names ?? []);
}

/** Runs both indicators over the ticks on screen. Of overlapping calls the newest one runs last. */
export async function reloadTickStudies(ticks: LiveTickDto[]) {
  tickNext = ticks;
  if (tickBusy) return;
  tickBusy = true;
  try {
    while (tickNext) {
      const current: LiveTickDto[] = tickNext;
      tickNext = null;
      const lines: Record<string, FormulaLineDto[]> = {};
      for (const name of current.length > 0 ? [tickMainStudy(), tickSubStudy()] : []) {
        const entry = name === "CLOSE" || name === "CJL" ? undefined : libraryEntry(name);
        if (!entry || entry.encrypted) continue;
        try {
          const detail = Core.formulaLibraryEntry(entry.category, entry.file);
          lines[name] = await Core.runTickFormula(klineSymbol(), current, detail.code, boundParams(detail));
        } catch (error) {
          setNotice(`${name}：${String(error)}`);
        }
      }
      tickStudyLines.set(lines);
    }
  } finally {
    tickBusy = false;
  }
}

function applyTickStudy(name: string, pane: "main" | number) {
  const study = name === "MA组合" || name === "均线" ? "MA" : name;
  const entry = libraryEntry(study);
  if (!entry || entry.encrypted) {
    setNotice(entry ? `${name} 是加密公式，源码不可读。` : `${name} 不在本地公式库。`);
    return;
  }
  (pane === "main" ? tickMainStudy : tickSubStudy).set(study);
}

function applyHyperStudy(name: string, pane: "main" | number, replace: boolean) {
  if (!canLoadStudy(name)) return;
  const style = chartStyleOf(name);
  if (style) {
    klineChartStyle.set(style);
    if (name === "只显示K线") hyperMainStudies.set([]);
    return;
  }
  const target = pane === "main" ? "main" : pane <= 0 ? 0 : 1;
  const entry = libraryEntry(name);
  const builtin = Boolean(MAIN_BUILTIN[name] || SUB_BUILTIN[name]);
  setHyperStudy(builtin ? name : entry?.name ?? name, target, replace);
  hyperStudyRevision.set(hyperStudyRevision() + 1);
}

export async function replaceChartStudy(name: string, pane: "main" | number) {
  if (activeHyperToolbar()) return applyHyperStudy(name, pane, true);
  if (klineHistoryPeriod() === "Tick") return applyTickStudy(name, pane);
  if (!canLoadStudy(name)) return;
  if (pane === "main" && !chartStyleOf(name)) {
    klineMainOverlays.set([]);
    setChartOverlay("无");
  }
  await applyChartStudy(name, pane);
}

export async function applyChartStudy(name: string, pane: "main" | number = activeHyperToolbar() ? hyperStudyTarget() : klineStudyTarget()) {
  if (activeHyperToolbar()) return applyHyperStudy(name, pane, false);
  if (klineHistoryPeriod() === "Tick") return applyTickStudy(name, pane);
  const style = chartStyleOf(name);
  if (style) {
    klineChartStyle.set(style);
    if (name === "只显示K线") {
      klineMainOverlays.set([]);
      setChartOverlay("无");
    }
    setNotice(style === "K线" && name === "只显示K线" ? "已只显示K线" : `已切换为${style}`);
    return;
  }

  const builtinMain = MAIN_BUILTIN[name];
  if (pane === "main" && (builtinMain === "均线" || (builtinMain === "BOLL" && !formulaParamOverrides()[name]))) {
    setChartOverlay(builtinMain);
    if (!klineMainOverlays().includes(name === "MA" || name === "MA组合" ? "均线" : name)) {
      toggleMainOverlay(name === "MA" || name === "MA组合" ? "均线" : name);
    }
    return;
  }

  const builtinSub = SUB_BUILTIN[name];
  if (typeof pane === "number" && builtinSub && !formulaParamOverrides()[libraryEntry(name)?.name ?? name]) {
    const paneName = builtinSub === "CJL" || builtinSub === "CCL" ? builtinSub : name;
    setKlineSubPane(pane, paneName);
    if (builtinSub !== "CJL" && builtinSub !== "CCL") setChartStudy(builtinSub);
    return;
  }

  if (pane === "main" && builtinSub) {
    try {
      if (!(await cacheFormula(name === "成交量" ? "CJL" : name === "持仓量" ? "CCL" : name))) return;
      const overlay = libraryEntry(name)?.name ?? name;
      if (!klineMainOverlays().includes(overlay)) toggleMainOverlay(overlay);
      setNotice(`已加载主图指标 ${overlay}`);
    } catch (error) {
      setNotice(String(error));
    }
    return;
  }

  try {
    if (!(await cacheFormula(name))) return;
    const entry = libraryEntry(name);
    const overlay = entry?.name ?? name;
    if (pane === "main") {
      if (!klineMainOverlays().includes(overlay)) toggleMainOverlay(overlay);
    } else {
      setKlineSubPane(pane, overlay);
    }
    setNotice(`已加载指标 ${overlay}`);
  } catch (error) {
    setNotice(String(error));
  }
}

export function removeChartStudy(name: string, pane: "main" | number) {
  if (activeHyperToolbar()) {
    removeHyperStudy(name, pane);
    return;
  }
  if (pane === "main") {
    const overlay = name === "MA" || name === "MA组合" ? "均线" : name;
    klineMainOverlays.set(klineMainOverlays().filter((item) => item !== overlay && item !== name));
    if (klineMainOverlays().length === 0) setChartOverlay("无");
    setNotice(`已删除主图指标 ${name}`);
    return;
  }
  const panes = [...klineSubPanes()];
  if (pane >= 0 && pane < panes.length) {
    panes[pane] = pane === 0 ? "CJL" : pane === 1 ? "CCL" : "MACD";
    klineSubPanes.set(panes);
  }
  setNotice(`已删除副图指标 ${name}`);
}

export async function applyFormulaParams(name: string, params: FormulaParamDto[]) {
  indicatorParams.set({ ...formulaParamOverrides(), [name]: params });
  if (activeHyperToolbar()) {
    hyperStudyRevision.set(hyperStudyRevision() + 1);
    return;
  }
  // The chart works out MA组合 by itself, and the Tick chart runs again with the new parameters.
  if (klineHistoryPeriod() === "Tick" || (name === "MA组合" && klineMainOverlays().includes("均线"))) return;
  const onMain = klineMainOverlays().includes(name);
  const pane = klineSubPanes().findIndex((item) => item === name);
  if (onMain) await applyChartStudy(name, "main");
  else if (pane >= 0) await applyChartStudy(name, pane);
  else await cacheFormula(name);
}

const NO_RUN: FormulaRunDto = { times: [], lines: [] };

/** The runs of the formulas on the main pane, in the order they were added. */
export function overlayFormulaRuns(): FormulaRunDto[] {
  const cache = klineFormulaByName();
  return klineMainOverlays().flatMap((name) => cache[name] ?? []);
}

export function paneFormulaRun(name: string): FormulaRunDto {
  return klineFormulaByName()[name] ?? NO_RUN;
}

export function paneFormulaLines(name: string): FormulaLineDto[] {
  return paneFormulaRun(name).lines;
}
