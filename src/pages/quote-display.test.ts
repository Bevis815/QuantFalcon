// SPDX-License-Identifier: GPL-3.0-only
import { expect, test } from "nsh/test";
import { quoteDate, quoteNumbers, quoteTradeUnit } from "./quote-display";

test("futures quotes keep contract precision and color each price against settlement", () => {
  const cells = quoteNumbers({
    last: "3866.3999", previousSettlement: "3857.8000", decimal: "1",
    bid: "3866", ask: "3866.6001", high: "3868", low: "3851", previousClose: "3855.6",
    volume: "12885", openInterest: "142952", bidVolume: "0", todayDeltaOpi: "-3385",
  });
  expect(cells.last).toEqual({ text: "3866.4", tone: "up" });
  expect(cells.bid.text).toBe("3866.0");
  expect(cells.change.text).toBe("8.6");
  expect(cells.changePct.text).toBe("0.22%");
  expect(cells.high.tone).toBe("up");
  expect(cells.low.tone).toBe("down");
  expect(cells.previousClose.tone).toBe("neutral");
  expect(cells.speculation.text).toBe("0.09");
  expect(cells.volume.text).toBe("12885");
  expect(cells.bidVolume.text).toBe("0");
  expect(cells.dailyInterest.text).toBe("-3385");
});

test("derived quote columns follow the week, trend, speed, and capital rules", () => {
  const cells = quoteNumbers({
    last: "3866.4", open: "3850", high: "3880", low: "3840", previousSettlement: "3857.8", decimal: "1",
    weekBase: "3800", monthBase: "3900", speed: "0.0002", deposited: "176012000000", fundFlow: "-688100",
    deltaVolume: "0",
  });
  expect(cells.weekChange).toEqual({ text: "1.75%", tone: "up" });
  expect(cells.monthChange).toEqual({ text: "-0.86%", tone: "down" });
  expect(cells.trend.text).toBe("0.41");
  expect(cells.speed).toEqual({ text: "0.02%", tone: "up" });
  expect(cells.deposited.text).toBe("1760.12亿");
  expect(cells.fundFlow).toEqual({ text: "-69万", tone: "down" });
  expect(cells.currentVolume.text).toBe("—");
});

test("option board columns keep received six-byte totals and blank missing ones", () => {
  const filled = quoteNumbers({ optionVolume: "18369", optionInterest: "48527" });
  expect(filled.pitVolume.text).toBe("18369");
  expect(filled.pitInterest.text).toBe("48527");
  const missing = quoteNumbers({});
  expect(missing.pitVolume.text).toBe("—");
  expect(missing.pitInterest.text).toBe("—");
  const zero = quoteNumbers({ optionVolume: "0", optionInterest: "0" });
  expect(zero.pitVolume.text).toBe("----");
  expect(zero.pitInterest.text).toBe("----");
});

test("cash quotes change against yesterday close and leave settlement for futures", () => {
  const cash = quoteNumbers({
    last: "6.7004", previousClose: "6.7040", previousSettlement: "6.6900", decimal: "4", basis: "close",
  });
  expect(cash.change.text).toBe("-0.0036");
  expect(cash.changePct.text).toBe("-0.05%");
  expect(cash.last.tone).toBe("down");
  const futures = quoteNumbers({
    last: "6.7004", previousClose: "6.7040", previousSettlement: "6.6900", decimal: "4",
  });
  expect(futures.change.text).toBe("0.0104");
  expect(futures.last.tone).toBe("up");
});

test("zero price slots remain missing without erasing real zero quantities or flat returns", () => {
  const absent = quoteNumbers({ last: "0", bid: "0.000", ask: "—", previousSettlement: "0", volume: "0", openInterest: "0" });
  expect(absent.last).toEqual({ text: "—", tone: "missing" });
  expect(absent.bid.text).toBe("—");
  expect(absent.changePct.text).toBe("—");
  expect(absent.volume.text).toBe("0");
  expect(absent.speculation.text).toBe("—");
  const flat = quoteNumbers({ last: "102.820", previousSettlement: "102.82", decimal: "3" });
  expect(flat.last.text).toBe("102.820");
  expect(flat.change.text).toBe("0.000");
  expect(flat.changePct).toEqual({ text: "0.00%", tone: "neutral" });
});

test("metadata uses compact expiry and documented lot sizes", () => {
  expect(quoteDate("2027-03-19").text).toBe("20270319");
  expect(quoteDate("").text).toBe("—");
  expect(quoteTradeUnit("300", "元/点").text).toBe("300元/点");
  expect(quoteTradeUnit("", "盎司/手").text).toBe("—");
  expect(quoteTradeUnit("10", "").text).toBe("—");
});

test("the futures grid hides clearly stale lastdate rows without inventing a replacement", () => {
  expect(quoteDate("2026-01-16", "IF2701", "CFFEX").text).toBe("—");
  expect(quoteDate("2025-03-14", "TS2703", "CFFEX").text).toBe("—");
  expect(quoteDate("2027-03-19", "IF2703", "CFFEX").text).toBe("20270319");
  expect(quoteDate("2026-12-31", "SC2701", "INE").text).toBe("20261231");
  expect(quoteDate("2029-12-31", "TA001", "CZCE").text).toBe("20291231");
});
