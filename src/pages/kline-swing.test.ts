// SPDX-License-Identifier: GPL-3.0-only
import { expect, test } from "nsh/test";
import type { HistoryBarDto } from "quantfalcon-native";
import { latestSwingLevels, swingHalfWindow, swingLabels, windowExtremes } from "./kline-swing";

function bar(index: number, high: number, low: number): HistoryBarDto {
  return {
    timeUnix: index,
    time: String(index),
    open: String(low),
    high: String(high),
    low: String(low),
    close: String(high),
    volume: "1",
    openValue: low,
    highValue: high,
    lowValue: low,
    closeValue: high,
    volumeValue: 1,
    openInterest: "1",
    openInterestValue: 1,
    settlementValue: 0,
  };
}

test("window extremes mark the visible high and low", () => {
  const bars = [bar(0, 10, 8), bar(1, 14, 9), bar(2, 12, 7), bar(3, 11, 8)];
  expect(windowExtremes(bars)).toEqual({ highIndex: 1, lowIndex: 2 });
});

test("swing compare range scales with the visible bar count", () => {
  expect(swingHalfWindow(546)).toBe(71);
  expect(swingHalfWindow(364)).toBe(47);
  expect(swingHalfWindow(160)).toBe(21);
});

test("swing labels print the plain price of the visible high and low", () => {
  const bars = [
    bar(0, 10, 8),
    bar(1, 11, 8.5),
    bar(2, 15, 9),
    bar(3, 12, 8.2),
    bar(4, 11, 7),
    bar(5, 12, 8),
    bar(6, 13, 8.4),
  ];
  const labels = swingLabels(bars, 1, 2);
  expect(labels.some((item) => item.text === "15.0" && item.kind === "high" && item.extreme)).toBe(true);
  expect(labels.some((item) => item.text === "7.0" && item.kind === "low" && item.extreme)).toBe(true);
  expect(labels.some((item) => item.text.startsWith("最高") || item.text.startsWith("最低"))).toBe(false);
});

test("latest swing levels use the last confirmed peak and trough", () => {
  const bars = [
    bar(0, 10, 8),
    bar(1, 11, 8.2),
    bar(2, 16, 9),
    bar(3, 12, 8.5),
    bar(4, 11, 7),
    bar(5, 12, 8.1),
    bar(6, 13, 8.3),
    bar(7, 12.5, 8.4),
  ];
  const levels = latestSwingLevels(bars, 2);
  expect(levels.resistance).toBe(13);
  expect(levels.support).toBe(7);
});
