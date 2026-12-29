// SPDX-License-Identifier: GPL-3.0-only
import { expect, test } from "nsh/test";
import type { DrawingDto, HistoryBarDto } from "quantfalcon-native";
import { barIndexAt, drawingShape, formatDrawStyle, hitAnchor, hitDrawing, parseDrawStyle, shiftDrawing, type DrawingSpace } from "./drawing-shapes";

const bars = Array.from({ length: 20 }, (_, index) => ({
  timeUnix: 1000 + index * 60,
  closeValue: 100 + index,
  highValue: 101 + index,
  lowValue: 99 + index,
})) as HistoryBarDto[];
const space: DrawingSpace = { bars, first: 10, count: 10, width: 400, height: 200, yMin: 100, yMax: 120 };
const make = (part: Partial<DrawingDto>) =>
  ({ id: 1, kind: "trend", label: "", price: 0, price2: 0, price3: 0, timeUnix: 0, timeUnix2: 0, timeUnix3: 0, text: "", color: "", ...part }) as DrawingDto;

test("line style survives the colour field and old rows stay solid", () => {
  expect(parseDrawStyle(formatDrawStyle({ color: "#ff0000", type: "虚线", width: 2 }))).toEqual({ color: "#ff0000", type: "虚线", width: 2 });
  expect(parseDrawStyle("#00ff00")).toEqual({ color: "#00ff00", type: "实线", width: 1 });
  expect(parseDrawStyle("").color).toBe("#f2f2f2");
});

test("an anchor of another period lands on the nearest bar", () => {
  expect(barIndexAt(bars, 1000)).toBe(0);
  expect(barIndexAt(bars, 1065)).toBe(1);
  expect(barIndexAt(bars, 1115)).toBe(2);
  expect(barIndexAt(bars, 99999)).toBe(19);
});

test("a line is hit along its body, not only at its anchors", () => {
  const shape = drawingShape(make({ timeUnix: bars[11].timeUnix, price: 105, timeUnix2: bars[18].timeUnix, price2: 115 }), space);
  const [from, to] = shape.paths[0].points;
  const middle = { x: (from.x + to.x) / 2, y: (from.y + to.y) / 2 };
  expect(hitDrawing([shape], middle)?.id).toBe(1);
  expect(hitDrawing([shape], { x: middle.x, y: middle.y + 20 })).toBe(null);
  expect(hitAnchor(shape, from)).toBe("a");
  expect(hitAnchor(shape, middle)).toBe(null);
});

test("a line that starts before the window keeps its slope", () => {
  const shape = drawingShape(make({ timeUnix: bars[2].timeUnix, price: 100, timeUnix2: bars[18].timeUnix, price2: 116 }), space);
  const [from, to] = shape.paths[0].points;
  expect(from.x < 0).toBe(true);
  // 16 of the 20 price units shown on 200 px.
  expect(Math.abs(to.y - from.y + 160) < 1e-6).toBe(true);
});

test("a ray is dashed past its second anchor and reaches the edge", () => {
  const shape = drawingShape(make({ kind: "ray", timeUnix: bars[11].timeUnix, price: 105, timeUnix2: bars[14].timeUnix, price2: 108 }), space);
  expect(shape.paths.map((path) => path.dashed ?? false)).toEqual([false, true]);
  expect(shape.paths[1].points[1].x).toBe(400);
});

test("a dragged line moves by whole bars and stops at the loaded range", () => {
  const line = make({ timeUnix: bars[11].timeUnix, price: 105, timeUnix2: bars[14].timeUnix, price2: 108 });
  const moved = shiftDrawing(line, bars, 2, 1, (price) => price)!;
  expect([moved.timeUnix, moved.timeUnix2]).toEqual([bars[13].timeUnix, bars[16].timeUnix]);
  expect([moved.price, moved.price2]).toEqual([106, 109]);
  expect(shiftDrawing(line, bars, 9, 0, (price) => price)).toBe(null);
});
