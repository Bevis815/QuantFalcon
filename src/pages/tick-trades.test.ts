// SPDX-License-Identifier: GPL-3.0-only
import { expect, test } from "nsh/test";
import type { LiveTickDto } from "quantfalcon-native";
import { clockText, filterTrades, mergeSessionTicks, openCloseKind, parseClock, priceLabelStep, priceLevels, sessionTrades, sliceTrades, type TradeFilter } from "./tick-trades";

function tick(timeUnix: number, price: number, volume: number, openInterest: number, flag: number): LiveTickDto {
  return { timeUnix, price, volume, openInterest, flag };
}

// NI2702 night session opening on 2026-12-25, as the 8206 server sent it.
const OPENING = [
  tick(1798203540, 110050, 719, 205751, 1),
  tick(1798203600, 110170, 780, 205800, 0),
  tick(1798203601, 110050, 1119, 205835, 1),
  tick(1798203601, 110060, 1423, 205850, 0),
];

const ALL: TradeFilter = { from: "", to: "", measure: "现手", threshold: 1, side: "综合", kind: "全部" };

test("the opening trade compares against the previous open interest", () => {
  const trades = sessionTrades(OPENING, 205852);
  expect(trades.map((trade) => trade.volume)).toEqual([719, 61, 339, 304]);
  expect(trades.map((trade) => trade.openInterestDelta)).toEqual([-101, 49, 35, 15]);
  expect(trades.map((trade) => trade.kind)).toEqual(["多平", "多开", "空开", "多开"]);
  expect(sessionTrades(OPENING, null)[0]?.kind).toBe("");
});

test("open and close kinds follow side and open interest", () => {
  expect(openCloseKind(0, 0, 12)).toBe("多换");
  expect(openCloseKind(1, 0, 12)).toBe("空换");
  expect(openCloseKind(0, 5, 5)).toBe("双开");
  expect(openCloseKind(1, -2, 2)).toBe("双平");
  expect(openCloseKind(0, -31, 95)).toBe("空平");
  expect(openCloseKind(1, -4, 22)).toBe("多平");
});

test("clock text and filters cross midnight", () => {
  expect(clockText(1798203540)).toBe("20:59:00");
  expect(parseClock("24:00:00")).toBe(null);
  const trades = sessionTrades([...OPENING, tick(1798203540 + 4 * 3600, 110000, 1500, 205850, 0)], 205852);
  expect(filterTrades(trades, { ...ALL, from: "21:00:01", to: "00:59:00" }).length).toBe(3);
  expect(filterTrades(trades, { ...ALL, side: "主动卖" }).length).toBe(2);
  expect(filterTrades(trades, { ...ALL, measure: "增减仓", threshold: 49 }).length).toBe(2);
  expect(filterTrades(trades, { ...ALL, kind: "多开" }).length).toBe(2);
});

test("slices are labelled by their end and the total averages the slices", () => {
  const slices = sliceTrades(sessionTrades(OPENING, 205852), 1);
  expect(slices.map((slice) => slice.label)).toEqual(["21:00:00", "21:01:00", "总计"]);
  const total = slices[2]!;
  expect(total.volume).toBe(1423);
  expect(total.openInterestDelta).toBe(-2);
  expect(total.average).toBe((slices[0]!.average + slices[1]!.average) / 2);
  expect(total.kinds["多开"]).toEqual({ volume: 365, count: 2 });
});

test("price levels split each price by side", () => {
  const levels = priceLevels(sessionTrades(OPENING, 205852));
  expect(levels.map((level) => level.price)).toEqual([110170, 110060, 110050]);
  expect(levels[2]).toEqual({ price: 110050, volume: 1058, buy: { volume: 0, count: 0 }, sell: { volume: 1058, count: 2 } });
  expect(priceLabelStep(216)).toBe(24);
  expect(priceLabelStep(0)).toBe(1);
});

test("a fresh page replaces the tail that carried the live quote", () => {
  const stamped = [...OPENING.slice(0, 3), tick(1798203601, 110070, 1500, 205860, 0)];
  const incoming = [OPENING[2]!, OPENING[3]!, tick(1798203602, 110070, 1500, 205860, 0)];
  expect(mergeSessionTicks(stamped, incoming).map((item) => item.volume)).toEqual([719, 780, 1119, 1423, 1500]);
  expect(mergeSessionTicks(stamped, []).length).toBe(4);
});
