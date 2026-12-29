// SPDX-License-Identifier: GPL-3.0-only
import { expect, test } from "nsh/test";
import {
  beijingMinute,
  cellAt,
  cellX,
  inSession,
  layoutDays,
  sessionMinutes,
  timeMarks,
  timeshareScale,
  tradingDateOf,
  volumeStep,
  type DaySource,
} from "./timeshare-geom";

const unix = (text: string) => Date.parse(`${text}:00+08:00`) / 1000;
const LATER = unix("2026-12-27T12:00");

function record(time: string, price: number, volume = 1, openInterest = 100, average = price) {
  return { timeUnix: unix(time), price, average, volume, openInterest } as DaySource["points"][number];
}

function source(tradeDate: string, previousSettlement: number, points: DaySource["points"], nightBefore = true): DaySource {
  return { tradeDate, previousSettlement, points, nightBefore };
}

test("timeshare cell counts", () => {
  const coke = sessionMinutes("DCE", [20 * 60 + 59, 22 * 60 + 59, 9 * 60], true) ?? [];
  expect(coke.length).toBe(347);
  expect(coke[0]).toBe(20 * 60 + 59);
  expect(coke[coke.length - 1]).toBe(14 * 60 + 59);
  expect(sessionMinutes("CFFEX", [9 * 60 + 30], false)?.length).toBe(241);
});

test("night sessions end at the closing time after the latest record", () => {
  const night = (minute: number) => (sessionMinutes("SHFE", [21 * 60, minute], true)?.length ?? 0) - 226;
  expect(night(22 * 60 + 58)).toBe(121);
  expect(night(59)).toBe(241);
  expect(night(2 * 60 + 29)).toBe(331);
  expect(sessionMinutes("SHFE", [9 * 60], true)?.length).toBe(226);
  expect(sessionMinutes("SHFE", [21 * 60], false)?.length).toBe(226);
  expect(sessionMinutes("NYMEX", [9 * 60], true)).toBe(null);
});

test("minutes without a trade repeat the last one with no volume", () => {
  const [day] = layoutDays([
    source("2026-12-22", 100, [record("2026-12-22T09:31", 101, 5, 70), record("2026-12-22T09:34", 102, 6, 71)]),
  ], "CFFEX", LATER);
  expect(day.points.slice(0, 2)).toEqual([null, null]);
  expect(day.points[3]).toEqual({ price: 101, average: 101, volume: 0, interest: 70 });
  expect(day.points[5]?.volume).toBe(6);
  expect(day.points[240]?.price).toBe(102);
});

test("a record outside the sessions joins the cell before it", () => {
  const [day] = layoutDays([
    source("2026-12-22", 100, [record("2026-12-22T14:59", 101, 5), record("2026-12-22T15:00", 103, 2)]),
  ], "CFFEX", LATER);
  expect(day.points[240]).toEqual({ price: 103, average: 103, volume: 7, interest: 100 });
});

test("the current day stops at the current minute", () => {
  const rows = [source("2026-12-22", 100, [record("2026-12-22T09:30", 101)])];
  const now = unix("2026-12-22T09:40");
  const [day] = layoutDays(rows, "CFFEX", now);
  expect(day.points.filter((point) => point != null).length).toBe(11);
  expect(inSession(day, now)).toBe(true);
  expect(inSession(day, unix("2026-12-22T12:00"))).toBe(false);
  expect(inSession(day, unix("2026-12-27T10:00"))).toBe(false);
});

test("evenings belong to the next trading day", () => {
  expect(beijingMinute(unix("2026-12-22T21:05"))).toBe(1265);
  expect(tradingDateOf(unix("2026-12-22T14:00"))).toBe("2026-12-22");
  expect(tradingDateOf(unix("2026-12-22T21:05"))).toBe("2026-12-23");
  expect(tradingDateOf(unix("2026-12-25T21:05"))).toBe("2026-12-28");
  expect(tradingDateOf(unix("2026-12-26T01:05"))).toBe("2026-12-28");
});

test("the centre is the latest settlement and the extreme touches the border", () => {
  const days = layoutDays([
    source("2026-12-21", 90, [record("2026-12-21T09:30", 80, 9, 300)]),
    source("2026-12-22", 100, [record("2026-12-22T09:30", 105, 4, 200)]),
  ], "CFFEX", LATER);
  expect(timeshareScale(days)).toEqual({ center: 100, span: 20, volumeTop: 9, interestLow: 100, interestHigh: 300 });
});

test("volume labels use the expected rounding", () => {
  expect(volumeStep(3038)).toBe(600);
  expect(volumeStep(3500)).toBe(700);
  expect(volumeStep(780)).toBe(160);
  expect(volumeStep(20)).toBe(4);
});

test("days are equally wide and the latest reaches the border", () => {
  const days = layoutDays([
    source("2026-12-21", 90, [record("2026-12-21T09:30", 80)]),
    source("2026-12-22", 100, [record("2026-12-22T09:30", 105)]),
  ], "CFFEX", LATER);
  expect(cellX(days, 1, 0, 1000)).toBe(500);
  expect(cellX(days, 1, 240, 1000)).toBe(1000);
  expect(cellX(days, 0, 240, 1000) < 500).toBe(true);
  expect(cellAt(days, 1000, 1000)).toEqual({ day: 1, cell: 240 });
  expect(cellAt(days, 0, 1000)).toEqual({ day: 0, cell: 0 });
  expect(cellAt(days, 1001, 1000)).toBe(null);
  expect(timeMarks(days, 1000)).toEqual([{ x: 0, text: "12/21" }, { x: 500, text: "12/22" }]);
  expect(timeMarks(days.slice(1), 1000)[0]).toEqual({ x: 0, text: "09:30" });
});
