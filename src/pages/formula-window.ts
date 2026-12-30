// SPDX-License-Identifier: GPL-3.0-only
import type { FormulaLineDto, FormulaRunDto } from "quantfalcon-native";
import { formulaLineColor, type FormulaView } from "./kline-paint";

/** Where the bars on screen sit among the bars a formula ran over. */
export interface FormulaWindow {
  /** Bar number in the run for each bar on screen, -1 for a bar the run does not have. */
  rows: number[];
  /** Bar number in the run of the left edge of the screen. Negative when the run starts further right. */
  start: number;
  /** The rows follow each other without a gap. */
  whole: boolean;
}

/**
 * Matches by time. The chart loads older history and gets new bars while a formula still runs,
 * so the same bar has another number in the run than on the chart.
 */
export function formulaWindow(times: number[], bars: { timeUnix: number }[]): FormulaWindow {
  let low = 0;
  let high = bars.length > 0 ? times.length : 0;
  while (low < high) {
    const middle = (low + high) >> 1;
    if (times[middle] < bars[0].timeUnix) low = middle + 1;
    else high = middle;
  }
  const rows: number[] = [];
  let start = Number.NaN;
  let found = 0;
  for (const { timeUnix } of bars) {
    while (low < times.length && times[low] < timeUnix) low += 1;
    if (times[low] !== timeUnix) {
      rows.push(-1);
      continue;
    }
    if (found === 0) start = low - rows.length;
    found += 1;
    rows.push(low);
    low += 1;
  }
  return { rows, start, whole: found > 0 && found === rows.length && rows[rows.length - 1] - rows[0] === rows.length - 1 };
}

/** The part of a run's series on screen, one item per bar. An empty series stays empty. */
export function windowSeries<T>(series: T[] | undefined, window: FormulaWindow, missing: T): T[] {
  if (!series || series.length === 0) return [];
  if (window.whole) return series.slice(window.start, window.start + window.rows.length);
  return window.rows.map((row) => (row < 0 ? missing : series[row] ?? missing));
}

/** How a line's segments lie: whether they are ordered by their left end, and the widest one. */
const segmentOrder = new WeakMap<number[], { ordered: boolean; span: number }>();

function orderOf(raw: number[]) {
  let order = segmentOrder.get(raw);
  if (!order) {
    order = { ordered: true, span: 0 };
    let last = Number.NEGATIVE_INFINITY;
    for (let at = 0; at + 3 < raw.length; at += 4) {
      const left = Math.min(raw[at], raw[at + 2]);
      if (!(left >= last)) order.ordered = false;
      last = left;
      order.span = Math.max(order.span, Math.abs(raw[at + 2] - raw[at]));
    }
    segmentOrder.set(raw, order);
  }
  return order;
}

/** The segments that reach into the screen, cut at its edges and counted from its left one. */
export function windowSegments(raw: number[] | undefined, window: FormulaWindow): FormulaView["segments"] {
  const out: FormulaView["segments"] = [];
  const left = window.start;
  const right = left + window.rows.length - 1;
  if (!raw || raw.length < 4 || !(right >= left)) return out;
  const { ordered, span } = orderOf(raw);
  let first = 0;
  if (ordered) {
    let high = raw.length >> 2;
    while (first < high) {
      const middle = (first + high) >> 1;
      if (Math.min(raw[middle * 4], raw[middle * 4 + 2]) < left - span) first = middle + 1;
      else high = middle;
    }
  }
  for (let at = first * 4; at + 3 < raw.length; at += 4) {
    const turned = raw[at + 2] < raw[at];
    let x1 = raw[turned ? at + 2 : at];
    let y1 = raw[turned ? at + 3 : at + 1];
    let x2 = raw[turned ? at : at + 2];
    let y2 = raw[turned ? at + 1 : at + 3];
    if (ordered && x1 > right) break;
    if (!(x2 >= left && x1 <= right) || !Number.isFinite(y1) || !Number.isFinite(y2)) continue;
    if (x1 < left) {
      y1 += ((y2 - y1) * (left - x1)) / (x2 - x1);
      x1 = left;
    }
    if (x2 > right) {
      y2 = y1 + ((y2 - y1) * (right - x1)) / (x2 - x1);
      x2 = right;
    }
    out.push({ x1: x1 - left, y1, x2: x2 - left, y2 });
  }
  return out;
}

const drawsNothing = (line: FormulaLineDto) =>
  line.values.length === 0 && (line.segments ?? []).length === 0 && (line.stickFrom ?? []).length === 0;

/** A run's lines cut to the bars on screen. `order` counts the lines drawn before them, for default colours. */
export function formulaViews(run: FormulaRunDto, bars: { timeUnix: number }[], order = 0): FormulaView[] {
  if (run.lines.length === 0) return [];
  const window = formulaWindow(run.times, bars);
  return run.lines.flatMap((line, index) => drawsNothing(line) ? [] : [{
    line,
    color: formulaLineColor(line, order + index),
    values: windowSeries(line.values, window, Number.NaN),
    from: windowSeries(line.stickFrom, window, Number.NaN),
    to: windowSeries(line.stickTo, window, Number.NaN),
    colors: windowSeries(line.colors, window, ""),
    texts: windowSeries(line.texts, window, ""),
    segments: windowSegments(line.segments, window),
  }]);
}
