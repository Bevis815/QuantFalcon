// SPDX-License-Identifier: GPL-3.0-only
import { computed, type CanvasRenderingContext2D } from "nsh";
import { Core, type DrawingDto } from "quantfalcon-native";
import { applyHandleMove, nearestBandIndex, yToPrice } from "../chart-geom";
import {
  drawingShape, hitAnchor, hitDrawing, LINE_DASH, MARK_KINDS, parseDrawStyle,
  SELECTED_COLOR, shiftDrawing, spaceStep, type DrawingSpace, type Point,
} from "../drawing-shapes";
import { lockedDrawings } from "../menus/state";
import {
  addDrawAnchor, cancelDrawingPreview, commitDrawingMove, currentWorkspace,
  klineDrawAnchors, klineDrawings, klineDrawTool, klinePendingDrawing,
  klineSelectedDrawingId, moveDrawPointer, previewDrawingMove, removeSelectedDrawing,
  selectDrawing,
} from "../store";
import { klineDrawPropsId, klineHideDrawings } from "./kline-chart-state";
import { clipTo, paintText, strokePoints, type PaneFrame } from "./kline-paint";

export function createHyperDrawings(getSpace: () => DrawingSpace | null, getFrame: () => PaneFrame | null) {
  const visible = () => currentWorkspace() === "quotes" && !klineHideDrawings();
  const shapes = computed(() => {
    const space = getSpace();
    if (!space || !visible()) return [];
    return klineDrawings().map((drawing) => drawingShape(drawing, space));
  });

  let held: {
    start: Point;
    last: Point;
    moved: boolean;
    drawing?: DrawingDto;
    handle?: string | null;
    creating?: boolean;
  } | null = null;

  const local = (p: Point): Point => {
    const f = getFrame();
    return { x: p.x - (f?.left ?? 0), y: p.y - (f?.top ?? 0) };
  };
  const inside = (p: Point) => {
    const f = getFrame();
    return !!f && p.x >= f.left && p.x <= f.left + f.width && p.y >= f.top && p.y <= f.top + f.height;
  };
  const anchor = (p: Point) => {
    const s = getSpace();
    if (!s) return null;
    const q = local(p);
    const bar = s.bars[s.first + nearestBandIndex(q.x, s.count, s.width)];
    if (!bar) return null;
    const y = Math.max(0, Math.min(s.height, q.y));
    return { timeUnix: bar.timeUnix, price: yToPrice(y, s.height, s.yMin, s.yMax) };
  };
  const place = async (p: Point) => {
    const a = anchor(p);
    if (!a) return;
    const saved = await addDrawAnchor(a);
    if (saved?.kind === "note") klineDrawPropsId.set(saved.id);
  };

  const press = (p: Point): boolean => {
    if (!getSpace() || currentWorkspace() !== "quotes") return false;
    if (klineDrawTool() !== "选择") {
      if (inside(p)) {
        held = { start: p, last: p, moved: false, creating: klineDrawAnchors().length === 0 };
        if (klineDrawAnchors().length === 0) void place(p);
      }
      return true;
    }
    if (!inside(p)) return false;
    const q = local(p);
    const selected = shapes().find((s) => s.drawing.id === klineSelectedDrawingId());
    const handle = hitAnchor(selected, q);
    const drawing = handle != null ? selected!.drawing : hitDrawing(shapes(), q);
    if (!drawing) {
      if (klineSelectedDrawingId() != null) selectDrawing(null);
      return false;
    }
    selectDrawing(drawing.id);
    if (!lockedDrawings.get().includes(drawing.id)) held = { start: p, last: p, moved: false, drawing, handle };
    return true;
  };

  const move = (p: Point, pressed: boolean) => {
    if (!getSpace() || currentWorkspace() !== "quotes") return;
    if (held && !pressed) {
      if (!Core.leftButtonDown()) {
        release(p);
        return;
      }
    }
    if (!held) {
      if (klineDrawTool() !== "选择") moveDrawPointer(inside(p) ? anchor(p) : null);
      return;
    }
    held.last = p;
    if (!held.moved && Math.hypot(p.x - held.start.x, p.y - held.start.y) <= 4) {
      return;
    }
    held.moved = true;
    if (!held.drawing) {
      moveDrawPointer(anchor(p));
      return;
    }
    const s = getSpace()!;
    if (held.handle != null) {
      const a = anchor(p);
      const next = a && applyHandleMove(held.drawing, held.handle, held.drawing.kind === "hline" ? held.drawing.timeUnix : a.timeUnix, a.price);
      if (next) previewDrawingMove(next);
      return;
    }
    const step = spaceStep(s);
    if (step <= 0 || s.height <= 0) return;
    const next = shiftDrawing(
      held.drawing, s.bars,
      Math.round((p.x - held.start.x) / step),
      ((held.start.y - p.y) / s.height) * (s.yMax - s.yMin),
      (v) => v,
    );
    if (next) previewDrawingMove(next);
  };

  const release = (p?: Point) => {
    const h = held;
    if (!h || Core.leftButtonDown()) return;
    if (h.drawing && p && Math.hypot(p.x - h.start.x, p.y - h.start.y) > 4) {
      move(p, true);
    }
    held = null;
    const end = p ?? h.last;
    if (h.drawing) {
      const moved = h.moved ? klineDrawings().find((d) => d.id === h.drawing!.id) : undefined;
      if (moved) void commitDrawingMove(moved);
      else cancelDrawingPreview();
      return;
    }
    if (klineDrawTool() === "选择") return;
    if (h.creating && Math.hypot(end.x - h.start.x, end.y - h.start.y) <= 4) return;
    if (inside(end)) void place(end);
  };

  const context = (p: Point): boolean => {
    if (!getSpace()) return false;
    const q = local(p);
    const drawing = hitDrawing(shapes(), q);
    if (!drawing) return false;
    selectDrawing(drawing.id);
    return true;
  };

  const paint = (cx: CanvasRenderingContext2D) => {
    const s = getSpace();
    const f = getFrame();
    if (!s || !f || !visible()) return;
    const pendingDrawing = klinePendingDrawing();
    const pending = pendingDrawing ? drawingShape(pendingDrawing, s) : null;
    const all = pending ? [...shapes(), pending] : shapes();
    clipTo(cx, { ...f, right: f.left + f.width }, () => {
      for (const shape of all) {
        const style = parseDrawStyle(shape.drawing.color);
        const selected = shape !== pending && shape.drawing.id === klineSelectedDrawingId();
        const color = selected ? SELECTED_COLOR : style.color;
        const at = (p: Point) => ({ x: f.left + p.x, y: f.top + p.y });
        for (const path of shape.paths) {
          strokePoints(cx, path.points.map(at), color, style.width, path.dashed ? LINE_DASH.虚线 : LINE_DASH[style.type]);
          if (path.label && shape.drawing.kind !== "hline") {
            const p = path.points[path.points.length - 1];
            paintText(cx, path.label, f.left + Math.max(4, Math.min(p.x - 110, f.width - 120)), f.top + p.y - 8, color);
          }
        }
        const item = shape.drawing;
        if ((item.kind === "hline" || MARK_KINDS.includes(item.kind)) && shape.anchors[0]) {
          const labels: Record<string, string> = {
            arrowup: "↑", arrowdown: "↓", arrowleftup: "↖", arrowrightup: "↗",
            arrowleftdown: "↙", arrowrightdown: "↘", circle: "○", hollowcircle: "○", solidcircle: "●",
          };
          const text = item.kind === "hline" ? item.label : labels[item.kind] ?? (item.text || item.label);
          const p = item.kind === "hline" ? { x: f.left + 4, y: f.top + shape.anchors[0].y } : at(shape.anchors[0]);
          const markColor = selected ? SELECTED_COLOR : item.kind === "solidcircle" ? "#ff3c3c" : item.kind === "hollowcircle" ? "#4f7cff" : color;
          if (text) paintText(cx, text, p.x, p.y - 8, markColor);
        }
        if (selected || shape === pending) {
          cx.strokeStyle = color;
          cx.lineWidth = 1;
          for (const a of shape.anchors) {
            const p = at(a);
            cx.beginPath();
            cx.arc(p.x, p.y, 4, 0, Math.PI * 2);
            cx.stroke();
          }
        }
      }
    });
  };

  return {
    press, move, release, context, paint,
    cancel: () => {
      if (held?.drawing) cancelDrawingPreview();
      held = null;
    },
    remove: () => void removeSelectedDrawing(),
  };
}
