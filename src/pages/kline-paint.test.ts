// SPDX-License-Identifier: GPL-3.0-only
import { expect, test } from "nsh/test";
import { axisText, hairline, mainPriceTicks, movingAverage, averageBy, studyTicks, volumeTicks } from "./kline-paint";

test("main price lines match the expected rendering", () => {
  expect(mainPriceTicks(6161.6, 6504.8)).toEqual([6200, 6400]);
  expect(mainPriceTicks(5590, 6496.8)).toEqual([6000, 6400]);
  expect(mainPriceTicks(6090.4, 6475.4)).toEqual([6200, 6400]);
  expect(mainPriceTicks(3800, 4989.8)).toEqual([4000, 4400]);
});

test("there are two main price lines at any scale", () => {
  for (const [low, high] of [[101.2, 101.9], [1782.5, 2161.5], [0.0121, 0.0188], [78010, 78890], [999, 1001]]) {
    const ticks = mainPriceTicks(low, high);
    expect(ticks.length).toBe(2);
    expect(ticks[0] > low && ticks[1] <= high).toBe(true);
  }
  expect(mainPriceTicks(5, 5)).toEqual([]);
});

test("sub pane lines", () => {
  expect(volumeTicks(5825, 5400)).toEqual([2800]);
  expect(volumeTicks(5825, 5825)).toEqual([2800, 5600]);
  expect(studyTicks(0, 7667)).toEqual([2000, 4000, 6000]);
  expect(studyTicks(0, 3833)).toEqual([1000, 2000, 3000]);
  expect(studyTicks(-10, 10)).toEqual([-5, 0, 5, 10]);
});

test("axis text", () => {
  expect(axisText(130000)).toBe("13万");
  expect(axisText(2800)).toBe("2800.0");
  expect(axisText(0.25)).toBe("0.25");
});

test("a moving average skips windows with a missing close", () => {
  expect(movingAverage([1, 2, 3, 4], 2).slice(1)).toEqual([1.5, 2.5, 3.5]);
  const gap = movingAverage([1, Number.NaN, 3, 5, 7], 2);
  expect(gap.map((value) => Number.isFinite(value))).toEqual([false, false, false, true, true]);
  expect(gap[4]).toBe(6);
});

test("a hairline sits on a pixel centre", () => {
  expect(hairline(0, 0.5)).toBe(0.25);
  expect(hairline(10.6, 0.5)).toBe(10.75);
});

test("MA组合 averages by each supported algorithm", () => {
  const closes = [1, 2, 3, 4, 6];
  expect(Math.abs(averageBy("算数平均MA", closes, 3)[4] - 13 / 3) < 1e-9).toBe(true);
  expect(Math.abs(averageBy("线性加权EMA2", closes, 3)[4] - (3 + 8 + 18) / 6) < 1e-9).toBe(true);
  expect(averageBy("指数加权EXPMA", closes, 3)).toEqual([1, 1.5, 2.25, 3.125, 4.5625]);
  expect(Math.abs(averageBy("三角TRMA", closes, 3)[4] - (3.5 + 5) / 2) < 1e-9).toBe(true);
  // A straight rise goes on by one step.
  expect(Math.abs(averageBy("时间序列TSMA", [1, 2, 3, 4], 3)[3] - 5) < 1e-9).toBe(true);
  expect(averageBy("时间序列TSMA", closes, 3)[1]).toBeNaN();
});
