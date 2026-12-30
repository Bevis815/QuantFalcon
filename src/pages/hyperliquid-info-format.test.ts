// SPDX-License-Identifier: GPL-3.0-only
import { expect, test } from "nsh/test";
import {
  contractStatus, grouped, intervalText, isolatedOnly, marginModeText, nextSettlement, otherPredictions, ownPrediction,
  ratePct, signedPct, signTone,
} from "./hyperliquid-info-format";

test("large decimals are grouped without losing digits", () => {
  expect(grouped("2844644903.6811676025", 4)).toBe("2,844,644,903.6812");
  expect(grouped("-1234567.5", 2)).toBe("-1,234,567.5");
  expect(grouped("999", 0)).toBe("999");
  expect(grouped("0", 2)).toBe("0");
  expect(grouped(null)).toBe("--");
});

test("rates keep the exchange precision and a sign", () => {
  expect(ratePct("0.00125")).toBe("+0.00125%");
  expect(ratePct("-0.0034")).toBe("-0.0034%");
  expect(ratePct("0")).toBe("0%");
  expect(ratePct(null)).toBe("--");
  expect(signedPct("1.236", 2)).toBe("+1.24%");
});

test("positive is green, negative is red and missing is grey", () => {
  expect(signTone("0.1")).toBe("text-down");
  expect(signTone("-0.1")).toBe("text-up");
  expect(signTone("0.000")).toBe("text-foreground");
  expect(signTone(null)).toBe("text-[#777777]");
});

test("the Hyperliquid prediction is separated from other venues", () => {
  const detail = { predictedFundings: [
    { venue: "BinPerp", fundingPct: "0.01" }, { venue: "HlPerp", fundingPct: "0.00125" }, { venue: "BybitPerp", fundingPct: null },
  ] };
  expect(ownPrediction(detail)?.fundingPct).toBe("0.00125");
  expect(otherPredictions(detail).map((p) => p.venue)).toEqual(["BinPerp"]);
  expect(ownPrediction(null)).toBe(null);
});

test("a settlement in the past moves to the next one", () => {
  const hour = 3600000;
  const p = { nextFundingTime: 10 * hour, fundingIntervalHours: 1 };
  expect(nextSettlement(p, 9.5 * hour)).toBe(10 * hour);
  expect(nextSettlement(p, 10 * hour)).toBe(11 * hour);
  expect(nextSettlement(p, 12.5 * hour)).toBe(13 * hour);
  expect(nextSettlement({ nextFundingTime: 10 * hour }, 11 * hour)).toBe(null);
  expect(nextSettlement(null, hour)).toBe(null);
  expect(intervalText(8)).toBe("8小时");
  expect(intervalText(null)).toBe("--");
});

test("contract flags follow the API defaults", () => {
  expect(marginModeText({ symbol: "BTC" })).toBe("全仓 / 逐仓");
  expect(isolatedOnly({ symbol: "BTC" })).toBe(false);
  expect(marginModeText({ symbol: "A", onlyIsolatedLegacy: true, marginMode: "strictIsolated" })).toBe("严格逐仓");
  expect(marginModeText({ symbol: "A", marginMode: "noCross" })).toBe("逐仓");
  expect(isolatedOnly({ symbol: "A", marginMode: "noCross" })).toBe(true);
  expect(marginModeText(null)).toBe(null);
  expect(contractStatus({ symbol: "A", isDelisted: true })).toBe("已下架");
  expect(contractStatus({ symbol: "A" })).toBe("正常");
  expect(contractStatus(undefined)).toBe(null);
});
