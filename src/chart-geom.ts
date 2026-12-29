// SPDX-License-Identifier: GPL-3.0-only
import type { DrawingDto, HistoryBarDto } from "quantfalcon-native";

/** Matches the main chart `xScale` band paddings in `kline-workbench.tsx`. */
export const BAND_PAD_INNER = 0.25;
export const BAND_PAD_OUTER = 0.1;
export const HANDLE_HIT_PX = 12;

export type HandleKey = "a" | "b" | "c" | string;

export type DrawingHandle = {
  drawingId: number;
  key: HandleKey;
  index: number;
  price: number;
  label: string;
};

export function bandStep(count: number, width: number): number {
  if (count <= 0 || width <= 0) return 0;
  return width / (count - BAND_PAD_INNER + 2 * BAND_PAD_OUTER);
}

export function bandCenterX(index: number, count: number, width: number): number {
  const step = bandStep(count, width);
  if (step <= 0) return 0;
  const start = BAND_PAD_OUTER * step;
  const bandwidth = step * (1 - BAND_PAD_INNER);
  return start + index * step + bandwidth / 2;
}

export function nearestBandIndex(x: number, count: number, width: number): number {
  const step = bandStep(count, width);
  if (step <= 0) return 0;
  const first = bandCenterX(0, count, width);
  return Math.min(count - 1, Math.max(0, Math.round((x - first) / step)));
}

export function priceToY(price: number, height: number, yMin: number, yMax: number): number {
  const span = yMax - yMin;
  if (height <= 0 || span === 0) return 0;
  return ((yMax - price) / span) * height;
}

export function yToPrice(y: number, height: number, yMin: number, yMax: number): number {
  if (height <= 0) return yMin;
  const t = Math.min(1, Math.max(0, y / height));
  return yMax - t * (yMax - yMin);
}

export function yDomainForChart(bars: HistoryBarDto[], drawings: DrawingDto[]): [number, number] {
  let min = Number.POSITIVE_INFINITY;
  let max = Number.NEGATIVE_INFINITY;
  for (const bar of bars) {
    if (Number.isFinite(bar.lowValue) && bar.lowValue > 0) min = Math.min(min, bar.lowValue);
    if (Number.isFinite(bar.highValue) && bar.highValue > 0) max = Math.max(max, bar.highValue);
  }
  for (const drawing of drawings) {
    // A horizontal line has one price; its unused anchors are stored as 0.
    const prices =
      drawing.kind === "hline"
        ? [drawing.price]
        : [drawing.price, drawing.price2, drawing.price3].filter((price) => price !== 0);
    for (const price of prices) {
      if (!Number.isFinite(price)) continue;
      min = Math.min(min, price);
      max = Math.max(max, price);
    }
  }
  if (!Number.isFinite(min) || !Number.isFinite(max)) return [0, 1];
  if (min === max) {
    const pad = Math.abs(min) * 0.01 || 1;
    return [min - pad, max + pad];
  }
  const pad = (max - min) * 0.05;
  return [min - pad, max + pad];
}

/** Nearest tradable price. Without a known tick only the decimals are rounded. */
export function snapPrice(price: number, tick: number, digits: number): number {
  const stepped = tick > 0 ? Math.round(price / tick) * tick : price;
  return Number(stepped.toFixed(digits));
}

export function isMarkKind(kind: string): boolean {
  return (
    kind === "note" ||
    kind === "pricenote" ||
    kind === "vline" ||
    kind === "arrowup" ||
    kind === "arrowdown" ||
    kind === "arrowleftup" ||
    kind === "arrowrightup" ||
    kind === "arrowleftdown" ||
    kind === "arrowrightdown" ||
    kind === "circle" ||
    kind === "solidcircle" ||
    kind === "hollowcircle"
  );
}

function visibleIndex(bars: HistoryBarDto[], timeUnix: number): number {
  const exact = bars.findIndex((bar) => bar.timeUnix === timeUnix);
  if (exact >= 0) return exact;
  if (bars.length === 0) return -1;
  if (timeUnix <= bars[0].timeUnix) return 0;
  if (timeUnix >= bars[bars.length - 1].timeUnix) return bars.length - 1;
  let best = 0;
  let bestDist = Number.POSITIVE_INFINITY;
  bars.forEach((bar, index) => {
    const dist = Math.abs(bar.timeUnix - timeUnix);
    if (dist < bestDist) {
      bestDist = dist;
      best = index;
    }
  });
  return best;
}

function foldPoints(text: string): { timeUnix: number; price: number }[] {
  return text
    .split(",")
    .map((part) => {
      const [time, price] = part.split(":");
      return { timeUnix: Number(time), price: Number(price) };
    })
    .filter((point) => Number.isFinite(point.timeUnix) && Number.isFinite(point.price));
}

export function handlesForDrawing(drawing: DrawingDto, bars: HistoryBarDto[]): DrawingHandle[] {
  if (bars.length === 0) return [];
  if (drawing.kind === "fold") {
    return foldPoints(drawing.text).flatMap((point, index) => {
      const barIndex = visibleIndex(bars, point.timeUnix);
      if (barIndex < 0) return [];
      return [
        {
          drawingId: drawing.id,
          key: `f${index}`,
          index: barIndex,
          price: point.price,
          label: `折线${index + 1}`,
        },
      ];
    });
  }
  if (drawing.kind === "hline") {
    return [
      {
        drawingId: drawing.id,
        key: "a",
        index: Math.max(0, bars.length - 1),
        price: drawing.price,
        label: "手柄",
      },
    ];
  }
  if (isMarkKind(drawing.kind)) {
    const index = visibleIndex(bars, drawing.timeUnix);
    if (index < 0) return [];
    return [
      {
        drawingId: drawing.id,
        key: "a",
        index,
        price: drawing.price,
        label: "手柄",
      },
    ];
  }
  const handles: DrawingHandle[] = [];
  const first = visibleIndex(bars, drawing.timeUnix);
  const second = visibleIndex(bars, drawing.timeUnix2);
  if (first >= 0) {
    handles.push({
      drawingId: drawing.id,
      key: "a",
      index: first,
      price: drawing.price,
      label: "手柄1",
    });
  }
  if (second >= 0) {
    handles.push({
      drawingId: drawing.id,
      key: "b",
      index: second,
      price: drawing.price2,
      label: "手柄2",
    });
  }
  if (drawing.kind === "parallel" || drawing.kind === "triangle") {
    const third = visibleIndex(bars, drawing.timeUnix3);
    if (third >= 0) {
      handles.push({
        drawingId: drawing.id,
        key: "c",
        index: third,
        price: drawing.price3,
        label: "手柄3",
      });
    }
  }
  return handles;
}

export function hitHandle(
  handles: DrawingHandle[],
  x: number,
  y: number,
  count: number,
  width: number,
  height: number,
  yMin: number,
  yMax: number,
): DrawingHandle | null {
  let best: DrawingHandle | null = null;
  let bestDist = HANDLE_HIT_PX;
  for (const handle of handles) {
    const hx = bandCenterX(handle.index, count, width);
    const hy = priceToY(handle.price, height, yMin, yMax);
    const dist = Math.hypot(hx - x, hy - y);
    if (dist <= bestDist) {
      bestDist = dist;
      best = handle;
    }
  }
  return best;
}

/** Apply a data-space move of one handle. Returns null if the result would be invalid. */
export function applyHandleMove(
  drawing: DrawingDto,
  key: HandleKey,
  timeUnix: number,
  price: number,
): DrawingDto | null {
  if (!Number.isFinite(price)) return null;
  const next = { ...drawing };
  if (drawing.kind === "hline") {
    next.price = price;
    next.price2 = price;
    return next;
  }
  if (isMarkKind(drawing.kind)) {
    next.timeUnix = timeUnix;
    next.timeUnix2 = timeUnix;
    next.price = price;
    next.price2 = price;
    if (drawing.kind === "pricenote") next.text = String(price);
    return next;
  }
  if (drawing.kind === "fold" && key.startsWith("f")) {
    const index = Number(key.slice(1));
    const points = foldPoints(drawing.text);
    if (!Number.isInteger(index) || index < 0 || index >= points.length) return null;
    points[index] = { timeUnix, price };
    next.text = points.map((point) => `${point.timeUnix}:${point.price}`).join(",");
    next.timeUnix = points[0].timeUnix;
    next.price = points[0].price;
    next.timeUnix2 = points[points.length - 1].timeUnix;
    next.price2 = points[points.length - 1].price;
    if (points[2]) {
      next.timeUnix3 = points[2].timeUnix;
      next.price3 = points[2].price;
    }
    return next;
  }
  if (key === "a") {
    next.timeUnix = timeUnix;
    next.price = price;
  } else if (key === "b") {
    next.timeUnix2 = timeUnix;
    next.price2 = price;
  } else if (key === "c") {
    next.timeUnix3 = timeUnix;
    next.price3 = price;
  }
  if (next.timeUnix === next.timeUnix2) return null;
  return next;
}
