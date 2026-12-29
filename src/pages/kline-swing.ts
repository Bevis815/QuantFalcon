// SPDX-License-Identifier: GPL-3.0-only
import type { HistoryBarDto } from "quantfalcon-native";

export type SwingKind = "high" | "low";

export type SwingLabel = {
  index: number;
  price: number;
  kind: SwingKind;
  text: string;
  extreme: boolean;
};

export const SWING_COMPARE_PERCENT = 13;

export function swingHalfWindow(barCount: number, percent = SWING_COMPARE_PERCENT): number {
  if (barCount <= 0) return 1;
  return Math.max(1, Math.round((barCount * percent) / 100));
}

function formatPrice(value: number, decimals: number): string {
  const digits = Number.isFinite(decimals) && decimals >= 0 ? decimals : 1;
  return value.toFixed(digits);
}

function isSwingHigh(bars: HistoryBarDto[], index: number, half: number): boolean {
  const price = bars[index]?.highValue;
  if (!Number.isFinite(price)) return false;
  const from = Math.max(0, index - half);
  const to = Math.min(bars.length - 1, index + half);
  for (let cursor = from; cursor <= to; cursor += 1) {
    if (cursor === index) continue;
    if (bars[cursor].highValue > price) return false;
  }
  return true;
}

function isSwingLow(bars: HistoryBarDto[], index: number, half: number): boolean {
  const price = bars[index]?.lowValue;
  if (!Number.isFinite(price)) return false;
  const from = Math.max(0, index - half);
  const to = Math.min(bars.length - 1, index + half);
  for (let cursor = from; cursor <= to; cursor += 1) {
    if (cursor === index) continue;
    if (bars[cursor].lowValue < price) return false;
  }
  return true;
}

export function windowExtremes(bars: HistoryBarDto[]): { highIndex: number; lowIndex: number } {
  let highIndex = 0;
  let lowIndex = 0;
  for (let index = 1; index < bars.length; index += 1) {
    if (bars[index].highValue > bars[highIndex].highValue) highIndex = index;
    if (bars[index].lowValue < bars[lowIndex].lowValue) lowIndex = index;
  }
  return { highIndex, lowIndex };
}

function plateauEnd(
  bars: HistoryBarDto[],
  index: number,
  half: number,
  kind: SwingKind,
): number {
  const price = kind === "high" ? bars[index].highValue : bars[index].lowValue;
  let end = index;
  while (end + 1 < bars.length) {
    const next = kind === "high" ? bars[end + 1].highValue : bars[end + 1].lowValue;
    if (next !== price) break;
    if (kind === "high" ? !isSwingHigh(bars, end + 1, half) : !isSwingLow(bars, end + 1, half)) break;
    end += 1;
  }
  return end;
}

export function swingLabels(
  bars: HistoryBarDto[],
  decimals: number,
  halfWindow = swingHalfWindow(bars.length),
): SwingLabel[] {
  if (bars.length === 0) return [];
  const { highIndex, lowIndex } = windowExtremes(bars);
  const labels: SwingLabel[] = [];
  const seenHigh = new Set<number>();
  const seenLow = new Set<number>();

  const pushHigh = (index: number) => {
    const anchor = plateauEnd(bars, index, halfWindow, "high");
    if (seenHigh.has(anchor)) return;
    seenHigh.add(anchor);
    const price = bars[anchor].highValue;
    labels.push({
      index: anchor,
      price,
      kind: "high",
      extreme: anchor === highIndex || index === highIndex,
      text: formatPrice(price, decimals),
    });
  };
  const pushLow = (index: number) => {
    const anchor = plateauEnd(bars, index, halfWindow, "low");
    if (seenLow.has(anchor)) return;
    seenLow.add(anchor);
    const price = bars[anchor].lowValue;
    labels.push({
      index: anchor,
      price,
      kind: "low",
      extreme: anchor === lowIndex || index === lowIndex,
      text: formatPrice(price, decimals),
    });
  };

  pushHigh(highIndex);
  pushLow(lowIndex);
  for (let index = 0; index < bars.length; index += 1) {
    if (isSwingHigh(bars, index, halfWindow)) pushHigh(index);
    if (isSwingLow(bars, index, halfWindow)) pushLow(index);
  }
  return labels;
}

/** Last confirmed swing high is resistance; last confirmed swing low is support. */
export function latestSwingLevels(
  bars: HistoryBarDto[],
  halfWindow = swingHalfWindow(bars.length),
): { resistance: number | null; support: number | null } {
  if (bars.length === 0) return { resistance: null, support: null };
  let resistance: number | null = null;
  let support: number | null = null;
  for (let index = bars.length - 1; index >= 0; index -= 1) {
    if (resistance == null && isSwingHigh(bars, index, halfWindow)) {
      resistance = bars[index].highValue;
    }
    if (support == null && isSwingLow(bars, index, halfWindow)) {
      support = bars[index].lowValue;
    }
    if (resistance != null && support != null) break;
  }
  return { resistance, support };
}
