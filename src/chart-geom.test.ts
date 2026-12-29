// SPDX-License-Identifier: GPL-3.0-only
import { expect, test } from "nsh/test";
import {
  applyHandleMove,
  bandCenterX,
  nearestBandIndex,
  priceToY,
  snapPrice,
  yDomainForChart,
  yToPrice,
} from "./chart-geom";
import type { DrawingDto, HistoryBarDto } from "quantfalcon-native";

test("band invert round-trips the nearest candle", () => {
  const width = 400;
  const count = 10;
  for (let i = 0; i < count; i += 1) {
    const x = bandCenterX(i, count, width);
    expect(nearestBandIndex(x, count, width)).toBe(i);
  }
});

test("price mapping round-trips without storing pixels", () => {
  const height = 200;
  const yMin = 2000;
  const yMax = 2200;
  const price = 2104;
  const y = priceToY(price, height, yMin, yMax);
  expect(Math.abs(yToPrice(y, height, yMin, yMax) - price) < 1e-6).toBe(true);
});

test("hline handle move only changes price", () => {
  const drawing = {
    id: 1,
    kind: "hline",
    label: "水平线 2104",
    price: 2104,
    price2: 2104,
    price3: 0,
    timeUnix: 0,
    timeUnix2: 0,
    timeUnix3: 0,
    text: "",
    color: "",
  } as DrawingDto;
  const next = applyHandleMove(drawing, "a", 99, 2110);
  expect(next?.price).toBe(2110);
  expect(next?.timeUnix).toBe(0);
});

test("unused hline anchors do not pull the price axis to zero", () => {
  const bars = [{ lowValue: 1500, highValue: 1700 }] as HistoryBarDto[];
  const line = { kind: "hline", price: 1607.5, price2: 1607.5, price3: 0 } as DrawingDto;
  expect(yDomainForChart(bars, [line])).toEqual([1490, 1710]);
});

test("drawn prices land on the contract tick", () => {
  expect(snapPrice(1607.631734, 0.5, 1)).toBe(1607.5);
  expect(snapPrice(3921.13, 0.2, 1)).toBe(3921.2);
  expect(snapPrice(12.3456, 0, 2)).toBe(12.35);
});
