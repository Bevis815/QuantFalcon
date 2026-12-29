// SPDX-License-Identifier: GPL-3.0-only
import { expect, test } from "nsh/test";
import { keepUnchangedRows, LIVE_BOARD_LIMIT, liveBoardWindowStart, quoteBoardFillWidth, quoteBoardPadCount } from "./quote-board";

test("the entire main board stays subscribed while scrolling", () => {
  expect(liveBoardWindowStart(LIVE_BOARD_LIMIT, 0, 40)).toBe(0);
  expect(liveBoardWindowStart(LIVE_BOARD_LIMIT, 156, 44)).toBe(0);
});

test("a larger board keeps all visible rows subscribed across windows and at the end", () => {
  const total = 576;
  for (const height of [36, 90, 150]) {
    for (let first = 0; first <= total - height; first++) {
      const start = liveBoardWindowStart(total, first, height);
      expect(start <= first && start + LIVE_BOARD_LIMIT >= first + height).toBe(true);
    }
    expect(liveBoardWindowStart(total, total - height, height)).toBe(total - LIVE_BOARD_LIMIT);
  }
});

test("a short board pads empty rows to the pane height", () => {
  expect(quoteBoardPadCount(12, 240, 24)).toBe(8);
  expect(quoteBoardPadCount(4, 240, 24)).toBe(6);
  expect(quoteBoardPadCount(0, 240, 24)).toBe(10);
  expect(quoteBoardPadCount(10, 240, 24)).toBe(0);
  expect(quoteBoardPadCount(8, 0, 24)).toBe(0);
});

test("the quote grid stretches to the pane and keeps a wider column set", () => {
  expect(quoteBoardFillWidth(1800, 2400)).toBe(2400);
  expect(quoteBoardFillWidth(1800, 1200)).toBe(1800);
});

test("a refreshed list keeps the rows that did not change", () => {
  const before = [{ symbol: "A", last: "1" }, { symbol: "B", last: "2" }];
  const copy = () => before.map((row) => ({ ...row }));
  expect(keepUnchangedRows(before, copy()) === before).toBe(true);
  const changed = keepUnchangedRows(before, [{ symbol: "A", last: "1" }, { symbol: "B", last: "3" }]);
  expect(changed[0] === before[0]).toBe(true);
  expect(changed[1].last).toBe("3");
  const moved = keepUnchangedRows(before, copy().reverse());
  expect(moved.map((row) => row.symbol).join("")).toBe("BA");
  expect(moved[1] === before[0]).toBe(true);
  expect(keepUnchangedRows(before, copy().slice(0, 1)).length).toBe(1);
});
