// SPDX-License-Identifier: GPL-3.0-only
import { expect, test } from "nsh/test";
import { tickDurationText, tickTradeVolumes, type TickPoint } from "./tick-chart";

function point(time: string, price: number): TickPoint {
  return { index: 0, time, timeUnix: 0, price, volume: 1, openInterest: 0, side: "上涨" };
}

test("tick volumes turn cumulative totals into per-tick volumes", () => {
  expect(tickTradeVolumes([100, 150, 160, 200])).toEqual([0, 50, 10, 40]);
  expect(tickTradeVolumes([5, 2, 9, 1])).toEqual([5, 2, 9, 1]);
  const steady = Array.from({ length: 30 }, (_, index) => 49000 + index * 2);
  // The last tick of an earlier load ran ahead of the next one.
  expect(tickTradeVolumes([...steady, 49066, 49062, 49070]).slice(-3)).toEqual([8, 0, 4]);
  // A tick without a total.
  expect(tickTradeVolumes([...steady, 0, 49062]).slice(-2)).toEqual([0, 4]);
  // A new trading day.
  expect(tickTradeVolumes([...steady, 3, 7]).slice(-2)).toEqual([3, 4]);
});

test("the tick duration label counts minutes in a day and days across days", () => {
  expect(tickDurationText([point("2026-12-25 14:55:00", 3837), point("2026-12-25 14:59:00", 3837.4)])).toBe("4分钟");
  expect(tickDurationText([point("2026-12-24 09:00:00", 3837), point("2026-12-25 15:00:00", 3838)])).toBe("2天");
  expect(tickDurationText([])).toBe("");
});
