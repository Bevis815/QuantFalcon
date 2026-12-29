// SPDX-License-Identifier: GPL-3.0-only
import type { DrawingDto, HistoryBarDto } from "quantfalcon-native";
import { bandCenterX, bandStep, priceToY } from "./chart-geom";

/** Drawings as line paths in plot pixels. Painting and hit testing share these paths. */

export type LineType = "实线" | "虚线" | "点线" | "点划线";
export interface DrawStyle {
  color: string;
  type: LineType;
  width: number;
}
export const LINE_TYPES: LineType[] = ["实线", "虚线", "点线", "点划线"];
export const LINE_DASH: Record<LineType, number[]> = { 实线: [], 虚线: [6, 4], 点线: [1, 3], 点划线: [8, 3, 2, 3] };
export const DRAW_COLOR = "#f2f2f2";
export const SELECTED_COLOR = "#ffff00";
export const LINE_HIT_PX = 6;

/** A drawing's `color` field holds `颜色;线型;粗细`. Older rows hold the colour alone. */
export function parseDrawStyle(text: string): DrawStyle {
  const [color, type, width] = text.split(";");
  return {
    color: color?.trim() || DRAW_COLOR,
    type: LINE_TYPES.find((item) => item === type) ?? "实线",
    width: Math.min(3, Math.max(1, Number(width) || 1)),
  };
}

export function formatDrawStyle(style: DrawStyle): string {
  return `${style.color};${style.type};${style.width}`;
}

export interface Point {
  x: number;
  y: number;
}
export interface DrawingPath {
  points: Point[];
  /** Drawn dashed whatever the drawing's own line type, as the part of a ray past its second anchor. */
  dashed?: boolean;
  label?: string;
}
export interface DrawingAnchor extends Point {
  key: string;
}
export interface DrawingShape {
  drawing: DrawingDto;
  paths: DrawingPath[];
  anchors: DrawingAnchor[];
}

/** The window on screen: `bars` are all loaded bars, `first` is the index of the leftmost visible one. */
export interface DrawingSpace {
  bars: HistoryBarDto[];
  first: number;
  count: number;
  width: number;
  height: number;
  yMin: number;
  yMax: number;
}

/** Index of the bar at `timeUnix`, or of the nearest one: a drawing may come from another period. */
export function barIndexAt(bars: { timeUnix: number }[], timeUnix: number): number {
  let low = 0;
  let high = bars.length - 1;
  while (low < high) {
    const middle = (low + high) >> 1;
    if (bars[middle].timeUnix < timeUnix) low = middle + 1;
    else high = middle;
  }
  if (low > 0 && timeUnix - bars[low - 1].timeUnix < bars[low].timeUnix - timeUnix) return low - 1;
  return low;
}

export function foldPoints(text: string): { timeUnix: number; price: number }[] {
  return text
    .split(",")
    .map((part) => {
      const [time, price] = part.split(":");
      return { timeUnix: Number(time), price: Number(price) };
    })
    .filter((point) => Number.isFinite(point.timeUnix) && Number.isFinite(point.price));
}

const LEVELS: Record<string, number[]> = {
  gold: [0, 0.191, 0.382, 0.5, 0.618, 0.809, 1, 1.382, 1.618, 2.618],
  goldprice: [0, 0.191, 0.382, 0.5, 0.618, 0.809, 1, 1.382, 1.618, 2.618],
  percent: [0, 0.25, 0.5, 0.75, 1],
  wave: [0, 0.382, 0.5, 0.618, 1],
  measure: [0, 1, 2, 3, 4, 5, 6, 7, 8, 9],
  fiboexpand: [0, 1, 1.618, 2, 2.618, 3.618],
};
const FANS: Record<string, number[]> = { speed: [0.3333, 0.6667, 1], gann: [0.125, 0.25, 0.333, 0.5, 1] };
const CURVE_STEPS = 48;

export const MARK_KINDS = [
  "note", "pricenote", "arrowup", "arrowdown", "arrowleftup", "arrowrightup", "arrowleftdown", "arrowrightdown",
  "circle", "solidcircle", "hollowcircle",
];

function regressionLines(bars: HistoryBarDto[], from: number, to: number) {
  const low = Math.min(from, to);
  const high = Math.max(from, to);
  const count = high - low + 1;
  if (count < 2) return [];
  let sumX = 0;
  let sumY = 0;
  let sumXX = 0;
  let sumXY = 0;
  for (let x = low; x <= high; x += 1) {
    const y = bars[x].closeValue;
    sumX += x;
    sumY += y;
    sumXX += x * x;
    sumXY += x * y;
  }
  const slope = (sumY * sumX - count * sumXY) / (sumX * sumX - sumXX * count);
  const base = (sumY - sumX * slope) / count;
  let up = 0;
  let down = 0;
  for (let x = low; x <= high; x += 1) {
    up = Math.max(up, bars[x].highValue - (slope * x + base));
    down = Math.min(down, bars[x].lowValue - (slope * x + base));
  }
  return [0, up, down].map((shift) => [
    { at: low, price: slope * low + base + shift },
    { at: high, price: slope * high + base + shift },
  ]);
}

export function drawingShape(drawing: DrawingDto, space: DrawingSpace): DrawingShape {
  const { bars, width, height } = space;
  const xAt = (index: number) => bandCenterX(index - space.first, space.count, width);
  const yAt = (price: number) => priceToY(price, height, space.yMin, space.yMax);
  const shape: DrawingShape = { drawing, paths: [], anchors: [] };
  if (bars.length === 0 || space.count === 0) return shape;
  const at = (timeUnix: number, price: number) => ({ x: xAt(barIndexAt(bars, timeUnix)), y: yAt(price) });
  const line = (points: Point[], more: Partial<DrawingPath> = {}) => shape.paths.push({ points, ...more });
  const anchor = (key: string, point: Point) => shape.anchors.push({ key, ...point });
  const { kind } = drawing;

  if (kind === "hline") {
    const y = yAt(drawing.price);
    line([{ x: 0, y }, { x: width, y }], { label: drawing.label });
    anchor("a", { x: width / 2, y });
    return shape;
  }
  const a = at(drawing.timeUnix, drawing.price);
  if (kind === "vline") {
    line([{ x: a.x, y: 0 }, { x: a.x, y: height }]);
    anchor("a", { x: a.x, y: height / 2 });
    return shape;
  }
  if (MARK_KINDS.includes(kind)) {
    anchor("a", a);
    return shape;
  }
  if (kind === "fold") {
    const points = foldPoints(drawing.text).map((point) => at(point.timeUnix, point.price));
    line(points);
    points.forEach((point, index) => anchor(`f${index}`, point));
    return shape;
  }

  const b = at(drawing.timeUnix2, drawing.price2);
  anchor("a", a);
  anchor("b", b);
  /** The point where the line from `from` through `to` leaves the plot. */
  const edge = (from: Point, to: Point): Point => {
    const x = to.x >= from.x ? Math.max(width, to.x) : Math.min(0, to.x);
    return to.x === from.x ? { x, y: to.y >= from.y ? height : 0 } : { x, y: from.y + ((to.y - from.y) * (x - from.x)) / (to.x - from.x) };
  };
  const middle = { x: (a.x + b.x) / 2, y: (a.y + b.y) / 2 };
  const radius = { x: Math.abs(b.x - a.x) / 2, y: Math.abs(b.y - a.y) / 2 };
  const oval = (ratio: number) =>
    line(Array.from({ length: CURVE_STEPS + 1 }, (_, step) => {
      const angle = (step / CURVE_STEPS) * Math.PI * 2;
      return { x: middle.x + Math.cos(angle) * radius.x * ratio, y: middle.y + Math.sin(angle) * radius.y * ratio };
    }));

  if (LEVELS[kind]) {
    line([a, b], { dashed: true });
    for (const ratio of LEVELS[kind]) {
      const price = drawing.price + (drawing.price2 - drawing.price) * ratio;
      const y = yAt(price);
      const name = kind === "measure" ? `${ratio}` : `${(ratio * 100).toFixed(1)}%`;
      line([{ x: 0, y }, { x: width, y }], { label: `${name}  ${Number(price.toFixed(4))}` });
    }
    return shape;
  }
  if (FANS[kind]) {
    for (const ratio of FANS[kind]) line([a, edge(a, { x: b.x, y: a.y + (b.y - a.y) * ratio })]);
    return shape;
  }
  switch (kind) {
    case "ray":
      line([a, b]);
      line([b, edge(a, b)], { dashed: true });
      break;
    case "yunwarn":
      line([edge(b, a), edge(a, b)]);
      break;
    case "parallel": {
      line([edge(b, a), edge(a, b)]);
      if (drawing.timeUnix3 !== 0) {
        const c = at(drawing.timeUnix3, drawing.price3);
        const d = { x: c.x + (b.x - a.x), y: c.y + (b.y - a.y) };
        line([edge(d, c), edge(c, d)]);
        anchor("c", c);
      }
      break;
    }
    case "triangle":
      line([a, b]);
      if (drawing.timeUnix3 !== 0) {
        const c = at(drawing.timeUnix3, drawing.price3);
        line([b, c, a]);
        anchor("c", c);
      }
      break;
    case "box":
    case "rect":
      line([a, { x: b.x, y: a.y }, b, { x: a.x, y: b.y }, a]);
      break;
    case "ellipse":
    case "arc":
      oval(1);
      break;
    case "multiarc":
      for (const ratio of [0.382, 0.5, 0.618]) oval(ratio);
      break;
    case "sine":
      line(Array.from({ length: CURVE_STEPS + 1 }, (_, step) => {
        const part = step / CURVE_STEPS;
        return { x: a.x + (b.x - a.x) * part, y: a.y + (b.y - a.y) * Math.sin((part * Math.PI) / 2) };
      }));
      break;
    case "symmetry":
      line([a, b, { x: b.x + (b.x - a.x), y: a.y }]);
      break;
    case "guide": {
      const angle = Math.atan2(b.y - a.y, b.x - a.x);
      const wing = (turn: number) => ({ x: b.x - 10 * Math.cos(angle + turn), y: b.y - 10 * Math.sin(angle + turn) });
      line([a, b]);
      line([wing(0.45), b, wing(-0.45)]);
      break;
    }
    case "pricespan": {
      const label = `${Number((drawing.price2 - drawing.price).toFixed(4))} (${(((drawing.price2 - drawing.price) / (drawing.price || 1)) * 100).toFixed(2)}%)`;
      line([{ x: a.x, y: a.y }, { x: b.x, y: a.y }]);
      line([{ x: a.x, y: b.y }, { x: b.x, y: b.y }]);
      line([{ x: b.x, y: a.y }, { x: b.x, y: b.y }], { label });
      break;
    }
    case "timespan": {
      const span = Math.abs(barIndexAt(bars, drawing.timeUnix2) - barIndexAt(bars, drawing.timeUnix));
      line([{ x: a.x, y: a.y - 6 }, { x: a.x, y: a.y + 6 }]);
      line([a, { x: b.x, y: a.y }], { label: `${span}根` });
      line([{ x: b.x, y: a.y - 6 }, { x: b.x, y: a.y + 6 }]);
      break;
    }
    case "regression":
    case "channel":
      for (const pair of regressionLines(bars, barIndexAt(bars, drawing.timeUnix), barIndexAt(bars, drawing.timeUnix2))) {
        line(pair.map((point) => ({ x: xAt(point.at), y: yAt(point.price) })));
      }
      break;
    case "period":
    case "fiboperiod": {
      const start = barIndexAt(bars, drawing.timeUnix);
      const span = Math.abs(barIndexAt(bars, drawing.timeUnix2) - start);
      const end = space.first + space.count;
      const column = (index: number) => {
        if (index >= space.first) line([{ x: xAt(index), y: 0 }, { x: xAt(index), y: height }]);
      };
      if (kind === "period") {
        if (span > 0) for (let index = start; index < end; index += span) column(index);
        break;
      }
      let previous = 1;
      let step = 0;
      while (start + step < end) {
        column(start + step);
        const next = step === 0 ? 1 : step + previous;
        previous = Math.max(1, step);
        step = next;
      }
      break;
    }
    default:
      line([a, b]);
  }
  return shape;
}

function segmentDistance(point: Point, from: Point, to: Point): number {
  const dx = to.x - from.x;
  const dy = to.y - from.y;
  const length = dx * dx + dy * dy;
  const t = length === 0 ? 0 : Math.min(1, Math.max(0, ((point.x - from.x) * dx + (point.y - from.y) * dy) / length));
  return Math.hypot(point.x - from.x - t * dx, point.y - from.y - t * dy);
}

/** The drawing under the pointer. The latest one wins where several cross. */
export function hitDrawing(shapes: DrawingShape[], point: Point): DrawingDto | null {
  let best: DrawingDto | null = null;
  let distance = LINE_HIT_PX;
  for (const shape of shapes) {
    if (MARK_KINDS.includes(shape.drawing.kind)) {
      // The text of a mark sits right above its anchor.
      const mark = shape.anchors[0];
      const wide = Math.max(16, shape.drawing.text.length * 12);
      if (mark && point.x >= mark.x - 8 && point.x <= mark.x + wide && point.y >= mark.y - 20 && point.y <= mark.y + 8) return shape.drawing;
      continue;
    }
    for (const path of shape.paths) {
      for (let index = 1; index < path.points.length; index += 1) {
        const gap = segmentDistance(point, path.points[index - 1], path.points[index]);
        if (gap > distance) continue;
        distance = gap;
        best = shape.drawing;
      }
    }
  }
  return best;
}

export function hitAnchor(shape: DrawingShape | undefined, point: Point): string | null {
  const found = shape?.anchors.find((item) => Math.hypot(item.x - point.x, item.y - point.y) <= 9);
  return found?.key ?? null;
}

/** The whole drawing moved by `bars` bars and `price`. Null when it would leave the loaded bars. */
export function shiftDrawing(drawing: DrawingDto, all: { timeUnix: number }[], bars: number, price: number, snap: (price: number) => number): DrawingDto | null {
  const time = (timeUnix: number) => {
    const index = barIndexAt(all, timeUnix) + bars;
    return index < 0 || index >= all.length ? null : all[index].timeUnix;
  };
  const next = { ...drawing, price: snap(drawing.price + price), price2: snap(drawing.price2 + price) };
  if (drawing.kind === "hline") return next;
  const first = time(drawing.timeUnix);
  const second = time(drawing.timeUnix2);
  if (first == null || second == null) return null;
  next.timeUnix = first;
  next.timeUnix2 = second;
  if (drawing.timeUnix3 !== 0) {
    const third = time(drawing.timeUnix3);
    if (third == null) return null;
    next.timeUnix3 = third;
    next.price3 = snap(drawing.price3 + price);
  }
  if (drawing.kind === "fold") {
    const moved = foldPoints(drawing.text).map((point) => ({ timeUnix: time(point.timeUnix), price: snap(point.price + price) }));
    if (moved.some((point) => point.timeUnix == null)) return null;
    next.text = moved.map((point) => `${point.timeUnix}:${point.price}`).join(",");
  }
  if (drawing.kind === "pricenote") next.text = String(next.price);
  return next;
}

/** How far one bar is on screen, for turning a pointer drag into bars. */
export const spaceStep = (space: DrawingSpace) => bandStep(space.count, space.width);
