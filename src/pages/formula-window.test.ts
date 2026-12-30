// SPDX-License-Identifier: GPL-3.0-only
import { expect, test } from "nsh/test";
import type { FormulaLineDto, FormulaRunDto } from "quantfalcon-native";
import { formulaViews, formulaWindow, windowSegments, windowSeries } from "./formula-window";

const barsAt = (from: number, to: number) =>
  Array.from({ length: to - from }, (_, index) => ({ timeUnix: (from + index) * 300 }));
const timesAt = (from: number, to: number) => barsAt(from, to).map((bar) => bar.timeUnix);

/** A run over bars `from..to` whose values and segments name the bar they belong to. */
function runOver(from: number, to: number): FormulaRunDto {
  const numbers = Array.from({ length: to - from }, (_, index) => from + index);
  const line: FormulaLineDto = {
    name: "A", last: "", color: "", style: "", width: 1, nodraw: false, output: true,
    values: numbers,
    texts: numbers.map(String),
    colors: numbers.map((bar) => `#${bar}`),
    stickFrom: [], stickTo: [],
    segments: numbers.flatMap((bar, index) => [index, bar, index, bar + 0.5]),
  };
  return { times: timesAt(from, to), lines: [line] };
}

test("a formula stays on its bars while the chart is dragged", () => {
  const run = runOver(100, 200);
  for (const left of [100, 137, 180]) {
    const [view] = formulaViews(run, barsAt(left, left + 20));
    expect(view.values).toEqual(Array.from({ length: 20 }, (_, index) => left + index));
    expect(view.texts[3]).toBe(String(left + 3));
    expect(view.colors[3]).toBe(`#${left + 3}`);
    expect(view.segments[3]).toEqual({ x1: 3, y1: left + 3, x2: 3, y2: left + 3.5 });
    expect(view.segments.length).toBe(20);
  }
});

test("older history loaded during a run leaves the new bars empty and moves nothing", () => {
  const [view] = formulaViews(runOver(100, 200), barsAt(95, 105));
  expect(view.values.map((value) => (Number.isFinite(value) ? value : null)))
    .toEqual([null, null, null, null, null, 100, 101, 102, 103, 104]);
  expect(view.texts.slice(4, 6)).toEqual(["", "100"]);
  expect(view.segments[0]).toEqual({ x1: 5, y1: 100, x2: 5, y2: 100.5 });
  expect(view.segments.length).toBe(5);
});

test("a bar newer than the run is empty", () => {
  const [view] = formulaViews(runOver(100, 200), barsAt(197, 202));
  expect(view.values.slice(0, 3)).toEqual([197, 198, 199]);
  expect(view.values.slice(3).some(Number.isFinite)).toBe(false);
  expect(view.segments.map((segment) => segment.x1)).toEqual([0, 1, 2]);
});

test("bars the run does not have at all show nothing", () => {
  const [view] = formulaViews(runOver(100, 200), barsAt(300, 310));
  expect(view.values.some(Number.isFinite)).toBe(false);
  expect(view.segments).toEqual([]);
  expect(formulaViews(runOver(100, 200), [])[0].values).toEqual([]);
});

test("a gap in the run keeps the bars after it in place", () => {
  const window = formulaWindow([...timesAt(0, 5), ...timesAt(7, 12)], barsAt(3, 10));
  expect(window.rows).toEqual([3, 4, -1, -1, 5, 6, 7]);
  expect(windowSeries(["a", "b", "c", "d", "e", "f", "g", "h"], window, "")).toEqual(["d", "e", "", "", "f", "g", "h"]);
});

test("segments are cut at the edges of the screen, in any order", () => {
  const window = formulaWindow(timesAt(0, 100), barsAt(10, 21));
  const crossing = { x1: 0, y1: 10, x2: 10, y2: 20 };
  expect(windowSegments([0, 0, 40, 40], window)).toEqual([crossing]);
  expect(windowSegments([40, 40, 0, 0], window)).toEqual([crossing]);
  expect(windowSegments([90, 1, 95, 1, 0, 0, 40, 40, 1, 1, 2, 1], window)).toEqual([crossing]);
  expect(windowSegments([1, 1, 2, 1, 12, 5, 14, 5, 12, Number.NaN, 14, 5, 30, 1, 31, 1], window))
    .toEqual([{ x1: 2, y1: 5, x2: 4, y2: 5 }]);
});

test("a line without values keeps its place for the default colours", () => {
  const run = runOver(0, 10);
  const empty = { ...run.lines[0], values: [], texts: [], colors: [], segments: [], nodraw: true, output: false };
  const views = formulaViews({ times: run.times, lines: [empty, run.lines[0]] }, barsAt(0, 5));
  expect(views.length).toBe(1);
  expect(views[0].color).toBe("#ffff00");
});
