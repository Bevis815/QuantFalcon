// SPDX-License-Identifier: GPL-3.0-only
import { Core } from "quantfalcon-native";
import { computed, signal, type CanvasRenderingContext2D } from "nsh";
import { applyHandleMove, nearestBandIndex, yToPrice } from "../chart-geom";
import {
  drawingShape,
  hitAnchor,
  hitDrawing,
  LINE_DASH,
  parseDrawStyle,
  SELECTED_COLOR,
  shiftDrawing,
  spaceStep,
  type DrawingShape,
  type DrawingSpace,
  type Point,
} from "../drawing-shapes";
import { lockedDrawings } from "../menus/state";
import {
  addDrawAnchor,
  addDrawing,
  cancelDrawingPreview,
  commitDrawingMove,
  klineAllBars,
  klineChartBars,
  klineDrawAnchors,
  klineDrawings,
  klineDrawTool,
  klinePendingDrawing,
  klineSelectedDrawingId,
  klineWindowEnd,
  moveDrawPointer,
  noteChartAction,
  previewDrawingMove,
  selectDrawing,
  type DrawAnchor,
} from "../store";
import { klineDrawPropsId, klineHideDrawings, klineHoverDrawingId } from "./kline-chart-state";
import { paintText, strokePoints, type PaneFrame } from "./kline-paint";

/** Mouse work on the main pane's drawings: placing, selecting, dragging and painting them. */

export const plotSize = signal({ width: 0, height: 0 });
let priceRange: () => [number, number] = () => [0, 1];
let snap: (price: number) => number = (price) => price;
/** The chart lends its price axis and its price step. */
export function bindDrawingAxis(range: () => [number, number], step: (price: number) => number) {
  priceRange = range;
  snap = step;
}

const space = computed((): DrawingSpace => {
  const bars = klineAllBars();
  const count = klineChartBars().length;
  const end = Math.min(Math.max(klineWindowEnd(), count), bars.length);
  const [yMin, yMax] = priceRange();
  return { bars, first: Math.max(0, end - count), count, ...plotSize(), yMin, yMax };
});
const shapes = computed((): DrawingShape[] => {
  if (klineHideDrawings() || klineDrawings().length === 0 || plotSize().width <= 0) return [];
  return klineDrawings().map((drawing) => drawingShape(drawing, space()));
});
const pendingShape = computed(() => {
  const drawing = klinePendingDrawing();
  return drawing && plotSize().width > 0 ? drawingShape(drawing, space()) : null;
});

interface DrawingDrag {
  /** The dragged end, or null for the whole drawing. */
  key: string | null;
  origin: DrawingShape["drawing"];
  start: Point;
  moved: boolean;
}
const drag = signal<DrawingDrag | null>(null);
/** Where the first anchor was pressed, so that pressing and dragging out a line works as two clicks do. */
let anchorPress: Point | null = null;
/** The press now going on belongs to a drawing: its click must not reach the chart. */
let pressTaken = false;
/** The left button went down on a drawing or for one and has not come up yet. */
let held = false;
const DRAG_PX = 4;

export const drawingBusy = () => drag() != null || klineDrawTool() !== "选择";
export const takesPress = () => pressTaken;

export const drawingCursor = computed((): "crosshair" | "pointer" | "move" | undefined => {
  if (klineDrawTool() !== "选择") return "crosshair";
  if (drag()) return "move";
  return klineHoverDrawingId() != null ? "pointer" : undefined;
});

const far = (from: Point, to: Point) => Math.hypot(from.x - to.x, from.y - to.y) > DRAG_PX;

function anchorAt(point: Point): DrawAnchor | null {
  const { width, height, yMin, yMax } = space();
  const bars = klineChartBars();
  const bar = bars[nearestBandIndex(point.x, bars.length, width)];
  return bar ? { timeUnix: bar.timeUnix, price: snap(yToPrice(point.y, height, yMin, yMax)) } : null;
}

async function placeAnchor(point: Point) {
  const anchor = anchorAt(point);
  const saved = anchor && (await addDrawAnchor(anchor));
  // A text note is worth nothing without its text.
  if (saved?.kind === "note") klineDrawPropsId.set(saved.id);
}

/** The left button went down on the main pane. True when a drawing takes the press. */
export function pressDrawing(point: Point): boolean {
  pressTaken = true;
  held = true;
  if (klineDrawTool() !== "选择") {
    if (klineDrawAnchors().length === 0) {
      anchorPress = point;
      void placeAnchor(point);
    }
    return true;
  }
  const selected = shapes().find((shape) => shape.drawing.id === klineSelectedDrawingId());
  const key = hitAnchor(selected, point);
  const origin = key != null ? selected!.drawing : hitDrawing(shapes(), point);
  if (!origin) {
    pressTaken = false;
    held = false;
    return false;
  }
  selectDrawing(origin.id);
  if (lockedDrawings.get().includes(origin.id)) noteChartAction("画线已锁定，右键可解锁");
  else drag.set({ key, origin, start: point, moved: false });
  return true;
}

export function moveDrawing(point: Point, pressed: boolean) {
  if (held && !pressed && !Core.leftButtonDown()) {
    void releaseDrawing(point);
    return;
  }
  const now = drag();
  if (!now) {
    if (klineDrawTool() === "选择") klineHoverDrawingId.set(hitDrawing(shapes(), point)?.id ?? null);
    else moveDrawPointer(anchorAt(point));
    return;
  }
  if (!now.moved && !far(now.start, point)) return;
  if (!now.moved) drag.set({ ...now, moved: true });
  const { bars, height, yMin, yMax } = space();
  if (now.key != null) {
    const anchor = anchorAt(point);
    const next = anchor && applyHandleMove(now.origin, now.key, now.origin.kind === "hline" ? now.origin.timeUnix : anchor.timeUnix, anchor.price);
    if (next) previewDrawingMove(next);
    return;
  }
  const step = spaceStep(space());
  if (step <= 0 || height <= 0) return;
  const next = shiftDrawing(now.origin, bars, Math.round((point.x - now.start.x) / step), ((now.start.y - point.y) / height) * (yMax - yMin), snap);
  if (next) previewDrawingMove(next);
}

/** The left button came up. The press also ends once the pointer has moved some way with the button still
 *  down: that is no release. */
export async function releaseDrawing(point: Point) {
  if (!held || Core.leftButtonDown()) return;
  held = false;
  const now = drag();
  if (now) {
    drag.set(null);
    const moved = now.moved ? klineDrawings().find((row) => row.id === now.origin.id) : undefined;
    if (moved) await commitDrawingMove(moved);
    else cancelDrawingPreview();
    return;
  }
  if (klineDrawTool() === "选择") return;
  const started = anchorPress;
  anchorPress = null;
  if (started && !far(started, point)) return;
  await placeAnchor(point);
}

/** A click beside every drawing drops the selection. */
export function clickBeside() {
  if (klineSelectedDrawingId() != null) selectDrawing(null);
}

/** A copy a little to the lower right, so it does not hide behind the first one. */
export async function copyDrawing(id: number) {
  const source = klineDrawings().find((row) => row.id === id);
  if (!source) return;
  const { bars, yMin, yMax } = space();
  const lower = -(yMax - yMin) * 0.04;
  const next = shiftDrawing(source, bars, 3, lower, snap) ?? shiftDrawing(source, bars, 0, lower, snap);
  if (!next) return;
  const copy = await addDrawing({ ...next, id: 0 });
  if (copy != null) selectDrawing(copy);
}

export function paintDrawings(cx: CanvasRenderingContext2D, frame: PaneFrame) {
  const pending = pendingShape();
  const all = pending ? [...shapes(), pending] : shapes();
  const place = (point: Point) => ({ x: frame.left + point.x, y: frame.top + point.y });
  for (const shape of all) {
    const style = parseDrawStyle(shape.drawing.color);
    const selected = shape !== pending && shape.drawing.id === klineSelectedDrawingId();
    const color = selected ? SELECTED_COLOR : style.color;
    for (const path of shape.paths) {
      strokePoints(cx, path.points.map(place), color, style.width, path.dashed ? LINE_DASH.虚线 : LINE_DASH[style.type]);
      if (!path.label || shape.drawing.kind === "hline") continue;
      const at = path.points[path.points.length - 1];
      paintText(cx, path.label, frame.left + Math.max(4, Math.min(at.x - 110, frame.width - 120)), frame.top + at.y - 8, color);
    }
    if (!selected && shape !== pending) continue;
    cx.strokeStyle = color;
    cx.lineWidth = 1;
    for (const anchor of shape.anchors) {
      const at = place(anchor);
      cx.beginPath();
      cx.arc(at.x, at.y, 4, 0, Math.PI * 2);
      cx.stroke();
    }
  }
}
