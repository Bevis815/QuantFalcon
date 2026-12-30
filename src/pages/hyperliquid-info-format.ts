// SPDX-License-Identifier: GPL-3.0-only
// Display rules shared by the Hyperliquid funding, open-interest and contract-info pages.
import { fmt, type HL } from "./hyperliquid-chart";

export const HISTORY_RANGES = [
  { id: "1d", label: "1天" },
  { id: "7d", label: "7天" },
  { id: "30d", label: "30天" },
  { id: "all", label: "全部" },
] as const;
export type HistoryRange = (typeof HISTORY_RANGES)[number]["id"];

const HOUR = 3600000;

/** Decimal string with thousands separators. Missing values stay "--". */
export function grouped(value: unknown, digits = 2): string {
  const shown = fmt(value, digits);
  const match = /^(-?)(\d+)(\.\d+)?$/.exec(shown);
  if (!match) return shown;
  return `${match[1]}${match[2].replace(/\B(?=(\d{3})+$)/g, ",")}${match[3] ?? ""}`;
}

/** Percentage with an explicit sign, so direction does not depend on colour alone. */
export function signedPct(value: unknown, digits: number): string {
  const shown = fmt(value, digits, "%");
  return shown === "--" || shown.startsWith("-") || /^0%$/.test(shown) ? shown : `+${shown}`;
}

/** Funding rates need six decimals: 0.00125% would otherwise be shown as 0.0013%. */
export const ratePct = (value: unknown): string => signedPct(value, 6);

/**
 * These pages show positive values in green and negative values in red. The theme names its
 * colours after price direction (up is red), hence the crossed tokens.
 */
export function signTone(value: unknown): string {
  if (value === null || value === undefined || value === "") return "text-[#777777]";
  const s = String(value);
  if (/^-?0*(?:\.0*)?$/.test(s)) return "text-foreground";
  return s.startsWith("-") ? "text-up" : "text-down";
}

export function intervalText(hours: unknown): string {
  return typeof hours === "number" && hours > 0 ? `${hours}小时` : "--";
}

/** Prediction of Hyperliquid itself; the response also lists other venues. */
export function ownPrediction(detail: HL | null): HL | null {
  const list: HL[] = Array.isArray(detail?.predictedFundings) ? detail!.predictedFundings : [];
  return list.find((p) => p.venue === "HlPerp") ?? null;
}

export function otherPredictions(detail: HL | null): HL[] {
  const list: HL[] = Array.isArray(detail?.predictedFundings) ? detail!.predictedFundings : [];
  return list.filter((p) => p.venue !== "HlPerp" && p.fundingPct != null);
}

/** The API may still return the settlement that has just passed; step on by its own interval. */
export function nextSettlement(prediction: HL | null, now: unknown): number | null {
  const time = prediction?.nextFundingTime;
  if (typeof time !== "number" || time <= 0) return null;
  if (typeof now !== "number" || time > now) return time;
  const hours = prediction?.fundingIntervalHours;
  if (typeof hours !== "number" || hours <= 0) return null;
  const step = hours * HOUR;
  return time + (Math.floor((now - time) / step) + 1) * step;
}

export function isolatedOnly(instrument: HL | null | undefined): boolean | null {
  if (!instrument?.symbol) return null;
  // The API leaves these fields out when they do not apply.
  return instrument.onlyIsolatedLegacy === true || !!instrument.marginMode;
}

export function marginModeText(instrument: HL | null | undefined): string | null {
  const isolated = isolatedOnly(instrument);
  if (isolated === null) return null;
  if (!isolated) return "全仓 / 逐仓";
  const mode = instrument?.marginMode;
  if (mode === "strictIsolated") return "严格逐仓";
  if (!mode || mode === "isolated" || mode === "noCross") return "逐仓";
  return String(mode);
}

export function contractStatus(instrument: HL | null | undefined): string | null {
  if (!instrument?.symbol) return null;
  return instrument.isDelisted === true ? "已下架" : "正常";
}
