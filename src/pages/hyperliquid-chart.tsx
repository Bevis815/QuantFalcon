// SPDX-License-Identifier: GPL-3.0-only
import { cleanup, computed, effect, keymap, pixelRatio, Scroll, signal, untracked, View, type CanvasRenderingContext2D } from "nsh";
import { Core, type FormulaLineDto, type HistoryBarDto } from "quantfalcon-native";
import { MenuName, popupColumns, popupHeight, TitlePopup } from "./chart-title";
import {
  hyperFormulaTitle, hyperFormulaValues, hyperFormulaViews, hyperMainStudies, hyperStudyEntryName,
  hyperStudyRevision, hyperStudyTarget, hyperSubStudies, normalizeHyperStudy, type HyperStudyPane,
} from "./hyperliquid-indicators";
import { indicatorOverlayOpen, openIndicatorParams } from "./indicator-dialogs";
import { Menu, type MenuItem } from "nsh/desktop";
import { createHyperDrawings } from "./hyperliquid-drawings";
import { hyperChartController, hyperRange, type HyperChartAction } from "./hyperliquid-toolbar";
import { addDrawing, cancelDrawing, currentWorkspace, klineDrawings, klineDrawTool, klineSelectedDrawingId, removeSelectedDrawing, selectDrawing, setDrawTool, type DrawTool } from "../store";
import { shiftDrawing } from "../drawing-shapes";
import { lockedDrawings } from "../menus/state";
import { Canvas, Text } from "../ui/localized";
import { bandCenterX, bandStep, nearestBandIndex, priceToY, yDomainForChart, yToPrice } from "../chart-geom";
import { maAlgorithm } from "../menus/state";
import {
  boundParams, commonFormulasOf, formulaLibrary, formulaParamOverrides, libraryEntry, maPeriods,
  removeChartStudy, replaceChartStudy, userCategories, userStudies,
} from "./kline-studies";
import {
  klineChartStyle, klineChartToolsOpen, klineDrawManagerOpen, klineDrawPropsId, klineHideDrawings, klineHideMainIndicators, klineShowSwingPrices,
  klineShowXAxis, klineShowXGrid, klineShowYAxis, klineShowYGrid,
} from "./kline-chart-state";
import { swingLabels } from "./kline-swing";
import {
  averageBy, CHART, CHART_FONT, clipTo, FORMULA_LINE_COLORS, hairline, mainPriceTicks,
  formulaStick, paintBamboo, paintBars, paintCandles, paintFormulas, paintGridColumns, paintGridRows,
  paintPaneBorder, paintSeries, paintText, paintTower, strokePoints, strokeSegment, studyTicks,
  volumeBars, volumeTicks, type PaneFrame,
} from "./kline-paint";

export type HL = Record<string, any>;

/** Round a decimal string for display without converting financial values to binary floats. */
export function fmt(value: unknown, digits = 2, suffix = ""): string {
  if (value === null || value === undefined || value === "") return "--";
  const raw = String(value);
  const match = /^(-?)(\d+)(?:\.(\d+))?$/.exec(raw);
  if (!match) return raw;
  const negative = match[1] === "-";
  const fraction = match[3] ?? "";
  let whole = match[2];
  let frac = fraction.slice(0, digits).padEnd(digits, "0");
  if ((fraction[digits] ?? "0") >= "5") {
    const combined = (BigInt(whole + frac) + 1n).toString().padStart(digits + 1, "0");
    whole = digits ? combined.slice(0, -digits) : combined;
    frac = digits ? combined.slice(-digits) : "";
  }
  whole = whole.replace(/^0+(?=\d)/, "");
  frac = frac.replace(/0+$/, "");
  const zero = whole === "0" && frac === "";
  return `${negative && !zero ? "-" : ""}${whole}${frac ? "." + frac : ""}${suffix}`;
}

export function price(value: unknown): string {
  if (value === null || value === undefined || value === "") return "--";
  const raw = String(value).replace("-", "");
  const integer = raw.split(".")[0].replace(/^0+/, "");
  if (integer.length >= 5) return fmt(value, 2);
  if (integer.length > 0) return fmt(value, Math.max(2, 6 - integer.length));
  const fraction = raw.split(".")[1] ?? "";
  const leading = fraction.match(/^0*/)?.[0].length ?? 0;
  return fmt(value, Math.min(12, leading + 5));
}

export function compact(value: unknown): string {
  if (value === null || value === undefined || value === "") return "--";
  const raw = String(value);
  const negative = raw.startsWith("-");
  const unsigned = negative ? raw.slice(1) : raw;
  const [whole, fraction = ""] = unsigned.split(".");
  if (!/^\d+$/.test(whole)) return raw;
  const shift = (n: number, unit: string) => {
    const cut = whole.length - n;
    return fmt(`${negative ? "-" : ""}${whole.slice(0, cut)}.${whole.slice(cut)}${fraction}`, 2) + unit;
  };
  if (whole.length > 8) return shift(8, "亿");
  if (whole.length > 4) return shift(4, "万");
  return fmt(value, 2);
}

export function tone(value: unknown): string {
  if (value === null || value === undefined || value === "") return "text-[#777777]";
  const s = String(value);
  if (/^-?0*(?:\.0*)?$/.test(s)) return "text-sidebar-foreground";
  return s.startsWith("-") ? "text-down" : "text-up";
}

export function utc(value: unknown, full = false): string {
  if (typeof value !== "number" || !value) return "--";
  const iso = new Date(value).toISOString();
  return full ? `${iso.slice(0, 10)} ${iso.slice(11, 19)}` : iso.slice(11, 19);
}

const DAY = 86400000;
const LEFT = 80;
const numeric = (v: unknown): string => price(Number.isFinite(Number(v)) ? Number(v).toFixed(12) : null);

function volumeText(v: number): string {
  if (!Number.isFinite(v)) return "--";
  return compact(v.toFixed(8));
}

function timeText(t: number, interval: string, full = false): string {
  const iso = new Date(t).toISOString();
  if (interval === "1M") return full ? iso.slice(0, 10) : iso.slice(0, 7).replace("-", "/");
  if (["1d", "3d", "1w"].includes(interval)) return iso.slice(0, 10).replaceAll("-", "/");
  if (full) return `${iso.slice(0, 10).replaceAll("-", "/")} ${iso.slice(11, 16)} UTC`;
  return `${iso.slice(5, 10).replace("-", "/")} ${iso.slice(11, 16)}`;
}

const PERIOD_NAMES: Record<string, string> = {
  timeshare: "分时", "1m": "1分钟", "3m": "3分钟", "5m": "5分钟", "10m": "10分钟", "15m": "15分钟", "30m": "30分钟",
  "1h": "1小时", "2h": "2小时", "3h": "3小时", "4h": "4小时", "8h": "8小时", "12h": "12小时",
  "1d": "日线", "3d": "3日", "1w": "周线", "1M": "月线",
};

export interface HyperChartMenu {
  watched: () => boolean;
  toggleWatch: () => void;
  alert: (price?: string) => void;
  alerts: () => HL[];
  setInterval: (interval: string) => void;
  back: () => void;
  step: (delta: number) => void;
  openContract: (symbol: string) => void;
  refresh: () => void;
  panelOpen: () => boolean;
  togglePanel: () => void;
  openTab: (tab: string) => void;
}

export function HyperChart(props: { detail: () => HL | null; onOlder?: () => void; menu?: HyperChartMenu }) {
  const enlargeMain = signal(false);
  const verticalScale = signal(1);
  const includeOverlays = signal(true);
  const showAlerts = signal(true);
  const showDaySplit = signal(false);
  const size = signal({ width: 0, height: 0 });
  const zoom = signal<number | null>(null);
  const pan = signal<{ key: string; endTime: number } | null>(null);
  const hover = signal<{ x: number; y: number } | null>(null);
  const lockedCount = signal<{ key: string; count: number } | null>(null);
  let drag: {
    key: string; x: number; endTime: number; screenX: number; polling: boolean;
    step: number; lastDelta: number;
  } | null = null;
  let dragTimer: ReturnType<typeof setInterval> | null = null;
  let pendingPan: {
    key: string; first: number; endTime: number; bars: number; visible: number; started: number;
  } | null = null;
  let pendingTimer: ReturnType<typeof setInterval> | null = null;
  let olderRequest: { key: string; first: number; at: number } | null = null;

  const endIndex = (all: HL[], endTime: number) => {
    let lo = 0, hi = all.length;
    while (lo < hi) {
      const mid = (lo + hi) >>> 1;
      if (all[mid].t > endTime) hi = mid;
      else lo = mid + 1;
    }
    return lo;
  };

  const seriesKey = () => {
    const d = props.detail();
    return d ? `${d.instrument?.symbol ?? ""}|${d.interval}` : "";
  };

  const studyMenu = signal<HyperStudyPane | null>(null);
  const moreStudies = signal(false);
  const moreCategory = signal("趋势分析");
  type FormulaResult = { key: string; times: number[]; results: Record<string, { lines?: FormulaLineDto[]; error?: string }> };
  const formulas = signal<FormulaResult>({ key: "", times: [], results: {} });

  const customStudy = (name: string, pane: HyperStudyPane) => {
    if (pane === "main" && (name === "均线" || name === "MA")) return false;
    if (pane !== "main" && (name === "CJL" || name === "CCL")) return false;
    if (pane === 1 && name === "MACD" && !formulaParamOverrides()["MACD"]) return false;
    return true;
  };

  let previousFormulaRequest: {
    candles: HL[]; oi: unknown; metadata: string;
    value: { key: string; payload: { symbol: string; interval: string; indicators: { name: string; category: string; file: string; params: { name: string; default: number }[] }[] }; signature: string };
  } | null = null;
  const formulaRequest = computed(() => {
    const d = props.detail();
    if (!d || d.interval === "timeshare" || !(d.candles ?? []).length) return null;
    const names = new Set<string>();
    for (const name of hyperMainStudies()) if (customStudy(name, "main")) names.add(name);
    hyperSubStudies().forEach((name, i) => { if (customStudy(name, i as 0 | 1)) names.add(name); });
    if (!names.size) return null;
    const indicators = [...names].map((name) => {
      const entry = libraryEntry(hyperStudyEntryName(name));
      let params: { name: string; default: number }[] = [];
      if (entry && !entry.encrypted) {
        try {
          params = boundParams(Core.formulaLibraryEntry(entry.category, entry.file)).map((p) => ({ name: p.name, default: p.default }));
        } catch {
          params = [];
        }
      }
      return { name, category: entry?.category ?? "", file: entry?.file ?? "", params };
    });
    const candles: HL[] = d.candles;
    const payload = { symbol: String(d.instrument?.symbol ?? ""), interval: d.interval as string, indicators };
    const key = `${payload.symbol}|${payload.interval}`;
    const revision = hyperStudyRevision();
    const oi = d.oiHistory ?? [];
    const metadata = JSON.stringify([payload, revision]);
    const previous = previousFormulaRequest;
    if (previous && previous.candles === candles && previous.oi === oi && previous.metadata === metadata) return previous.value;
    const signature = JSON.stringify([
      payload,
      candles.map((c) => [c.t, c.o, c.h, c.l, c.c, c.v]),
      oi,
      revision,
    ]);
    const value = { key, payload, signature };
    previousFormulaRequest = { candles, oi, metadata, value };
    return value;
  }, { equals: (a, b) => a === b || (!!a && !!b && a.signature === b.signature) });

  let formulaBusy = false;
  let formulaQueued = false;
  let lastFormulaSignature = "";
  let formulaDisposed = false;
  const loadFormulas = async () => {
    if (formulaDisposed) return;
    if (formulaBusy) {
      formulaQueued = true;
      return;
    }
    const request = untracked(formulaRequest);
    if (!request) {
      lastFormulaSignature = "";
      return;
    }
    if (request.signature === lastFormulaSignature) return;
    lastFormulaSignature = request.signature;
    formulaBusy = true;
    try {
      const raw = await Core.hyperliquid("indicators", JSON.stringify(request.payload));
      const result = JSON.parse(raw);
      if (!formulaDisposed) formulas.set({ key: request.key, times: result.times ?? [], results: result.results ?? {} });
    } catch (e) {
      if (!formulaDisposed) {
        const results: FormulaResult["results"] = {};
        for (const item of request.payload.indicators) results[item.name] = { error: String(e) };
        formulas.set({ key: request.key, times: [], results });
      }
    } finally {
      formulaBusy = false;
      if (formulaQueued && !formulaDisposed) {
        formulaQueued = false;
        void loadFormulas();
      }
    }
  };
  effect(() => {
    formulaRequest();
    queueMicrotask(() => void loadFormulas());
  });
  cleanup(() => { formulaDisposed = true; });

  const emptyCandles: HL[] = [];
  const candleSeries = computed(() => props.detail()?.candles as HL[] | undefined ?? emptyCandles, {
    equals: (a, b) => a === b,
  });
  const barCache = new WeakMap<HL, HistoryBarDto>();
  const toBar = (c: HL): HistoryBarDto => {
    const cached = barCache.get(c);
    if (cached) return cached;
    const bar: HistoryBarDto = {
      timeUnix: c.t / 1000,
      time: new Date(c.t).toISOString(),
      open: String(c.o), high: String(c.h), low: String(c.l), close: String(c.c), volume: String(c.v),
      openValue: Number(c.o), highValue: Number(c.h), lowValue: Number(c.l),
      closeValue: Number(c.c), volumeValue: Number(c.v),
      openInterest: "", openInterestValue: 0, settlementValue: 0,
    };
    barCache.set(c, bar);
    return bar;
  };
  const closes = computed(() => candleSeries().map((c) => Number(c.c)));
  const isTimeshare = computed(() => props.detail()?.interval === "timeshare");
  const fullMas = computed(() => {
    const line = isTimeshare();
    const showMa = !line && !klineHideMainIndicators() && hyperMainStudies().some((n) => n === "均线" || n === "MA");
    if (!showMa) return [];
    const values = closes();
    return maPeriods().map((period, index) => ({
      period,
      color: FORMULA_LINE_COLORS[index % FORMULA_LINE_COLORS.length],
      values: averageBy(maAlgorithm.get(), values, period),
    }));
  });
  const fullMacd = computed(() => {
    const values = closes();
    const ema = (input: number[], period: number) => {
      const alpha = 2 / (period + 1);
      let previous = Number.NaN;
      return input.map((v) => {
        previous = Number.isFinite(previous) ? previous + alpha * (v - previous) : v;
        return previous;
      });
    };
    const fast = ema(values, 12), slow = ema(values, 26);
    const diff = values.map((_, i) => fast[i] - slow[i]);
    const dea = ema(diff, 9);
    return { diff, dea };
  });

  const chartDetail = computed(() => props.detail(), {
    equals: (a, b) => {
      if (a === b) return true;
      if (!a || !b) return false;
      return a.instrument?.symbol === b.instrument?.symbol
        && a.interval === b.interval
        && a.candles === b.candles
        && a.oiHistory === b.oiHistory
        && (a.interval !== "timeshare" || (
          a.quote?.previousClose === b.quote?.previousClose
          && JSON.stringify(a.averages ?? []) === JSON.stringify(b.averages ?? [])
        ));
    },
  });

  const data = computed(() => {
    const d = chartDetail();
    if (!d) return null;
    const all: HL[] = d.candles ?? [];
    const line = d.interval === "timeshare";
    const key = `${d.instrument?.symbol ?? ""}|${d.interval}`;
    const { width } = size();
    const initial = Math.max(80, Math.min(600, Math.round(Math.max(1, width - LEFT - 36) / 4)));
    const configured = zoom() ?? initial;
    const locked = lockedCount();
    const count = locked && locked.key === key ? Math.min(configured, locked.count) : configured;
    let end = all.length;
    const p = pan();
    if (!line && p && p.key === key) {
      end = endIndex(all, p.endTime);
      end = Math.min(all.length, Math.max(Math.min(count, all.length), end));
    }
    const start = line ? 0 : Math.max(0, end - count);
    const candles = all.slice(start, end);
    const bars: HistoryBarDto[] = candles.map(toBar);
    const mas = fullMas().map((ma) => ({ ...ma, values: ma.values.slice(start, end) }));
    const { diff, dea } = fullMacd();
    const oi: HL[] = d.oiHistory ?? [];
    let oiAt = 0;
    let oiValue = Number.NaN;
    const interests = candles.map((c) => {
      while (oiAt < oi.length && oi[oiAt].time <= c.T) {
        oiValue = Number(oi[oiAt].openInterest);
        oiAt++;
      }
      // Only show samples recorded within this candle.
      const sample = oi[oiAt - 1];
      return sample && sample.time >= c.t ? oiValue : Number.NaN;
    });
    const subNames = hyperSubStudies().map((name, i) =>
      d.instrument?.key?.marketType === "spot" && name === "CCL" ? (i === 0 ? "CJL" : "MACD") : name,
    );
    const mode = subNames[1];
    const loaded = formulas();
    const viewsFor = (name: string) => loaded.key === key
      ? hyperFormulaViews(loaded.results[name]?.lines ?? [], loaded.times, candles)
      : [];
    const errorFor = (name: string) => loaded.key === key ? loaded.results[name]?.error ?? "" : "";
    const mainStudies = !line && !klineHideMainIndicators()
      ? hyperMainStudies().filter((name) => customStudy(name, "main")).map((name) => ({
          name, views: viewsFor(name), error: errorFor(name),
        }))
      : [];
    const subStudies = subNames.map((name, i) => {
      const custom = !line && customStudy(name, i as 0 | 1);
      const views = custom ? viewsFor(name) : [];
      const values = hyperFormulaValues(views);
      if (views.some((v) => !v.line.nodraw && formulaStick(v.line.style))) values.push(0);
      let domain: [number, number] = [0, 1];
      if (values.length) {
        let lo = Infinity, hi = -Infinity;
        for (const v of values) { lo = Math.min(lo, v); hi = Math.max(hi, v); }
        const pad = (hi - lo) * 0.08 || Math.abs(hi) * 0.001 || 1;
        domain = [lo - pad, hi + pad];
      }
      return { name, custom, views, values, domain, error: custom ? errorFor(name) : "" };
    });
    const study = mode === "MACD"
      ? {
          name: "MACD(12,26,9)",
          lines: [
            { name: "DIFF", color: "#f2f2f2", values: diff.slice(start, end) },
            { name: "DEA", color: "#ffff00", values: dea.slice(start, end) },
          ],
          hist: diff.slice(start, end).map((v, i) => 2 * (v - dea[start + i])),
        }
      : {
          name: "CCL",
          lines: [{ name: "本地持仓量", color: "#e7e7e7", values: interests }],
          hist: [] as number[],
        };
    return {
      key, interval: d.interval as string, line, candles, bars, mas, study, interests, mainStudies, subStudies,
      avg: (d.averages ?? []) as (string | null)[],
      previous: d.quote?.previousClose as string | null,
      start, end, total: all.length, panned: !line && end < all.length,
      symbol: String(d.instrument?.symbol ?? ""),
    };
  });

  const layout = computed(() => {
    const d = data();
    const { width, height } = size();
    if (!d || !d.bars.length || width <= LEFT + 80 || height <= 0) return null;
    const px = 1 / (pixelRatio() || 1);
    const rightPad = d.line ? 64 : 36;
    const plot = width - LEFT - rightPad;
    const axisH = klineShowXAxis() || d.line ? 24 : 0;
    const bottom = Math.max(1, height - axisH);
    const enlarged = !d.line && enlargeMain();
    const subTop = enlarged ? bottom : Math.round(bottom * (d.line ? 2 / 3 : 0.58));
    const secondTop = d.line || enlarged ? bottom : Math.round(bottom * 0.77);
    const main: PaneFrame = { left: LEFT, top: 0, width: plot, height: Math.max(1, subTop), right: d.line ? LEFT + plot : width, px };
    const volTop = d.line ? subTop : subTop + 18;
    const volume: PaneFrame = { left: LEFT, top: volTop, width: plot, height: Math.max(1, secondTop - volTop), right: main.right, px };
    const second: PaneFrame = { left: LEFT, top: secondTop + 18, width: plot, height: Math.max(1, bottom - secondTop - 18), right: main.right, px };
    const studyValues = [...d.study.lines.flatMap((s) => s.values), ...d.study.hist].filter(Number.isFinite);
    let studyDomain: [number, number] = [-1, 1];
    if (studyValues.length) {
      let lo = Math.min(...studyValues), hi = Math.max(...studyValues);
      if (d.study.name !== "CCL") { lo = Math.min(0, lo); hi = Math.max(0, hi); }
      const pad = (hi - lo) * 0.08 || Math.abs(hi) * 0.001 || 1;
      studyDomain = [lo - pad, hi + pad];
    }

    let domain: [number, number];
    let center = 0;
    if (d.line) {
      const prev = Number(d.previous);
      center = d.previous != null && prev > 0 ? prev : Number(d.candles[0].o);
      let span = 0;
      d.bars.forEach((b, i) => {
        span = Math.max(span, Math.abs(b.closeValue - center));
        const a = d.avg[i];
        if (a != null) span = Math.max(span, Math.abs(Number(a) - center));
      });
      if (span === 0) span = Math.abs(center) * 0.001 || 0.000001;
      domain = [center - span, center + span];
    } else {
      let [lo, hi] = yDomainForChart(d.bars, []);
      for (const overlay of includeOverlays() ? d.mainStudies : []) {
        for (const view of overlay.views) {
          if (view.line.nodraw || view.line.style === "VERTLINE") continue;
          for (const value of view.values) {
            if (Number.isFinite(value)) {
              lo = Math.min(lo, value);
              hi = Math.max(hi, value);
            }
          }
        }
      }
      const pad = (hi - lo) * 0.05 || 1;
      domain = [lo - pad, hi + pad];
      const scale = verticalScale();
      if (scale !== 1) {
        const mid = (domain[0] + domain[1]) / 2;
        const half = (domain[1] - domain[0]) / 2 / scale;
        domain = [mid - half, mid + half];
      }
    }

    const day = Math.floor(d.candles[0].t / DAY) * DAY;
    const x = (i: number) => d.line
      ? LEFT + (d.candles[i].t - day) / DAY * plot
      : LEFT + bandCenterX(i, d.bars.length, plot);
    const y = (v: number) => priceToY(v, main.height, domain[0], domain[1]);

    const maxVolume = d.bars.reduce((m, b) => Math.max(m, b.volumeValue), 0);
    const volumeTop = (maxVolume || 1) * 1.08;

    const marks: { x: number; label: string }[] = [];
    if (d.line) {
      const hours = plot < 600 ? 6 : 3;
      for (let h = 0; h <= 24; h += hours) {
        marks.push({ x: LEFT + plot * h / 24, label: `${String(h).padStart(2, "0")}:00` });
      }
    } else {
      const intraday = !["1d", "3d", "1w", "1M"].includes(d.interval);
      const oneDay = d.candles.every((c) => Math.floor(c.t / DAY) === day);
      let lastKey = "";
      let lastRight = -Infinity;
      d.candles.forEach((c, i) => {
        const iso = new Date(c.t).toISOString();
        let label: string;
        if (intraday) label = oneDay ? iso.slice(11, 16) : iso.slice(0, 10).replaceAll("-", "/");
        else label = timeText(c.t, d.interval);
        if (label === lastKey) return;
        lastKey = label;
        const xx = x(i);
        const w = label.length * 7;
        const left = Math.max(LEFT, Math.min(xx - w / 2, width - w - 4));
        if (left >= lastRight + 12) {
          marks.push({ x: xx, label });
          lastRight = left + w;
        }
      });
      // Short intraday ranges or a few daily bars still need several time labels.
      if (marks.length < 3 && d.candles.length > 1) {
        marks.length = 0;
        const n = Math.max(2, Math.min(6, Math.floor(plot / 150)));
        let previousRight = -Infinity;
        for (let j = 0; j < n; j++) {
          const i = Math.round(j * (d.candles.length - 1) / (n - 1));
          const label = timeText(d.candles[i].t, d.interval);
          const xx = x(i);
          const w = label.length * 7;
          const left = Math.max(LEFT, Math.min(xx - w / 2, width - w - 4));
          if (left >= previousRight + 12) {
            marks.push({ x: xx, label });
            previousRight = left + w;
          }
        }
      }
    }
    return { d, width, height, px, plot, bottom, subTop, secondTop, main, volume, second, studyDomain, studyValues, domain, center, x, y, volumeTop, marks };
  });

  const hoverIndex = computed(() => {
    const h = hover();
    const l = layout();
    if (!h || !l || h.x < LEFT || h.x > LEFT + l.plot || h.y > l.bottom) return null;
    if (!l.d.line) return nearestBandIndex(h.x - LEFT, l.d.bars.length, l.plot);
    let best = 0;
    let distance = Infinity;
    for (let i = 0; i < l.d.bars.length; i++) {
      const delta = Math.abs(l.x(i) - h.x);
      if (delta < distance) { distance = delta; best = i; }
    }
    return best;
  });
  const activeIndex = () => hoverIndex() ?? Math.max(0, (data()?.bars.length ?? 1) - 1);
  const active = () => data()?.candles[activeIndex()];

  const allDrawingBars = computed<HistoryBarDto[]>(() => {
    if (isTimeshare()) return [];
    return candleSeries().map(toBar);
  });
  const drawings = createHyperDrawings(
    () => {
      const l = layout();
      if (!l || l.d.line) return null;
      return {
        bars: allDrawingBars(), first: l.d.start, count: l.d.bars.length,
        width: l.plot, height: l.main.height, yMin: l.domain[0], yMax: l.domain[1],
      };
    },
    () => {
      const l = layout();
      return l && !l.d.line ? l.main : null;
    },
  );
  const rangeStart = signal<{ key: string; time: number } | null>(null);
  const rangeStats = signal<{ key: string; count: number; open: number; close: number; high: number; low: number; volume: number } | null>(null);

  const pickRange = (position: { x: number; y: number }) => {
    const l = layout();
    if (!l || l.d.line || position.x < LEFT || position.x > LEFT + l.plot || position.y > l.bottom) return;
    const index = l.d.start + nearestBandIndex(position.x - LEFT, l.d.bars.length, l.plot);
    const all: HL[] = props.detail()?.candles ?? [];
    const start = rangeStart();
    if (!start || start.key !== l.d.key) {
      rangeStart.set({ key: l.d.key, time: all[index].t });
      rangeStats.set(null);
      return;
    }
    const found = all.findIndex((c) => c.t === start.time);
    const first = found < 0 ? index : found;
    const from = Math.min(first, index), to = Math.max(first, index);
    if (to === from) return;
    const slice = all.slice(from, to + 1);
    rangeStats.set({
      key: l.d.key,
      count: slice.length,
      open: Number(slice[0].o),
      close: Number(slice[slice.length - 1].c),
      high: Math.max(...slice.map((c) => Number(c.h))),
      low: Math.min(...slice.map((c) => Number(c.l))),
      volume: slice.reduce((sum, c) => sum + Number(c.v), 0),
    });
    stopRecent();
    clearPendingPan();
    lockedCount.set(null);
    zoom.set(slice.length);
    if (to + 1 >= all.length) pan.set(null);
    else pan.set({ key: l.d.key, endTime: all[to].t });
    rangeStart.set(null);
    hyperRange.set(false);
    hover.set(null);
  };

  const subPaneLabel = (name: string, custom: boolean) =>
    name === "MACD" && !custom ? "MACD(12,26,9)" : name === "均线" ? `MA组合(${maPeriods().join(",")})` : name;

  const subPaneText = (name: string, v: number) => {
    if (!Number.isFinite(v)) return "--";
    if (name === "CJL" || name === "CCL") return volumeText(v);
    const formatted = numeric(Math.abs(v));
    return `${v < 0 && Number(formatted) !== 0 ? "-" : ""}${formatted}`;
  };

  const subPaneScale = (l: NonNullable<ReturnType<typeof layout>>, index: number) => {
    const d = l.d;
    const selected = d.subStudies[index];
    let domain: [number, number] = [0, 1];
    let values: number[] = [];
    if (selected.name === "CJL") {
      domain = [0, l.volumeTop];
    } else if (selected.custom) {
      domain = selected.domain;
      values = selected.values;
    } else if (selected.name === "CCL" && index === 0) {
      values = d.interests.filter(Number.isFinite);
      if (values.length) {
        let lo = Infinity, hi = -Infinity;
        for (const v of values) { lo = Math.min(lo, v); hi = Math.max(hi, v); }
        const pad = (hi - lo) * 0.08 || Math.abs(hi) * 0.001 || 1;
        domain = [lo - pad, hi + pad];
      }
    } else {
      domain = l.studyDomain;
      values = l.studyValues;
    }
    return { domain, values };
  };

  const paint = (cx: CanvasRenderingContext2D) => {
    const { width, height } = size();
    cx.fillStyle = "#000000";
    cx.fillRect(0, 0, width, height);
    const l = layout();
    if (!l) return;
    const { d, px, main, volume, domain, x, y } = l;
    cx.save();

    let ticks: number[];
    if (d.line) {
      const span = domain[1] - l.center;
      ticks = [1, 0.5, 0, -0.5, -1].map((f) => l.center + span * f);
      ticks.forEach((v, i) => {
        const yy = hairline(y(v), px);
        if (i > 0 && i < ticks.length - 1) strokeSegment(cx, CHART.grid, i === 2 ? 3 * px : px, LEFT, yy, main.right, yy);
        const change = l.center ? (v - l.center) / l.center * 100 : 0;
        const color = i === 2 ? "#ffffff" : v > l.center ? CHART.up : "#00dc00";
        const labelY = Math.max(8, Math.min(main.height - 8, y(v)));
        paintText(cx, numeric(v), LEFT - 4, labelY, color, "right");
        paintText(cx, `${change > 0 ? "+" : ""}${change.toFixed(2)}%`, main.right + 4, labelY, color, "left");
      });
      for (const m of l.marks.slice(1, -1)) {
        const xx = hairline(m.x, px);
        strokeSegment(cx, CHART.grid, px, xx, 0, xx, l.bottom);
      }
      clipTo(cx, main, () => {
        strokePoints(cx, d.bars.map((b, i) => ({ x: x(i), y: y(b.closeValue) })), CHART.line, px);
        let points: { x: number; y: number }[] = [];
        d.avg.forEach((v, i) => {
          if (v == null) {
            strokePoints(cx, points, CHART.yellow, px);
            points = [];
          } else points.push({ x: x(i), y: y(Number(v)) });
        });
        strokePoints(cx, points, CHART.yellow, px);
      });
      clipTo(cx, volume, () => {
        cx.strokeStyle = CHART.yellow;
        cx.lineWidth = px;
        cx.beginPath();
        d.bars.forEach((b, i) => {
          if (b.volumeValue <= 0) return;
          const xx = hairline(x(i), px);
          cx.moveTo(xx, l.bottom);
          cx.lineTo(xx, volume.top + priceToY(b.volumeValue, volume.height, 0, l.volumeTop));
        });
        cx.stroke();
      });
      strokeSegment(cx, CHART.border, 2 * px, LEFT, l.subTop, main.right, l.subTop);
      strokeSegment(cx, CHART.border, px, 0, hairline(0, px), main.right, hairline(0, px));
      for (const edge of [LEFT, main.right]) strokeSegment(cx, CHART.border, px, hairline(edge, px), 0, hairline(edge, px), l.bottom);
    } else {
      let low = Infinity, high = -Infinity;
      for (const b of d.bars) {
        if (b.lowValue > 0) low = Math.min(low, b.lowValue);
        high = Math.max(high, b.highValue);
      }
      ticks = verticalScale() === 1 ? mainPriceTicks(low, high) : mainPriceTicks(domain[0], domain[1]);
      const columns = klineShowXGrid() ? l.marks.map((m) => m.x) : [];
      paintGridColumns(cx, main, columns);
      paintGridColumns(cx, volume, columns);
      if (klineShowYGrid()) paintGridRows(cx, main, ticks.map(y));
      clipTo(cx, main, () => {
        const style = klineChartStyle();
        if (style === "竹线") paintBamboo(cx, main, d.bars, domain);
        else if (style === "宝塔线") paintTower(cx, main, d.bars, domain);
        else if (style === "收盘线") paintSeries(cx, main, d.bars.map((b) => b.closeValue), d.bars.length, domain, CHART.line);
        else paintCandles(cx, main, d.bars, domain);
        for (const ma of d.mas) paintSeries(cx, main, ma.values, d.bars.length, domain, ma.color);
        for (const overlay of d.mainStudies) paintFormulas(cx, main, overlay.views, d.bars, domain, false);
      });
      if (klineShowSwingPrices()) {
        for (const label of swingLabels(d.bars, 2)) {
          const text = numeric(label.price);
          const half = Math.max(14, text.length * 3.5);
          const xx = x(label.index);
          const yy = y(label.price) + (label.kind === "high" ? -8 : 9);
          paintText(cx, text,
            Math.min(Math.max(LEFT + half + 2, xx), LEFT + l.plot - half - 2),
            Math.min(Math.max(8, yy), main.height - 8),
            label.kind === "high" ? CHART.up : CHART.down, "center");
        }
      }
      paintPaneBorder(cx, main, 0, true);
      const days = ["1d", "3d", "1w", "1M"].includes(d.interval)
        ? `${d.bars.length}根`
        : `${new Set(d.candles.map((c) => Math.floor(c.t / DAY))).size}天`;
      paintText(cx, days, LEFT + 2, main.height - 12, CHART.yellow);
      if (!d.panned) {
        const last = y(d.bars[d.bars.length - 1].closeValue);
        if (last >= 0 && last <= main.height) {
          const text = price(d.candles[d.candles.length - 1].c);
          const w = text.length * 7 + 8;
          const left = width - w - 1;
          strokeSegment(cx, CHART.flat, px, x(d.bars.length - 1), hairline(last, px), left, hairline(last, px));
          cx.fillStyle = "#000000";
          cx.fillRect(left, last - 8, w, 16);
          cx.strokeStyle = "#808080";
          cx.lineWidth = px;
          cx.strokeRect(left, last - 8, w, 16);
          paintText(cx, text, left + w / 2, last, CHART.flat, "center");
        }
      }
      if (klineShowYAxis()) {
        for (const t of ticks) paintText(cx, numeric(t), LEFT - 4, y(t), CHART.label, "right");
      }
      const at = activeIndex();
      for (let index = 0; index < (enlargeMain() ? 0 : 2); index++) {
        const frame = index === 0 ? volume : l.second;
        const top = index === 0 ? l.subTop : l.secondTop;
        const selected = d.subStudies[index];
        const name = selected.name;
        const { domain: paneDomain, values } = subPaneScale(l, index);
        let paneTicks: number[] = [];
        if (name === "CJL") paneTicks = volumeTicks(l.volumeTop, l.volumeTop * 0.95);
        else if (values.length) paneTicks = studyTicks(paneDomain[0], paneDomain[1]);
        const text = (v: number) => subPaneText(name, v);
        const py = (v: number) => frame.top + priceToY(v, frame.height, paneDomain[0], paneDomain[1]);
        paintGridColumns(cx, frame, columns);
        if (klineShowYGrid()) paintGridRows(cx, frame, paneTicks.map(py));
        clipTo(cx, frame, () => {
          if (name === "CJL") {
            paintBars(cx, frame, volumeBars(d.bars), d.bars.length, paneDomain);
          } else if (selected.custom) {
            paintFormulas(cx, frame, selected.views, d.bars, paneDomain, true);
          } else if (name === "CCL") {
            paintSeries(cx, frame, d.interests, d.bars.length, paneDomain, "#e7e7e7");
          } else {
            if (d.study.hist.length) {
              paintBars(cx, frame, d.study.hist.flatMap((v, i) => Number.isFinite(v)
                ? [{ index: i, from: 0, to: v, color: v >= 0 ? CHART.up : CHART.down, hollow: false }] : []), d.bars.length, paneDomain);
            }
            for (const line of d.study.lines) paintSeries(cx, frame, line.values, d.bars.length, paneDomain, line.color);
          }
        });
        strokeSegment(cx, CHART.border, px, index === 0 ? LEFT : 0, hairline(top, px), index === 0 ? frame.right : width, hairline(top, px));
        if (index === 0) strokeSegment(cx, CHART.border, px, hairline(LEFT, px), l.subTop, hairline(LEFT, px), l.bottom);
        if (klineShowYAxis()) {
          for (const t of paneTicks) paintText(cx, text(t), LEFT - 4, py(t), CHART.label, "right");
        }
        cx.font = CHART_FONT;
        const label = subPaneLabel(name, selected.custom);
        let titleX = LEFT + 4 + cx.measureText(label).width + 24;
        const title = (value: string, color: string) => {
          paintText(cx, value, titleX, top + 9, color);
          cx.font = CHART_FONT;
          titleX += cx.measureText(value).width + 10;
        };
        if (name === "CJL") {
          const c = active();
          if (c) {
            title("成交量", "#c0c0c0");
            title(Math.abs(Number(c.v)) >= 10000 ? compact(String(c.v)) : fmt(c.v, 8), "#ffffff");
          }
        } else if (selected.custom) {
          if (selected.error) title(selected.error, "#ff8080");
          else for (const v of hyperFormulaTitle(selected.views)) title(`${v.line.name} ${subPaneText(name, v.values[at])}`, v.color);
        } else if (name === "CCL") {
          title(`本地持仓量 ${text(d.interests[at])}`, "#e7e7e7");
          if (!values.length) title("当前周期暂无本地持仓采样", CHART.label);
        } else {
          for (const line of d.study.lines) title(`${line.name} ${text(line.values[at])}`, line.color);
          if (d.study.hist.length) title(`MACD ${text(d.study.hist[at])}`, d.study.hist[at] >= 0 ? CHART.up : CHART.down);
        }
        if (index === 1) title(`本地 ADX(14) ${fmt(props.detail()?.adx14, 2)}`, CHART.label);
      }
    }

    if (!d.line && showDaySplit() && !["1d", "3d", "1w", "1M"].includes(d.interval)) {
      d.candles.forEach((candle, i) => {
        if (i === 0 || Math.floor(candle.t / DAY) === Math.floor(d.candles[i - 1].t / DAY)) return;
        const xx = hairline((x(i - 1) + x(i)) / 2, px);
        strokeSegment(cx, "#a08030", px, xx, 0, xx, l.bottom);
      });
    }
    if (showAlerts() && props.menu) {
      clipTo(cx, main, () => {
        for (const alert of props.menu!.alerts()) {
          if (alert.status !== "active" || alert.symbol !== d.symbol) continue;
          const value = Number(alert.price);
          if (!Number.isFinite(value)) continue;
          const yy = hairline(y(value), px);
          if (yy < 0 || yy > main.height) continue;
          strokeSegment(cx, "#e8a020", px, LEFT, yy, LEFT + l.plot, yy);
          paintText(cx, `预警 ${price(alert.price)}`, LEFT + l.plot - 4, Math.max(8, yy - 8), "#e8a020", "right");
        }
      });
    }

    if (!d.line) {
      drawings.paint(cx);
      const start = rangeStart();
      if (hyperRange() && start && start.key === d.key) {
        const all: HL[] = props.detail()?.candles ?? [];
        const index = all.findIndex((c) => c.t === start.time) - d.start;
        if (index >= 0 && index < d.bars.length) {
          const xx = hairline(x(index), px);
          strokeSegment(cx, CHART.yellow, px, xx, 0, xx, l.bottom);
        }
      }
    }

    const c = active();
    if (c && d.line) {
      const titleY = d.line ? l.subTop + 9 : l.subTop + 9;
      paintText(cx, "CJL", LEFT + 4, titleY, CHART.yellow);
      paintText(cx, "成交量", LEFT + 36, titleY, "#c0c0c0");
      paintText(cx, Math.abs(Number(c.v)) >= 10000 ? compact(String(c.v)) : fmt(c.v, 8), LEFT + 78, titleY, "#ffffff");
    }

    if (l.height > l.bottom) {
      strokeSegment(cx, CHART.border, px, LEFT, hairline(l.bottom, px), main.right, hairline(l.bottom, px));
      for (const m of l.marks) {
        const w = m.label.length * 7;
        const left = Math.max(LEFT, Math.min(m.x - w / 2, width - w - 4));
        paintText(cx, m.label, left, l.bottom + 12, CHART.label);
      }
      paintText(cx, "UTC", LEFT - 4, l.bottom + 12, CHART.label, "right");
    }

    const hi = hoverIndex();
    const h = hover();
    if (hi != null && h) {
      const xx = hairline(x(hi), px);
      const yy = hairline(h.y, px);
      strokeSegment(cx, "#d0d0d0", px, xx, 0, xx, l.bottom);
      let value = "";
      if (h.y <= main.height) value = numeric(yToPrice(h.y, main.height, domain[0], domain[1]));
      else if (d.line && h.y >= volume.top && h.y <= l.secondTop) value = volumeText(yToPrice(h.y - volume.top, volume.height, 0, l.volumeTop));
      else if (!d.line && h.y >= volume.top) {
        const index = h.y >= l.second.top ? 1 : h.y <= l.secondTop ? 0 : -1;
        if (index >= 0) {
          const frame = index === 0 ? volume : l.second;
          const name = d.subStudies[index].name;
          const scale = subPaneScale(l, index);
          if (name === "CJL" || scale.values.length) {
            value = subPaneText(name, yToPrice(h.y - frame.top, frame.height, scale.domain[0], scale.domain[1]));
          }
        }
      }
      if (value) {
        strokeSegment(cx, "#d0d0d0", px, LEFT, yy, main.right, yy);
        cx.fillStyle = "#000000";
        cx.fillRect(0, yy - 9, LEFT - 1, 18);
        cx.strokeStyle = "#f0f0f0";
        cx.lineWidth = px;
        cx.strokeRect(0.5, yy - 9, LEFT - 1.5, 18);
        paintText(cx, value, LEFT - 4, yy, "#f0f0f0", "right");
      }
      if (l.height > l.bottom) {
        const text = timeText(d.candles[hi].t, d.interval, true);
        const w = text.length * 7 + 8;
        const left = Math.max(0, Math.min(xx - w / 2, width - w));
        cx.fillStyle = "#000000";
        cx.fillRect(left, l.bottom + 1, w, 21);
        cx.strokeStyle = "#f0f0f0";
        cx.lineWidth = px;
        cx.strokeRect(left + 0.5, l.bottom + 1.5, w - 1, 20);
        paintText(cx, text, left + w / 2, l.bottom + 12, "#f0f0f0", "center");
      }
    }
    cx.restore();
  };

  const changeZoom = (direction: "in" | "out") => {
    const d = data();
    if (!d || d.line) return;
    stopRecent();
    clearPendingPan();
    const locked = lockedCount();
    const selectedZoom = locked && locked.key === d.key ? d.bars.length : zoom();
    const current = Math.min(selectedZoom ?? d.bars.length, Math.max(30, d.total));
    const next = direction === "in"
      ? Math.max(Math.min(30, d.total), Math.round(current / 1.25))
      : Math.min(Math.max(30, Math.min(1500, d.total)), Math.round(current * 1.25) + 1);
    lockedCount.set(null);
    if (next > 0) zoom.set(next);
  };

  const setEnd = (end: number) => {
    const detail = props.detail();
    const l = layout();
    if (!detail || !l || l.d.line) return;
    const all: HL[] = detail.candles ?? [];
    const visible = l.d.bars.length;
    const next = Math.max(Math.min(visible, all.length), Math.min(all.length, end));
    const previous = pan();
    if (next >= all.length) {
      if (previous !== null) pan.set(null);
    } else {
      const endTime = all[next - 1].t;
      if (!previous || previous.key !== l.d.key || previous.endTime !== endTime) pan.set({ key: l.d.key, endTime });
    }
  };

  const clearPendingPan = () => {
    pendingPan = null;
    if (pendingTimer) clearInterval(pendingTimer);
    pendingTimer = null;
  };

  const requestOlder = () => {
    const detail = props.detail();
    const all: HL[] = detail?.candles ?? [];
    if (!detail || !all.length || detail.interval === "timeshare" || !props.onOlder) return;
    const key = seriesKey();
    const first = all[0].t;
    const now = Date.now();
    if (olderRequest && olderRequest.key === key) {
      const elapsed = now - olderRequest.at;
      if (first >= olderRequest.first && elapsed < 8000) return;
      if (elapsed < 300) return;
    }
    const current = data();
    if (current && current.key === key && current.candles.length) {
      const locked = lockedCount();
      if (!locked || locked.key !== key) {
        const { width } = size();
        const initial = Math.max(80, Math.min(600, Math.round(Math.max(1, width - LEFT - 36) / 4)));
        const configured = zoom() ?? initial;
        if (configured > current.candles.length) lockedCount.set({ key, count: current.candles.length });
      }
    }
    olderRequest = { key, first, at: now };
    props.onOlder();
  };

  const applyPendingPan = () => {
    const p = pendingPan;
    if (!p) return;
    if (disposed || p.key !== seriesKey()) {
      clearPendingPan();
      return;
    }
    const all: HL[] = props.detail()?.candles ?? [];
    if (all.length && all[0].t < p.first) {
      clearPendingPan();
      const { width } = size();
      const initial = Math.max(80, Math.min(600, Math.round(Math.max(1, width - LEFT - 36) / 4)));
      const locked = lockedCount();
      const configured = zoom() ?? initial;
      const count = locked && locked.key === p.key ? Math.min(configured, locked.count) : configured;
      if (count > p.visible) lockedCount.set({ key: p.key, count: p.visible });
      const base = endIndex(all, p.endTime);
      const next = Math.max(Math.min(p.visible, all.length), base - p.bars);
      if (next > 0 && next < all.length) pan.set({ key: p.key, endTime: all[next - 1].t });
      if (drag && drag.key === p.key && layout()) {
        drag.step = bandStep(data()?.bars.length ?? p.visible, layout()!.plot);
      }
      return;
    }
    if (Date.now() - p.started > 10000) clearPendingPan();
  };

  const panTo = (end: number, accumulate = false) => {
    stopRecent();
    const detail = props.detail();
    const l = layout();
    if (!detail || !l || l.d.line) return;
    const all: HL[] = detail.candles ?? [];
    if (!all.length) return;
    const visible = l.d.bars.length;
    const oldestEnd = Math.min(visible, all.length);
    if (end < oldestEnd) {
      setEnd(oldestEnd);
      const previous = pendingPan && pendingPan.key === l.d.key ? pendingPan : null;
      pendingPan = {
        key: l.d.key,
        first: all[0].t,
        endTime: all[oldestEnd - 1].t,
        bars: oldestEnd - end + (accumulate && previous ? previous.bars : 0),
        visible,
        started: previous?.started ?? Date.now(),
      };
      requestOlder();
      if (!pendingTimer) pendingTimer = setInterval(applyPendingPan, 100);
      return;
    }
    clearPendingPan();
    setEnd(end);
    if (end < l.d.end && end - visible < visible) requestOlder();
  };

  const stopDrag = () => {
    drag = null;
    if (dragTimer) clearInterval(dragTimer);
    dragTimer = null;
  };

  const moveDrag = (dx: number) => {
    applyPendingPan();
    const current = drag;
    const l = layout();
    if (!current || !l || current.key !== seriesKey()) {
      stopDrag();
      return;
    }
    const step = current.step || bandStep(l.d.bars.length, l.plot);
    if (step <= 0) return;
    const delta = Math.round(dx / step);
    if (delta === current.lastDelta) return;
    current.lastDelta = delta;
    const all: HL[] = props.detail()?.candles ?? [];
    const origin = endIndex(all, current.endTime);
    if (delta === 0 && current.endTime >= (all[all.length - 1]?.t ?? 0)) {
      clearPendingPan();
      pan.set(null);
    } else {
      panTo(origin - delta);
    }
    hover.set(null);
  };

  const showSubStudyMenus = computed(() => !!layout() && !data()?.line && !enlargeMain());
  const firstSubTop = computed(() => layout()?.subTop ?? 0);
  const secondSubTop = computed(() => layout()?.secondTop ?? 0);
  const subStudyTop = (index: number) => index === 0 ? firstSubTop() : secondSubTop();
  const activeStudyMenu = computed(() => data()?.line ? null : studyMenu());

  const closeStudyMenu = () => {
    studyMenu.set(null);
    moreStudies.set(false);
  };
  const toggleStudyMenu = (pane: HyperStudyPane) => {
    const wasOpen = studyMenu() === pane;
    closeStudyMenu();
    hyperStudyTarget.set(pane);
    if (!wasOpen) {
      stopDrag();
      hover.set(null);
      studyMenu.set(pane);
    }
  };
  const chooseStudy = (name: string, pane: HyperStudyPane) => {
    closeStudyMenu();
    if (pane === "main") klineHideMainIndicators.set(false);
    void replaceChartStudy(name, pane);
  };
  const studyContext = (pane: HyperStudyPane, position: { x: number; y: number }) => {
    closeStudyMenu();
    hyperStudyTarget.set(pane);
    const names = pane === "main" ? hyperMainStudies() : [hyperSubStudies()[pane]];
    void Menu.popup([
      { label: "选择指标", onSelect: () => toggleStudyMenu(pane) },
      { label: "指标参数", onSelect: () => openIndicatorParams() },
      { label: "叠加技术指标", onSelect: () => indicatorOverlayOpen.set(true) },
      ...names.map((name) => ({
        label: pane === "main" ? `删除 ${hyperStudyEntryName(name)}` : `恢复默认指标`,
        onSelect: () => removeChartStudy(name, pane),
      })),
    ], position);
  };

  function HyperStudyMenu(menuProps: { pane: HyperStudyPane }) {
    const pane = menuProps.pane;
    const current = pane === "main" ? hyperMainStudies() : [hyperSubStudies()[pane]];
    const categories = pane === "main"
      ? ["趋势分析", "K线形态"]
      : current[0] === "CJL" || current[0] === "CCL"
        ? ["量仓分析"]
        : ["摆动分析", "量仓分析"];
    const common = categories.flatMap((category) => commonFormulasOf(category).map((entry) => entry.name));
    const defaults = pane === "main" ? ["MA组合", "BOLL"] : ["CJL", "CCL", "MACD", "KDJ", "RSI"];
    const names = [...new Set([
      ...(common.length ? common : defaults),
      ...(pane === "main" ? [] : ["CJL", "CCL"]),
      ...userStudies(pane === "main" ? 1 : 0),
    ])];
    const spot = props.detail()?.instrument?.key?.marketType === "spot";
    const items = [...names.filter((name) => !(spot && (name === "CCL" || normalizeHyperStudy(name) === "CCL"))), ">>>"];
    const l = layout();
    const top = pane === "main" ? 0 : l ? (pane === 0 ? l.subTop : l.secondTop) + 18 : 0;
    return (
      <TitlePopup
        name="Hyperliquid指标菜单"
        columns={popupColumns(items)}
        left={LEFT}
        top={Math.max(0, Math.min(top, size().height - popupHeight(items)))}
        on={(name) => current.includes(normalizeHyperStudy(name))}
        label={(name) => name === ">>>" ? "Hyperliquid更多指标" : `Hyperliquid切换指标 ${name}`}
        text={(name) => libraryEntry(name)?.encrypted ? `${name} [加密]` : name}
        onChoose={(name) => {
          if (name === ">>>") {
            moreCategory.set(categories[0]);
            moreStudies.set(true);
          } else chooseStudy(name, pane);
        }}
        onClose={closeStudyMenu}
      />
    );
  }

  const controller = {
    run: (action: HyperChartAction) => {
      if (action === "zoomin" || action === "zoomout") {
        changeZoom(action === "zoomin" ? "in" : "out");
        return;
      }
      if (action === "range") {
        const next = !hyperRange();
        hyperRange.set(next);
        rangeStart.set(null);
        rangeStats.set(null);
        if (next) setDrawTool("选择");
        return;
      }
      applyPendingPan();
      const d = data();
      if (!d || d.line) return;
      const step = Math.max(1, Math.floor(d.bars.length / 4));
      if (action === "left") panTo(d.end - step, true);
      else if (action === "right") panTo(d.end + step);
      hover.set(null);
    },
  };
  let disposed = false;
  queueMicrotask(() => {
    if (!disposed) hyperChartController.set(controller);
  });
  cleanup(() => {
    disposed = true;
    stopDrag();
    clearPendingPan();
    drawings.cancel();
    if (hyperChartController() === controller) {
      hyperChartController.set(null);
      hyperRange.set(false);
    }
  });

  // Load one page of history ahead of the visible candles, preserving the initial scale.
  const historyState = computed(() => {
    const detail = props.detail();
    const all: HL[] = detail?.candles ?? [];
    const d = data();
    return {
      key: seriesKey(),
      first: all.length ? Number(all[0].t) : 0,
      ready: !!detail && !detail.loading && detail.interval !== "timeshare" && all.length > 0 && size().width > LEFT + 80,
      near: !!d && d.start < d.bars.length,
    };
  }, {
    equals: (a, b) => a.key === b.key && a.first === b.first && a.ready === b.ready && a.near === b.near,
  });
  let preloaded = "";
  effect(() => {
    const state = historyState();
    if (!state.key) return;
    if (pendingPan) queueMicrotask(() => { if (!disposed) applyPendingPan(); });
    const timer = setTimeout(() => {
      if (disposed || currentWorkspace() !== "quotes" || seriesKey() !== state.key) return;
      applyPendingPan();
      const current = untracked(historyState);
      if (!current.ready || !current.near) return;
      const token = `${current.key}|${current.first}`;
      if (preloaded === token) return;
      // Before the first pan, fetch only one additional page.
      if (preloaded.startsWith(`${current.key}|`) && !untracked(data)?.panned) return;
      preloaded = token;
      untracked(requestOlder);
    }, 250);
    return () => clearTimeout(timer);
  });

  let previousSeries = "";
  effect(() => {
    const key = seriesKey();
    if (!key) return;
    if (previousSeries && previousSeries !== key) {
      queueMicrotask(() => {
        if (disposed) return;
        drawings.cancel();
        cancelDrawing();
        rangeStart.set(null);
        rangeStats.set(null);
      });
    }
    previousSeries = key;
  });

  effect(() => {
    if (currentWorkspace() !== "quotes") return;
    return keymap.bind({
      escape: () => {
        closeStudyMenu();
        setDrawTool("选择");
        hyperRange.set(false);
        rangeStart.set(null);
        rangeStats.set(null);
        drawings.cancel();
      },
      f12: () => klineChartToolsOpen.set(!klineChartToolsOpen()),
    }, { when: "notEditing" });
  });

  type Entry = MenuItem | null | undefined | false;
  const separator: MenuItem = { type: "separator" };
  let catalog: { symbol: string; name: string }[] = [];
  let recentTimer: ReturnType<typeof setInterval> | null = null;
  const stopRecent = () => {
    if (recentTimer) clearInterval(recentTimer);
    recentTimer = null;
  };
  cleanup(stopRecent);

  const loadCatalog = async () => {
    try {
      const result = JSON.parse(await Core.hyperliquid("catalog", "{}"));
      if (!disposed && Array.isArray(result.rows)) catalog = result.rows;
    } catch {
      // The contract menu still offers navigation through the current list.
    }
  };
  queueMicrotask(() => {
    if (!disposed && props.menu) void loadCatalog();
  });

  const latest = () => {
    stopRecent();
    stopDrag();
    clearPendingPan();
    pan.set(null);
    hover.set(null);
  };

  const showRecent = (days: number) => {
    latest();
    const key = seriesKey();
    const started = Date.now();
    let previousFirst = Infinity;
    let lastChange = started;
    const apply = () => {
      const detail = props.detail();
      const all: HL[] = detail?.candles ?? [];
      if (disposed || seriesKey() !== key || !all.length) {
        stopRecent();
        return;
      }
      const end = Number(all[all.length - 1].t);
      const cutoff = end - days * DAY;
      let first = all.findIndex((c) => Number(c.T ?? c.t) >= cutoff);
      if (first < 0) first = all.length - 1;
      // Keep the chart readable on minute periods.
      const count = Math.min(1500, Math.max(1, all.length - first));
      lockedCount.set(null);
      zoom.set(count);
      pan.set(null);
      if (all[0].t !== previousFirst) {
        previousFirst = all[0].t;
        lastChange = Date.now();
      }
      if (first > 0 || all[0].t <= cutoff || count >= 1500 || !props.onOlder
        || Date.now() - started > 15000 || Date.now() - lastChange > 8000) {
        stopRecent();
        return;
      }
      requestOlder();
      if (!recentTimer) recentTimer = setInterval(apply, 300);
    };
    apply();
  };

  const chartContext = async (position: { x: number; y: number }, pagePosition: { x: number; y: number }) => {
    closeStudyMenu();
    stopDrag();
    hover.set(null);
    const menu = props.menu;
    const detail = props.detail();
    const l = layout();
    const key = seriesKey();
    const line = detail?.interval === "timeshare";
    const candles = !!detail && !line;
    const pane: HyperStudyPane = !l || line || position.y < l.subTop ? "main" : position.y < l.secondTop ? 0 : 1;
    if (candles) hyperStudyTarget.set(pane);
    if (menu && !catalog.length) {
      await Promise.race([loadCatalog(), new Promise((resolve) => setTimeout(resolve, 300))]);
      if (disposed || key !== seriesKey()) return;
    }

    const action = (label: string, fn: () => void, options: { disabled?: boolean; checked?: boolean } = {}): MenuItem => ({
      label,
      ...options,
      onSelect: () => {
        if (!disposed && key === seriesKey()) fn();
      },
    });
    const toggle = (label: string, flag: { (): boolean; set(value: boolean): void }, disabled = false) =>
      action(label, () => flag.set(!flag()), { checked: flag(), disabled });
    const sub = (label: string, submenu: Entry[], disabled = false): MenuItem => ({ label, submenu, disabled });

    const category = (label: string, name: string, fallback: HyperStudyPane): MenuItem => {
      const common = commonFormulasOf(name);
      const entries = common.length ? common : formulaLibrary().filter((entry) => entry.category === name);
      const shapes = ["K线图", "K线", "竹线", "宝塔线", "收盘线", "BAR", "TOWER", "CLOSE"];
      const targetFor = (property?: number): HyperStudyPane => {
        if (pane !== "main") return pane;
        if (property === 1) return "main";
        return fallback;
      };
      const items: Entry[] = [];
      if (name === "K线形态") {
        const styles = [
          ["K线图", "K线"], ["竹线", "竹线"], ["宝塔线", "宝塔线"], ["收盘线", "收盘线"],
        ] as const;
        for (const [text, style] of styles) {
          items.push(action(text, () => klineChartStyle.set(style), { checked: klineChartStyle() === style }));
        }
        items.push(separator);
      }
      if (name === "趋势分析") {
        items.push(action("MA组合", () => chooseStudy("MA组合", pane), {
          checked: (pane === "main" ? hyperMainStudies() : [hyperSubStudies()[pane]]).includes("均线"),
        }));
        items.push(action("只显示K线", () => {
          klineChartStyle.set("K线");
          hyperMainStudies.set([]);
        }));
        items.push(separator);
      }
      if (name === "量仓分析") {
        const target = pane === "main" ? 0 : pane;
        for (const [text, value] of [["成交量 CJL", "CJL"], ["持仓量 CCL", "CCL"]]) {
          if (value === "CCL" && props.detail()?.instrument?.key?.marketType === "spot") continue;
          items.push(action(text, () => chooseStudy(value, target), { checked: hyperSubStudies()[target] === value }));
        }
        items.push(separator);
      }
      const seen = new Set<string>(name === "趋势分析" ? ["均线"] : name === "量仓分析" ? ["CJL", "CCL"] : []);
      for (const entry of entries) {
        if (shapes.includes(entry.name) || shapes.includes(entry.file.replace(/\.XTRD$/i, ""))) continue;
        const normalized = normalizeHyperStudy(entry.name);
        if (seen.has(normalized)) continue;
        seen.add(normalized);
        const target = targetFor(entry.property);
        const current = target === "main" ? hyperMainStudies() : [hyperSubStudies()[target]];
        items.push(action(entry.encrypted ? `${entry.name} [加密]` : entry.name, () => chooseStudy(entry.name, target), {
          disabled: !!entry.encrypted,
          checked: current.includes(normalized),
        }));
      }
      items.push(separator);
      items.push(action("更多指标…", () => {
        const target = pane === "main" ? fallback : pane;
        closeStudyMenu();
        hyperStudyTarget.set(target);
        studyMenu.set(target);
        moreCategory.set(name);
        moreStudies.set(true);
      }));
      return sub(label, items);
    };

    const items: Entry[] = [];
    if (menu) {
      items.push(action(menu.watched() ? "移出自选" : "加入自选", () => menu.toggleWatch(), { disabled: !detail }));
      const alertItems: Entry[] = [action("打开价格预警", () => menu.alert())];
      if (l && position.x >= LEFT && position.x <= LEFT + l.plot && position.y >= 0 && position.y <= l.main.height) {
        const value = yToPrice(position.y, l.main.height, l.domain[0], l.domain[1]);
        if (Number.isFinite(value) && value > 0) {
          const text = Number(value.toPrecision(8)).toFixed(12).replace(/0+$/, "").replace(/\.$/, "");
          alertItems.push(action(`在此价格设置预警 ${text}`, () => menu.alert(text)));
        }
      }
      items.push(sub("价格预警", alertItems));
      const contracts: Entry[] = [
        action("上一个合约", () => menu.step(-1)),
        action("下一个合约", () => menu.step(1)),
        action("返回合约列表", () => menu.back()),
      ];
      if (catalog.length) {
        contracts.push(separator);
        const contractItem = (c: { symbol: string; name: string }) =>
          action(c.name && c.name !== c.symbol ? `${c.symbol} ${c.name}` : c.symbol, () => menu.openContract(c.symbol), {
            checked: c.symbol === detail?.instrument?.symbol,
          });
        for (let i = 0; i < catalog.length; i += 25) {
          const group = catalog.slice(i, i + 25);
          if (catalog.length <= 25) contracts.push(...group.map(contractItem));
          else contracts.push(sub(`${group[0].symbol} – ${group[group.length - 1].symbol}`, group.map(contractItem)));
        }
      }
      items.push(sub("选择合约", contracts));
      items.push(sub("分析周期", Object.keys(PERIOD_NAMES).map((value) =>
        action(PERIOD_NAMES[value], () => menu.setInterval(value), { checked: detail?.interval === value }))));
      items.push(separator);
    }

    items.push(sub("技术指标", [
      category("K线形态指标（主图）", "K线形态", "main"),
      category("趋势分析指标（主图）", "趋势分析", "main"),
      category("摆动分析", "摆动分析", 1),
      category("量仓分析", "量仓分析", 0),
      category("编写示例", "编写示例", 1),
      category("其他", "其他", 1),
      ...userCategories().map((name) => category(name, name, 1)),
      separator,
      action(pane === "main" ? "选择主图指标…" : `选择副图${pane + 1}指标…`, () => toggleStudyMenu(pane)),
    ], !candles));
    items.push(action("设置指标参数", () => {
      hyperStudyTarget.set(pane);
      openIndicatorParams();
    }, { disabled: !candles }));
    items.push(sub("坐标", [
      toggle("显示横坐标区", klineShowXAxis, line),
      toggle("显示纵坐标区", klineShowYAxis, line),
      action("恢复默认纵向比例", () => verticalScale.set(1), { disabled: !candles || verticalScale() === 1 }),
    ]));

    const draw = (tool: DrawTool) => action(tool, () => {
      klineHideDrawings.set(false);
      hyperRange.set(false);
      rangeStart.set(null);
      setDrawTool(tool);
    });
    items.push(sub("画线分析", [
      action("画线工具箱", () => klineChartToolsOpen.set(true)),
      action("画线管理", () => klineDrawManagerOpen.set(true)),
      separator,
      ...(["水平线", "趋势线", "射线", "线段", "通道线", "黄金率", "矩形"] as DrawTool[]).map(draw),
    ], !candles));
    items.push(action("叠加/删除技术指标", () => {
      hyperStudyTarget.set(pane);
      indicatorOverlayOpen.set(true);
    }, { disabled: !candles }));
    items.push(sub("最近时间范围", [
      ...[1, 2, 5].map((days) => action(`最近${days}天`, () => showRecent(days))),
      separator,
      action("恢复默认显示范围", () => {
        latest();
        lockedCount.set(null);
        zoom.set(null);
      }),
    ], !candles || !detail?.candles?.length));
    items.push(sub("调整图表显示", [
      toggle("临时隐藏手工画线", klineHideDrawings, !candles),
      toggle("临时隐藏主图指标线", klineHideMainIndicators, !candles),
      toggle("临时放大k线图主图", enlargeMain, !candles),
      action("临时纵向放大显示比例", () => verticalScale.set(Math.min(4, verticalScale() * 1.2)), { disabled: !candles }),
      action("临时纵向压缩显示比例", () => verticalScale.set(Math.max(0.4, verticalScale() / 1.2)), { disabled: !candles }),
      separator,
      menu ? toggle("显示价格预警线", showAlerts) : null,
      menu ? action("显示右侧盘口信息", () => menu.togglePanel(), { checked: menu.panelOpen() }) : null,
      toggle("显示波段高低价", klineShowSwingPrices, !candles),
      toggle("显示日期分割线（UTC）", showDaySplit, !candles || ["1d", "3d", "1w", "1M"].includes(detail?.interval ?? "")),
      toggle("显示横坐标线", klineShowXGrid, !candles),
      toggle("显示纵坐标线", klineShowYGrid, !candles),
      toggle("主图纵向范围考虑所有附属指标", includeOverlays, !candles),
    ]));
    items.push(separator);
    if (menu) items.push(action("重传数据", () => menu.refresh(), { disabled: !detail }));
    items.push(sub("更多...", [
      action("回到最新的k线位置", latest, { disabled: !candles }),
      action("放大", () => changeZoom("in"), { disabled: !candles }),
      action("缩小", () => changeZoom("out"), { disabled: !candles }),
      action("向左平移", () => controller.run("left"), { disabled: !candles }),
      action("向右平移", () => controller.run("right"), { disabled: !candles }),
      action("区间统计/放大", () => controller.run("range"), { disabled: !candles }),
      action("加载更早K线", () => props.onOlder?.(), { disabled: !candles || !props.onOlder }),
      ...(menu ? [
        separator,
        ...(detail?.instrument?.key?.marketType === "spot"
          ? [action("现货资料", () => menu.openTab("合约资料"))]
          : ["资金费率", "持仓量", "合约资料"].map((tab) => action(tab, () => menu.openTab(tab)))),
      ] : []),
    ]));
    await Menu.popup(items, pagePosition);
  };

  const copyHyperDrawing = async (id: number) => {
    const source = klineDrawings().find((row) => row.id === id);
    const l = layout();
    if (!source || !l) return;
    const lower = -(l.domain[1] - l.domain[0]) * 0.04;
    const bars = allDrawingBars();
    const next = shiftDrawing(source, bars, 3, lower, (v) => v)
      ?? shiftDrawing(source, bars, -3, lower, (v) => v)
      ?? shiftDrawing(source, bars, 0, lower, (v) => v);
    if (!next) return;
    const copy = await addDrawing({ ...next, id: 0 });
    if (copy != null) selectDrawing(copy);
  };

  const headerMas = computed(() => (data()?.mas ?? []).map((ma) => ({ period: ma.period, color: ma.color })), {
    equals: (a, b) => a.length === b.length && a.every((v, i) => v.period === b[i].period && v.color === b[i].color),
  });
  const headerStudies = computed(() => (data()?.mainStudies ?? []).map((s) => ({ name: s.name, error: s.error })), {
    equals: (a, b) => a.length === b.length && a.every((v, i) => v.name === b[i].name && v.error === b[i].error),
  });
  const headerLines = computed(() => (data()?.mainStudies ?? []).map((s) =>
    hyperFormulaTitle(s.views).map((v, i) => ({ name: `${i}:${v.line.name}`, color: v.color }))), {
    equals: (a, b) => a.length === b.length && a.every((lines, i) =>
      lines.length === b[i].length && lines.every((v, j) => v.name === b[i][j].name && v.color === b[i][j].color)),
  });

  return (
    <View class="min-h-0 min-w-0 flex-1 bg-[#000000]">
      <View class="shrink-0 flex-row items-center gap-x-2 px-2" style={{ height: 20 }}
        onContextMenu={(e) => void chartContext({ x: LEFT, y: 0 }, e.pagePosition)}>
       <View class="min-w-0 flex-1 flex-row items-center gap-x-2 overflow-hidden">
        <Text raw class="shrink-0 text-xs text-[#d0d0d0]">{data() ? `${props.detail()?.instrument?.key?.marketType === "spot" ? `${props.detail()?.quote?.displaySymbol ?? data()?.symbol} [${data()?.symbol}]` : data()?.symbol}(Hyperliquid)  ${PERIOD_NAMES[data()?.interval ?? ""] ?? data()?.interval}  ${active() ? timeText(active()?.t, data()?.interval ?? "", true) : ""}` : ""}</Text>
        {data()?.line ? (
          <>
            <Text class="text-xs text-[#f2f2f2]">白色：价格　黄色：估算均价（1分钟K线）</Text>
            <Text raw class="text-xs text-[#f2f2f2]">{price(active()?.c)}</Text>
          </>
        ) : (
          <>
            <View class="shrink-0" accessibilityLabel="Hyperliquid主图指标菜单"
              onPress={() => toggleStudyMenu("main")}
              onContextMenu={(e) => studyContext("main", e.pagePosition)}>
              <MenuName text={() => {
                const first = hyperMainStudies()[0];
                if (!first) return "选择指标";
                return first === "均线" ? `MA组合(${maPeriods().join(",")})` : first;
              }} />
            </View>
            <Each of={headerMas()} key={(ma) => ma.period}>
              {(ma, i) => (
                <Text raw class="text-xs" style={{ color: ma().color }}>
                  {`MA${ma().period} ${Number.isFinite(data()?.mas[i()]?.values[activeIndex()]) ? numeric(data()?.mas[i()]?.values[activeIndex()]) : "----"}`}
                </Text>
              )}
            </Each>
            <Each of={headerStudies()} key={(overlay) => overlay.name}>
              {(overlay, i) => (
                <View class="shrink-0 flex-row items-center gap-x-2">
                  {hyperMainStudies()[0] !== overlay().name || overlay().error ? (
                    <Text raw class="text-xs" style={{ color: overlay().error ? "#ff8080" : CHART.yellow }}>
                      {overlay().error ? `${overlay().name}：${overlay().error}` : overlay().name}
                    </Text>
                  ) : null}
                  <Each of={headerLines()[i()] ?? []} key={(v) => v.name}>
                    {(line, j) => (
                      <Text raw class="text-xs" style={{ color: line().color }}>
                        {(() => {
                          const current = data()?.mainStudies[i()];
                          const v = current ? hyperFormulaTitle(current.views)[j()] : undefined;
                          return v ? `${v.line.name} ${Number.isFinite(v.values[activeIndex()]) ? subPaneText(current!.name, v.values[activeIndex()]) : "----"}` : "";
                        })()}
                      </Text>
                    )}
                  </Each>
                </View>
              )}
            </Each>
          </>
        )}
        {data()?.line ? <Text class="text-xs text-muted-foreground">{`本地 ADX(14)：${fmt(props.detail()?.adx14, 2)}`}</Text> : null}
        {data()?.interval === "1M" ? (
          <Text class="text-xs text-muted-foreground">UTC 自然月，由日 K 线合成</Text>
        ) : data()?.interval === "1w" ? (
          <Text class="text-xs text-muted-foreground">周 K 线时间边界以 Hyperliquid 返回值为准（UTC）</Text>
        ) : null}
       </View>
        <View class="shrink-0 flex-row items-center gap-2">
        {data() && !data()?.line && props.detail()?.instrument?.key?.marketType !== "spot" ? (
          <Text class="text-xs text-sidebar-foreground" accessibilityLabel="切换Hyperliquid副图"
            onPress={() => hyperSubStudies.set([hyperSubStudies()[0], hyperSubStudies()[1] === "CCL" ? "MACD" : "CCL"])}>
            {hyperSubStudies()[1] === "CCL" ? "副图：MACD" : "副图：持仓"}
          </Text>
        ) : null}
        {data()?.panned ? (
          <Text class="text-xs text-[#dcdc0a]" accessibilityLabel="Hyperliquid图表回到最新" onPress={latest}>回到最新</Text>
        ) : null}
        {data()?.interval !== "timeshare" ? (
          <>
            <Text class="text-xs text-sidebar-foreground" accessibilityLabel="放大Hyperliquid图表" onPress={() => changeZoom("in")}>放大</Text>
            <Text class="text-xs text-sidebar-foreground" accessibilityLabel="缩小Hyperliquid图表" onPress={() => changeZoom("out")}>缩小</Text>
          </>
        ) : null}
        </View>
      </View>
      <View class="relative min-h-0 flex-1 overflow-hidden"
        accessibilityLabel="Hyperliquid图表区域"
        onLayout={(e) => {
          const next = e.bounds.size;
          if (size().width !== next.width || size().height !== next.height) size.set({ width: next.width, height: next.height });
        }}
        style={{ cursor: hyperRange() || klineDrawTool() !== "选择" ? "crosshair" : undefined }}
        onPressDown={(e) => {
          const d = data();
          if (!d || d.line) return;
          if (hyperRange()) {
            pickRange(e.position);
            return;
          }
          if (drawings.press(e.position)) return;
          stopDrag();
          applyPendingPan();
          const current = data();
          const l = layout();
          if (!current || !l || !current.candles.length) return;
          const polling = Core.leftButtonDown();
          drag = {
            key: current.key,
            x: e.pagePosition.x,
            endTime: current.candles[current.candles.length - 1].t,
            screenX: Core.cursorScreenX(),
            polling,
            step: bandStep(current.bars.length, l.plot),
            lastDelta: 0,
          };
          if (polling) {
            const scale = pixelRatio() || 1;
            dragTimer = setInterval(() => {
              if (!drag || disposed || currentWorkspace() !== "quotes" || drag.key !== seriesKey()) {
                stopDrag();
                return;
              }
              moveDrag((Core.cursorScreenX() - drag.screenX) / scale);
              if (!Core.leftButtonDown()) stopDrag();
            }, 16);
          }
        }}
        onPressUp={(e) => {
          if (!Core.leftButtonDown()) stopDrag();
          drawings.release(e.position);
        }}
        onMouseUp={(e) => {
          if (!Core.leftButtonDown()) stopDrag();
          if (e.button == null || e.button === "left") drawings.release(e.position);
        }}
        onContextMenu={(e) => {
          if (klineDrawTool() !== "选择" || hyperRange()) {
            setDrawTool("选择");
            hyperRange.set(false);
            rangeStart.set(null);
            drawings.cancel();
            return;
          }
          if (drawings.context(e.position)) {
            const id = klineSelectedDrawingId();
            const key = seriesKey();
            const isLocked = id != null && lockedDrawings.get().includes(id);
            const valid = () => !disposed && id != null && key === seriesKey() && klineDrawings().some((row) => row.id === id);
            void Menu.popup([
              { label: "画线属性", disabled: id == null, onSelect: () => { if (valid()) { selectDrawing(id); klineDrawPropsId.set(id); } } },
              { label: isLocked ? "解锁画线" : "锁定画线", disabled: id == null, onSelect: () => {
                if (!valid() || id == null) return;
                lockedDrawings.set(isLocked ? lockedDrawings.get().filter((item) => item !== id) : [...lockedDrawings.get(), id]);
              } },
              { label: "复制画线", disabled: id == null, onSelect: () => { if (valid() && id != null) void copyHyperDrawing(id); } },
              { type: "separator" },
              { label: "删除画线", disabled: id == null || isLocked, onSelect: () => {
                if (valid() && id != null && !lockedDrawings.get().includes(id)) {
                  selectDrawing(id);
                  void removeSelectedDrawing();
                }
              } },
            ], e.pagePosition);
          } else {
            void chartContext(e.position, e.pagePosition);
          }
        }}
        onMouseMove={(e) => {
          drawings.move(e.position, e.pressedButton === "left");
          if (drag) {
            const l = layout();
            if (!l || drag.key !== seriesKey() || (e.pressedButton !== "left" && !Core.leftButtonDown())) {
              stopDrag();
            } else {
              if (drag.polling) {
                moveDrag((Core.cursorScreenX() - drag.screenX) / (pixelRatio() || 1));
              } else {
                moveDrag(e.pagePosition.x - drag.x);
              }
              if (hover() !== null) hover.set(null);
              return;
            }
          }
          hover.set({ x: e.position.x, y: e.position.y });
        }}
        onMouseLeave={() => {
          hover.set(null);
          if (!drag?.polling || !Core.leftButtonDown()) stopDrag();
        }}
        onWheel={(e) => {
          applyPendingPan();
          const l = layout();
          if (!l || l.d.line) return;
          const sideways = e.modifiers.shift ? e.delta.y : Math.abs(e.delta.x) > Math.abs(e.delta.y) ? e.delta.x : 0;
          if (sideways !== 0) {
            const pixels = e.deltaMode === "lines" ? sideways * 24 : sideways;
            const bars = Math.sign(pixels) * Math.max(1, Math.round(Math.abs(pixels) / bandStep(l.d.bars.length, l.plot)));
            panTo(l.d.end + bars, bars < 0);
          } else if (e.delta.y !== 0) {
            changeZoom(e.delta.y < 0 ? "in" : "out");
          }
        }}>
        <Canvas class="absolute inset-0" style={{ pointerEvents: "none" }} accessibilityLabel="Hyperliquid图表" draw={paint} />
        {hyperRange() || (rangeStats() && rangeStats()?.key === seriesKey()) ? (
          <View class="absolute z-20 flex-row flex-wrap items-center gap-2 border border-[#806020] bg-[#000000] px-2 py-1"
            style={{ bottom: 28, left: LEFT + 4, maxWidth: Math.max(200, size().width - LEFT - 8) }}
            accessibilityLabel="Hyperliquid区间统计">
            {hyperRange() ? (
              <Text class="text-xs text-[#dcdc0a]">{rangeStart() ? "请点击区间终点" : "请点击区间起点"}</Text>
            ) : (
              <Text raw class="text-xs text-[#f2f2f2]">
                {(() => {
                  const r = rangeStats();
                  if (!r) return "";
                  const change = r.open ? (r.close - r.open) / r.open * 100 : 0;
                  return `区间 ${r.count} 根　开盘 ${numeric(r.open)}　收盘 ${numeric(r.close)}　最高 ${numeric(r.high)}　最低 ${numeric(r.low)}　涨跌幅 ${change.toFixed(2)}%　成交量 ${volumeText(r.volume)}`;
                })()}
              </Text>
            )}
            <Text class="text-xs text-[#dcdc0a]" accessibilityLabel="关闭Hyperliquid区间统计" onPress={() => {
              hyperRange.set(false);
              rangeStart.set(null);
              rangeStats.set(null);
            }}>关闭</Text>
          </View>
        ) : null}
        {hoverIndex() != null && active() && klineDrawTool() === "选择" && !hyperRange() ? (
          <View class="absolute z-10 border border-[#be140a] bg-[#000000] px-2 py-1"
            style={{ top: 4, left: (hover()?.x ?? 0) < size().width / 2 ? Math.max(LEFT, size().width - 250) : LEFT + 4, width: 240, pointerEvents: "none" }}>
            <Text raw class="text-xs text-[#f2f2f2]">{timeText(active()?.t ?? 0, data()?.interval ?? "", true)}</Text>
            <View class="flex-row">
              <Text raw class="flex-1 text-xs text-[#d0d0d0]">{`开盘 ${price(active()?.o)}`}</Text>
              <Text raw class="flex-1 text-xs text-[#d0d0d0]">{`最高 ${price(active()?.h)}`}</Text>
            </View>
            <View class="flex-row">
              <Text raw class="flex-1 text-xs text-[#d0d0d0]">{`最低 ${price(active()?.l)}`}</Text>
              <Text raw class="flex-1 text-xs text-[#d0d0d0]">{`收盘 ${price(active()?.c)}`}</Text>
            </View>
            <Text raw class="text-xs text-[#d0d0d0]">{`成交量 ${fmt(active()?.v, 8)}`}</Text>
          </View>
        ) : null}
        {!data()?.candles.length ? (
          <View class="absolute inset-0 items-center justify-center">
            <Text class="text-xs text-muted-foreground">{props.detail()?.loading ? "正在加载K线…" : "暂无K线数据"}</Text>
          </View>
        ) : null}
        {showSubStudyMenus() ? (
          <>
            {([0, 1] as const).map((index) => (
              <View class="absolute z-20 bg-[#000000]"
                style={{ left: LEFT + 4, top: subStudyTop(index) + 1, height: 17 }}
                accessibilityLabel={`Hyperliquid副图${index + 1}指标菜单`}
                onPress={() => toggleStudyMenu(index)}
                onContextMenu={(e) => studyContext(index, e.pagePosition)}>
                <MenuName text={() => {
                  const selected = data()?.subStudies[index];
                  return selected ? subPaneLabel(selected.name, selected.custom) : "";
                }} />
              </View>
            ))}
          </>
        ) : null}
        {activeStudyMenu() != null ? (
          moreStudies() ? (
            <View class="absolute inset-0 z-50" onPress={closeStudyMenu}>
              <View class="absolute flex-col border border-[#a0a0a0] bg-[#f0f0f0]"
                style={{ left: Math.min(LEFT, Math.max(0, size().width - 300)), top: 8, width: Math.min(460, Math.max(240, size().width - 16)), height: Math.min(440, Math.max(160, size().height - 16)) }}
                accessibilityLabel="Hyperliquid全部指标">
                <View class="h-7 shrink-0 flex-row items-center justify-between border-b border-[#a0a0a0] px-2">
                  <Text class="text-xs text-black">{studyMenu() === "main" ? "选择主图指标" : `选择副图${Number(studyMenu()) + 1}指标`}</Text>
                  <Text class="text-xs text-black" accessibilityLabel="关闭Hyperliquid全部指标" onPress={closeStudyMenu}>关闭</Text>
                </View>
                <View class="min-h-0 flex-1 flex-row">
                  <Scroll class="w-28 shrink-0 border-r border-[#c0c0c0]">
                    {[...new Set(formulaLibrary().map((entry) => entry.category))].map((category) => (
                      <Text raw class={`px-2 py-1 text-xs ${moreCategory() === category ? "bg-[#c4dcf4] text-[#0050c0]" : "text-black hover:bg-[#e0e0e0]"}`}
                        accessibilityLabel={`Hyperliquid指标分类 ${category}`}
                        onPress={() => moreCategory.set(category)}>{category}</Text>
                    ))}
                  </Scroll>
                  <Scroll class="min-w-0 flex-1">
                    {formulaLibrary().filter((entry) => entry.category === moreCategory()).map((entry) => (
                      <Text raw class={`px-2 py-1 text-xs ${entry.encrypted ? "text-[#888888]" : "text-black hover:bg-[#c4dcf4]"}`}
                        accessibilityLabel={`Hyperliquid选择指标 ${entry.name}`}
                        onPress={() => {
                          const pane = studyMenu();
                          if (pane != null) chooseStudy(entry.name, pane);
                        }}>{entry.encrypted ? `${entry.name} [加密]` : entry.name}</Text>
                    ))}
                  </Scroll>
                </View>
              </View>
            </View>
          ) : <HyperStudyMenu pane={studyMenu()!} />
        ) : null}
      </View>
    </View>
  );
}

