// SPDX-License-Identifier: GPL-3.0-only
import type { CanvasRenderingContext2D } from "nsh";
import type { FormulaLineDto, HistoryBarDto } from "quantfalcon-native";
import { bandCenterX, bandStep, priceToY } from "../chart-geom";
import { FORMULA_ICON_CELL, FORMULA_ICON_COLUMNS, FORMULA_ICON_SHEET, formulaIconIndex } from "./formula-icons";

export const CHART = {
  up: "#ff3c3c",
  down: "#00f0f0",
  flat: "#e7e7e7",
  border: "#be140a",
  grid: "#840000",
  line: "#e7e7e7",
  label: "#808080",
  yellow: "#dcdc0a",
} as const;

export const CHART_FONT = '12px "Microsoft YaHei"';
/** Share of a sub pane's height that CCL change bars fill at their peak. */
const CCL_BAR_SHARE = 0.45;

/** The plot inside a pane, in points. `px` is one physical pixel. */
export interface PaneFrame {
  left: number;
  top: number;
  width: number;
  height: number;
  /** Right edge of the pane. Lines run past the plot to it. */
  right: number;
  px: number;
}

export interface PlotPoint {
  x: number;
  y: number;
}

/** Centre of the physical pixel row or column that holds `value`. */
export function hairline(value: number, px: number): number {
  return (Math.floor(value / px + 1e-6) + 0.5) * px;
}

function pixelEdge(value: number, px: number): number {
  return Math.round(value / px) * px;
}

function clean(value: number): number {
  return Number(value.toPrecision(12));
}

export function mainPriceTicks(low: number, high: number): number[] {
  const range = high - low;
  if (!Number.isFinite(range) || range <= 0) return [];
  const floor = low + range * 0.04;
  for (let power = Math.ceil(Math.log10(range)); power > Math.log10(range) - 3; power -= 1) {
    for (const digit of [4, 2, 1]) {
      const step = digit * 10 ** power;
      const first = Math.ceil(floor / step - 1e-9);
      if ((first + 1) * step <= high) return [clean(first * step), clean((first + 1) * step)];
    }
  }
  return [];
}

/** Volume lines: about half of the axis top, and its double when it fits. */
export function volumeTicks(top: number, limit: number): number[] {
  if (!Number.isFinite(top) || top <= 0) return [];
  const step = Number((top / 2.1).toPrecision(2));
  return [step, step * 2].filter((value) => value > 0 && value <= limit).map(clean);
}

/** Round steps of 1, 2 or 5 × 10ⁿ, about a third of the span apart. */
export function studyTicks(low: number, high: number, limit = high): number[] {
  const span = high - low;
  if (!Number.isFinite(span) || span <= 0) return [];
  const raw = span / 3;
  const base = 10 ** Math.floor(Math.log10(raw));
  const step = (raw / base >= 5 ? 5 : raw / base >= 2 ? 2 : 1) * base;
  const ticks: number[] = [];
  for (let index = Math.floor(low / step) + 1; index * step <= limit; index += 1) ticks.push(clean(index * step));
  return ticks;
}

/** Sub pane labels carry the decimals of the price, and small values at least two. */
export function axisText(value: number, decimals = 1): string {
  if (Math.abs(value) >= 100000) return `${clean(Number((value / 10000).toFixed(1)))}万`;
  const digits = Math.max(1, decimals);
  if (value !== 0 && Math.abs(value) < 1) return value.toFixed(Math.max(2, digits));
  return value.toFixed(digits);
}

export function noInterest(bars: HistoryBarDto[]): boolean {
  return bars.every((bar) => !(bar.openInterestValue > 0));
}

export function volumeAxisTop(bars: HistoryBarDto[]): number {
  let max = 1;
  for (const bar of bars) if (bar.volumeValue > max) max = bar.volumeValue;
  return max * 1.08;
}

export function interestChanges(bars: HistoryBarDto[]): number[] {
  return bars.map((bar, index) => {
    const change = index === 0 ? 0 : bar.openInterestValue - bars[index - 1].openInterestValue;
    return Number.isFinite(change) ? change : 0;
  });
}

export function interestAxisTop(bars: HistoryBarDto[]): number {
  let peak = 1;
  for (const change of interestChanges(bars)) peak = Math.max(peak, Math.abs(change));
  return peak / CCL_BAR_SHARE;
}

/** Moving average per bar; NaN until `period` bars exist. */
export function movingAverage(closes: number[], period: number): number[] {
  let sum = 0;
  let missing = 0;
  return closes.map((close, index) => {
    if (Number.isFinite(close)) sum += close;
    else missing += 1;
    const old = index >= period ? closes[index - period] : 0;
    if (Number.isFinite(old)) sum -= old;
    else missing -= 1;
    return index + 1 < period || missing > 0 ? Number.NaN : sum / period;
  });
}

export const MA_ALGORITHMS = ["算数平均MA", "线性加权EMA2", "指数加权EXPMA", "三角TRMA", "时间序列TSMA"];

/** An average of MA组合 by the chosen algorithm. */
export function averageBy(algorithm: string, closes: number[], period: number): number[] {
  if (algorithm === "指数加权EXPMA") {
    let last = Number.NaN;
    return closes.map((close) => {
      if (Number.isFinite(close)) last = Number.isFinite(last) ? last + (2 / (period + 1)) * (close - last) : close;
      return last;
    });
  }
  if (algorithm === "三角TRMA") {
    const first = Math.ceil(period / 2);
    return movingAverage(movingAverage(closes, first), period % 2 === 0 ? first + 1 : first);
  }
  if (algorithm !== "线性加权EMA2" && algorithm !== "时间序列TSMA") return movingAverage(closes, period);
  const weights = (period * (period + 1)) / 2;
  const spread = (period * (period * period - 1)) / 12;
  return closes.map((_, index) => {
    if (index + 1 < period) return Number.NaN;
    let sum = 0;
    let weighted = 0;
    for (let at = 1; at <= period; at += 1) {
      const close = closes[index - period + at];
      sum += close;
      weighted += at * close;
    }
    if (algorithm === "线性加权EMA2") return weighted / weights;
    if (spread === 0) return Number.NaN;
    // The straight line through the closes, one bar on.
    const slope = (weighted - (sum * (period + 1)) / 2) / spread;
    return sum / period + (slope * (period + 1)) / 2;
  });
}

function frameX(frame: PaneFrame, count: number) {
  return (index: number) => frame.left + bandCenterX(index, count, frame.width);
}

function frameY(frame: PaneFrame, domain: [number, number]) {
  return (value: number) => frame.top + priceToY(value, frame.height, domain[0], domain[1]);
}

/** Physical-pixel body width that leaves a gap between neighbours. */
function bodyWidth(frame: PaneFrame, count: number): number {
  const pixels = Math.max(1, Math.round((bandStep(count, frame.width) * 0.86) / frame.px));
  return pixels * frame.px;
}

export function strokeSegment(
  cx: CanvasRenderingContext2D,
  color: string,
  width: number,
  x1: number,
  y1: number,
  x2: number,
  y2: number,
) {
  cx.strokeStyle = color;
  cx.lineWidth = width;
  cx.beginPath();
  cx.moveTo(x1, y1);
  cx.lineTo(x2, y2);
  cx.stroke();
}

export function paintGridRows(cx: CanvasRenderingContext2D, frame: PaneFrame, rows: number[]) {
  if (rows.length === 0) return;
  cx.setLineDash([3 * frame.px, 3 * frame.px]);
  for (const row of rows) {
    const y = hairline(row, frame.px);
    strokeSegment(cx, CHART.grid, frame.px, frame.left, y, frame.right, y);
  }
  cx.setLineDash([]);
}

export function paintGridColumns(cx: CanvasRenderingContext2D, frame: PaneFrame, columns: number[]) {
  if (columns.length === 0) return;
  cx.setLineDash([3 * frame.px, 3 * frame.px]);
  for (const column of columns) {
    const x = hairline(column, frame.px);
    strokeSegment(cx, CHART.grid, frame.px, x, 0, x, frame.top + frame.height);
  }
  cx.setLineDash([]);
}

/** Solid top border and left axis line. The marker shows the active pane. */
export function paintPaneBorder(cx: CanvasRenderingContext2D, frame: PaneFrame, from: number, active: boolean) {
  const { px } = frame;
  const top = hairline(0, px);
  const axis = hairline(frame.left, px);
  strokeSegment(cx, CHART.border, px, from, top, frame.right, top);
  strokeSegment(cx, CHART.border, px, axis, 0, axis, frame.top + frame.height);
  if (!active) return;
  cx.fillStyle = CHART.up;
  cx.beginPath();
  cx.moveTo(frame.right - 7, 1);
  cx.lineTo(frame.right, 1);
  cx.lineTo(frame.right, 8);
  cx.closePath();
  cx.fill();
}

export function clipTo(cx: CanvasRenderingContext2D, frame: PaneFrame, paint: () => void) {
  cx.save();
  cx.beginPath();
  cx.rect(frame.left, frame.top, frame.right - frame.left, frame.height);
  cx.clip();
  paint();
  cx.restore();
}

export function strokePoints(
  cx: CanvasRenderingContext2D,
  points: PlotPoint[],
  color: string,
  width: number,
  dash: number[] = [],
) {
  if (points.length < 2) return;
  cx.strokeStyle = color;
  cx.lineWidth = width;
  cx.lineJoin = "round";
  if (dash.length > 0) cx.setLineDash(dash);
  cx.beginPath();
  cx.moveTo(points[0].x, points[0].y);
  for (let index = 1; index < points.length; index += 1) cx.lineTo(points[index].x, points[index].y);
  cx.stroke();
  if (dash.length > 0) cx.setLineDash([]);
}

/** A line through the finite values, one per bar. */
export function paintSeries(
  cx: CanvasRenderingContext2D,
  frame: PaneFrame,
  values: number[],
  count: number,
  domain: [number, number],
  color: string,
  width = frame.px,
  dash: number[] = [],
) {
  const xOf = frameX(frame, count);
  const yOf = frameY(frame, domain);
  const points: PlotPoint[] = [];
  for (let index = 0; index < count; index += 1) {
    const value = values[index];
    if (Number.isFinite(value)) points.push({ x: xOf(index), y: yOf(value) });
  }
  strokePoints(cx, points, color, width, dash);
}

export interface CandlePaint {
  color: string;
  hollow: boolean;
}

/** Up candles are hollow, down candles solid, unchanged ones a white cross. */
export function paintCandles(
  cx: CanvasRenderingContext2D,
  frame: PaneFrame,
  bars: HistoryBarDto[],
  domain: [number, number],
  override?: (CandlePaint | null)[],
) {
  const { px } = frame;
  const xOf = frameX(frame, bars.length);
  const yOf = frameY(frame, domain);
  const width = bodyWidth(frame, bars.length);
  const groups = new Map<string, { color: string; hollow: boolean; items: number[] }>();
  bars.forEach((bar, index) => {
    const own = override?.[index];
    const change = bar.closeValue - bar.openValue;
    const color = own?.color ?? (change > 0 ? CHART.up : change < 0 ? CHART.down : CHART.flat);
    const hollow = own?.hollow ?? change > 0;
    const key = `${color}|${hollow}`;
    const group = groups.get(key) ?? { color, hollow, items: [] };
    group.items.push(index);
    groups.set(key, group);
  });
  for (const { color, hollow, items } of groups.values()) {
    cx.strokeStyle = color;
    cx.fillStyle = color;
    cx.lineWidth = px;
    // A body narrower than three pixels has no inside: the bar is one line.
    const outlined = hollow && width >= 3 * px - 1e-6;
    cx.beginPath();
    for (const index of items) {
      const bar = bars[index];
      const x = hairline(xOf(index), px);
      const high = yOf(bar.highValue);
      const low = yOf(bar.lowValue);
      const top = Math.min(yOf(bar.openValue), yOf(bar.closeValue));
      const bottom = Math.max(yOf(bar.openValue), yOf(bar.closeValue));
      if (outlined) {
        cx.moveTo(x, Math.min(high, low));
        cx.lineTo(x, top);
        cx.moveTo(x, bottom);
        cx.lineTo(x, Math.max(high, low));
        const left = hairline(x - width / 2, px);
        const y = hairline(top, px);
        cx.rect(left, y, width - px, Math.max(0, hairline(bottom, px) - y));
      } else {
        cx.moveTo(x, Math.min(high, low));
        cx.lineTo(x, Math.max(high, low, Math.min(high, low) + px));
      }
    }
    cx.stroke();
    if (outlined) continue;
    cx.beginPath();
    for (const index of items) {
      const bar = bars[index];
      const top = pixelEdge(Math.min(yOf(bar.openValue), yOf(bar.closeValue)), px);
      const bottom = pixelEdge(Math.max(yOf(bar.openValue), yOf(bar.closeValue)), px);
      cx.rect(pixelEdge(hairline(xOf(index), px) - width / 2, px), top, width, Math.max(px, bottom - top));
    }
    cx.fill();
  }
}

/** 竹线: a stem with an opening tick on the left and a closing one on the right. */
export function paintBamboo(cx: CanvasRenderingContext2D, frame: PaneFrame, bars: HistoryBarDto[], domain: [number, number]) {
  const { px } = frame;
  const xOf = frameX(frame, bars.length);
  const yOf = frameY(frame, domain);
  const half = bodyWidth(frame, bars.length) / 2;
  for (const up of [true, false]) {
    cx.strokeStyle = up ? CHART.up : CHART.down;
    cx.lineWidth = px;
    cx.beginPath();
    bars.forEach((bar, index) => {
      if (bar.closeValue >= bar.openValue !== up) return;
      const x = hairline(xOf(index), px);
      const open = hairline(yOf(bar.openValue), px);
      const close = hairline(yOf(bar.closeValue), px);
      cx.moveTo(x, yOf(bar.highValue));
      cx.lineTo(x, yOf(bar.lowValue));
      cx.moveTo(x - half, open);
      cx.lineTo(x, open);
      cx.moveTo(x, close);
      cx.lineTo(x + half, close);
    });
    cx.stroke();
  }
}

/** 宝塔线: a block from the previous close to this close. */
export function paintTower(cx: CanvasRenderingContext2D, frame: PaneFrame, bars: HistoryBarDto[], domain: [number, number]) {
  const xOf = frameX(frame, bars.length);
  const yOf = frameY(frame, domain);
  const width = bodyWidth(frame, bars.length);
  for (const up of [true, false]) {
    cx.fillStyle = up ? CHART.up : CHART.down;
    cx.beginPath();
    bars.forEach((bar, index) => {
      const prev = index === 0 ? bar.openValue : bars[index - 1].closeValue;
      if (bar.closeValue >= prev !== up) return;
      const top = Math.min(yOf(prev), yOf(bar.closeValue));
      cx.rect(xOf(index) - width / 2, top, width, Math.max(frame.px, Math.abs(yOf(prev) - yOf(bar.closeValue))));
    });
    cx.fill();
  }
}

export interface PaneBar {
  index: number;
  from: number;
  to: number;
  color: string;
  hollow: boolean;
}

/** Vertical bars between two values: volume, position change, formula sticks. */
export function paintBars(
  cx: CanvasRenderingContext2D,
  frame: PaneFrame,
  bars: PaneBar[],
  count: number,
  domain: [number, number],
) {
  const { px } = frame;
  const xOf = frameX(frame, count);
  const yOf = frameY(frame, domain);
  const width = bodyWidth(frame, count);
  const groups = new Map<string, PaneBar[]>();
  for (const bar of bars) {
    const key = `${bar.color}|${bar.hollow}`;
    const group = groups.get(key);
    if (group) group.push(bar);
    else groups.set(key, [bar]);
  }
  for (const group of groups.values()) {
    const { color, hollow } = group[0];
    const outlined = hollow && width >= 3 * px - 1e-6;
    cx.strokeStyle = color;
    cx.fillStyle = color;
    cx.lineWidth = px;
    cx.beginPath();
    for (const bar of group) {
      const top = Math.min(yOf(bar.from), yOf(bar.to));
      const height = Math.max(px, Math.abs(yOf(bar.from) - yOf(bar.to)));
      const left = hairline(xOf(bar.index), px) - width / 2;
      if (outlined) cx.rect(hairline(left, px), hairline(top, px), width - px, height);
      else cx.rect(pixelEdge(left, px), pixelEdge(top, px), width, height);
    }
    if (outlined) cx.stroke();
    else cx.fill();
  }
}

export function volumeBars(bars: HistoryBarDto[]): PaneBar[] {
  return bars.map((bar, index) => {
    const up = bar.closeValue >= bar.openValue;
    return { index, from: 0, to: bar.volumeValue, color: up ? CHART.up : CHART.down, hollow: up };
  });
}

/** Red for the long side, cyan for the short side; hollow when positions close. */
export function interestBars(bars: HistoryBarDto[]): PaneBar[] {
  return interestChanges(bars).flatMap((change, index) => {
    if (change === 0) return [];
    const priceUp = bars[index].closeValue >= bars[index - 1].closeValue;
    const added = change > 0;
    return [{ index, from: 0, to: Math.abs(change), color: priceUp === added ? CHART.up : CHART.down, hollow: priceUp !== added }];
  });
}

/** Open interest in the upper part of a pane, on its own scale. */
export function paintInterestLine(cx: CanvasRenderingContext2D, frame: PaneFrame, bars: HistoryBarDto[]) {
  if (noInterest(bars)) return;
  let low = Number.POSITIVE_INFINITY;
  let high = Number.NEGATIVE_INFINITY;
  const values = bars.map((bar) => bar.openInterestValue);
  for (const value of values) {
    if (!Number.isFinite(value)) continue;
    low = Math.min(low, value);
    high = Math.max(high, value);
  }
  if (low > high) return;
  const upper = { ...frame, top: frame.top + 4, height: frame.height * 0.5 };
  paintSeries(cx, upper, values, bars.length, high > low ? [low, high] : [low - 1, high + 1], CHART.line);
}

export function paintText(
  cx: CanvasRenderingContext2D,
  text: string,
  x: number,
  y: number,
  color: string,
  align: "left" | "center" | "right" = "left",
) {
  cx.font = CHART_FONT;
  cx.fillStyle = color;
  cx.textAlign = align;
  cx.textBaseline = "middle";
  cx.fillText(text, x, y);
}

export const FORMULA_LINE_COLORS = ["#f2f2f2", "#ffff00", "#ff00ff", "#00e000", "#00c8c8", "#ff3030"];

export function formulaLineColor(line: FormulaLineDto, index: number) {
  return line.color || FORMULA_LINE_COLORS[index % FORMULA_LINE_COLORS.length];
}

export function formulaDash(style: string): number[] {
  if (style === "DOT" || style === "POINTDOT") return [2, 3];
  if (style === "DASH") return [8, 4];
  if (style === "DASHDOT") return [8, 3, 2, 3];
  if (style === "DASHDOTDOT") return [8, 3, 2, 3, 2, 3];
  return [];
}

const STICKS = ["STICK", "COLORSTICK", "VOLSTICK", "VOLUMESTICK", "CENTERSTICK", "OPISTICK", "CJLVOL"];
const RANGES = ["STICKLINE", "FILLRGN"];
const SPECIAL = ["CIRCLEDOT", "CROSSDOT", "VERTLINE", "DRAWLINE", "DRAWSL", "DRAWCOLORLINE", "DRAWCOLORKLINE"];

export function formulaStick(style: string) {
  return STICKS.includes(style) || RANGES.includes(style);
}

/** One formula line cut to the visible bars. */
export interface FormulaView {
  line: FormulaLineDto;
  color: string;
  values: number[];
  from: number[];
  to: number[];
  colors: string[];
  texts: string[];
  segments: { x1: number; y1: number; x2: number; y2: number }[];
}

function runsOf(view: FormulaView, count: number) {
  const runs: { color: string; start: number; end: number }[] = [];
  for (let index = 0; index < count; index += 1) {
    if (!Number.isFinite(view.values[index])) continue;
    const color = view.colors[index] || view.color;
    const last = runs[runs.length - 1];
    if (last && last.end === index - 1 && last.color === color) last.end = index;
    else runs.push({ color, start: last && last.end === index - 1 ? index - 1 : index, end: index });
  }
  return runs;
}

/** Draws applied formulas. Sub panes also draw their stick styles. */
export function paintFormulas(
  cx: CanvasRenderingContext2D,
  frame: PaneFrame,
  views: FormulaView[],
  bars: HistoryBarDto[],
  domain: [number, number],
  sub: boolean,
) {
  const count = bars.length;
  const xOf = frameX(frame, count);
  const yOf = frameY(frame, domain);
  for (const view of views) {
    const { line, color, values } = view;
    const width = Math.max(1, line.width || 1);
    if (!line.nodraw && RANGES.includes(line.style)) {
      paintBars(cx, frame, view.from.flatMap((from, index) => {
        const to = view.to[index];
        if (index >= count || !Number.isFinite(from) || !Number.isFinite(to)) return [];
        return [{ index, from, to, color: line.color || (to >= from ? CHART.up : CHART.down), hollow: false }];
      }), count, domain);
    } else if (!line.nodraw && STICKS.includes(line.style)) {
      if (sub) {
        const volume = line.style === "VOLSTICK" || line.style === "VOLUMESTICK" || line.style === "CJLVOL";
        paintBars(cx, frame, values.flatMap((value, index) => {
          if (index >= count || !Number.isFinite(value)) return [];
          const up = volume ? bars[index].closeValue >= bars[index].openValue : value >= 0;
          return [{ index, from: 0, to: value, color: up ? CHART.up : CHART.down, hollow: volume && up }];
        }), count, domain);
        if (line.style === "CJLVOL") {
          paintSeries(cx, frame, bars.map((bar) => bar.openInterestValue), count, domain, CHART.line);
        }
      }
    } else if (!line.nodraw && !SPECIAL.includes(line.style)) {
      paintSeries(cx, frame, values, count, domain, color, width, formulaDash(line.style));
    } else if (!line.nodraw && line.style === "DRAWCOLORLINE") {
      for (const run of runsOf(view, count)) {
        const points: PlotPoint[] = [];
        for (let index = run.start; index <= run.end; index += 1) points.push({ x: xOf(index), y: yOf(values[index]) });
        strokePoints(cx, points, run.color, width);
      }
    } else if (!line.nodraw && line.style === "VERTLINE") {
      values.forEach((value, index) => {
        if (index >= count || !Number.isFinite(value) || value === 0) return;
        const x = hairline(xOf(index), frame.px);
        strokeSegment(cx, color, frame.px, x, frame.top, x, frame.top + frame.height);
      });
    } else if (!line.nodraw && (line.style === "CIRCLEDOT" || line.style === "CROSSDOT")) {
      values.forEach((value, index) => {
        if (index >= count || !Number.isFinite(value)) return;
        paintText(cx, line.style === "CROSSDOT" ? "×" : "·", xOf(index), yOf(value), color, "center");
      });
    }
    if (view.segments.length > 0) {
      cx.strokeStyle = color;
      cx.lineWidth = width;
      cx.beginPath();
      for (const segment of view.segments) {
        cx.moveTo(xOf(segment.x1), yOf(segment.y1));
        cx.lineTo(xOf(segment.x2), yOf(segment.y2));
      }
      cx.stroke();
    }
    view.texts.forEach((text, index) => {
      const value = values[index];
      if (!text || index >= count || !Number.isFinite(value)) return;
      const icon = formulaIconIndex(text);
      if (icon >= 0) {
        const size = 16;
        const x = xOf(index);
        const y = yOf(value);
        const below = !sub && value <= bars[index].lowValue && bars[index].highValue > bars[index].lowValue;
        const top = Math.min(frame.top + frame.height - size, Math.max(frame.top, below ? y + 2 : y - size - 2));
        cx.drawImage(
          FORMULA_ICON_SHEET,
          (icon % FORMULA_ICON_COLUMNS) * FORMULA_ICON_CELL,
          Math.floor(icon / FORMULA_ICON_COLUMNS) * FORMULA_ICON_CELL,
          FORMULA_ICON_CELL,
          FORMULA_ICON_CELL,
          x - size / 2,
          top,
          size,
          size,
        );
        return;
      }
      paintText(cx, text, xOf(index), Math.max(frame.top + 6, yOf(value) - 6), view.colors[index] || color);
    });
  }
}
