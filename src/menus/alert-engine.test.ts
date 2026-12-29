// SPDX-License-Identifier: GPL-3.0-only
import { expect, test } from "nsh/test";
import { addRunDay, fire, holds, mergeBoard, ruleText, sumRunDays, type MarketSample } from "./alert-engine";

const sample = (change: Partial<MarketSample> = {}): MarketSample => ({
  last: 100, high: 105, low: 95, base: 100, riseLimit: 110, fallLimit: 90, bidVolume: 5, askVolume: 5,
  trade: 1, volume: 1000, openInterest: 50000, speed: 0, ...change,
});
const none = new Set<string>();

test("price limits and percentages use the live price", () => {
  expect(holds({ kind: "upper", value: 101 }, sample())).toBe(false);
  expect(holds({ kind: "upper", value: 100 }, sample())).toBe(true);
  expect(holds({ kind: "lower", value: 99 }, sample({ last: 98 }))).toBe(true);
  expect(holds({ kind: "rise", value: 3 }, sample({ last: 103 }))).toBe(true);
  expect(holds({ kind: "fall", value: 3 }, sample({ last: 98 }))).toBe(false);
  expect(holds({ kind: "fastDown", value: 0.5 }, sample({ speed: -0.6 }))).toBe(true);
});

test("nothing holds without a price", () => {
  for (const kind of ["lower", "touchFall", "fall", "bigBid"] as const) {
    expect(holds({ kind, value: 1 }, sample({ last: 0, bidVolume: 999 }))).toBe(false);
  }
});

test("new highs, big trades and opened limits need two samples", () => {
  expect(holds({ kind: "newHigh" }, sample())).toBe(false);
  expect(holds({ kind: "newHigh" }, sample({ high: 106 }), sample())).toBe(true);
  expect(holds({ kind: "newLow" }, sample({ low: 94 }), sample())).toBe(true);
  expect(holds({ kind: "bigTrade" }, sample({ trade: 60 }), sample())).toBe(false);
  expect(holds({ kind: "bigTrade" }, sample({ trade: 60, volume: 1060 }), sample())).toBe(true);
  expect(holds({ kind: "openRise" }, sample({ last: 109 }), sample({ last: 110 }))).toBe(true);
});

test("a big order defaults to a thousandth of the open interest", () => {
  expect(holds({ kind: "bigBid" }, sample({ bidVolume: 49 }))).toBe(false);
  expect(holds({ kind: "bigBid" }, sample({ bidVolume: 50 }))).toBe(true);
  expect(holds({ kind: "bigBid", value: 10 }, sample({ bidVolume: 10 }))).toBe(true);
  expect(holds({ kind: "bigBid" }, sample({ bidVolume: 9999, openInterest: 0 }))).toBe(false);
});

test("a sealed limit has an empty opposite side", () => {
  expect(holds({ kind: "sealRise" }, sample({ last: 110, askVolume: 0 }))).toBe(true);
  expect(holds({ kind: "sealRise" }, sample({ last: 110 }))).toBe(false);
});

test("once stays silent after a hit, repeat waits for the condition to end", () => {
  const rules = [{ kind: "upper" as const, value: 100 }];
  expect(fire(rules, sample(), undefined, none, "once").length).toBe(1);
  expect(fire(rules, sample(), sample(), new Set(["upper"]), "once").length).toBe(0);
  expect(fire(rules, sample(), sample(), none, "repeat").length).toBe(0);
  expect(fire(rules, sample(), sample({ last: 99 }), none, "repeat").length).toBe(1);
});

test("the board keeps the order of its groups and the limit", () => {
  expect(mergeBoard([["rb2705", "IF2701"], ["RB2705", "", "ag2702"], ["au2702"]], 3)).toEqual(["RB2705", "IF2701", "AG2702"]);
});

test("run records add up per day and keep a week", () => {
  let days = addRunDay([], "2026-12-20", { minutes: 1 });
  days = addRunDay(days, "2026-12-20", { minutes: 1, drops: 1 });
  expect(days).toEqual([{ day: "2026-12-20", minutes: 2, drops: 1, cpuMinutes: 0 }]);
  for (let i = 21; i <= 28; i++) days = addRunDay(days, `2026-12-${i}`, { minutes: 10, cpuMinutes: 1 });
  expect(days.length).toBe(7);
  expect(sumRunDays(days)).toEqual({ minutes: 70, drops: 0, cpuMinutes: 7 });
});

test("rule text names the threshold", () => {
  expect(ruleText({ kind: "upper", value: 3500 })).toBe("价格上限 ≥ 3500");
  expect(ruleText({ kind: "rise", value: 3 })).toBe("涨幅 3%");
  expect(ruleText({ kind: "bigTrade" })).toBe("大单成交");
});
