// SPDX-License-Identifier: GPL-3.0-only
import { signal } from "nsh";
import type { FormulaLineDto } from "quantfalcon-native";
import { formulaLineColor, type FormulaView } from "./kline-paint";

export type HyperStudyPane = "main" | 0 | 1;
export const hyperMainStudies = signal<string[]>(["均线"]);
export const hyperSubStudies = signal<string[]>(["CJL", "MACD"]);
export const hyperStudyTarget = signal<HyperStudyPane>("main");
export const hyperStudyRevision = signal(0);

export function normalizeHyperStudy(name: string): string {
  if (name === "MA" || name === "MA组合" || name === "均线") return "均线";
  if (name === "成交量") return "CJL";
  if (name === "持仓量" || name === "CL") return "CCL";
  return name;
}

export function hyperStudyEntryName(name: string): string {
  return name === "均线" ? "MA组合" : name;
}

export function setHyperStudy(name: string, pane: HyperStudyPane, replace = false) {
  const normalized = normalizeHyperStudy(name);
  if (pane === "main") {
    if (["K线图", "K线", "只显示K线"].includes(normalized)) {
      hyperMainStudies.set([]);
      return;
    }
    if (replace) hyperMainStudies.set([normalized]);
    else if (!hyperMainStudies().includes(normalized)) hyperMainStudies.set([...hyperMainStudies(), normalized]);
    return;
  }
  const panes = [...hyperSubStudies()];
  panes[pane] = ["K线图", "K线", "只显示K线"].includes(normalized) ? (pane === 0 ? "CJL" : "MACD") : normalized;
  hyperSubStudies.set(panes);
}

export function removeHyperStudy(name: string, pane: "main" | number) {
  if (pane === "main") {
    const normalized = normalizeHyperStudy(name);
    hyperMainStudies.set(hyperMainStudies().filter((item) => item !== normalized));
  } else if (pane === 0 || pane === 1) {
    setHyperStudy(pane === 0 ? "CJL" : "MACD", pane, true);
  }
}

const timeIndexes = new WeakMap<number[], Map<number, number>>();

export function hyperFormulaViews(
  lines: FormulaLineDto[],
  times: number[],
  candles: Record<string, any>[],
): FormulaView[] {
  if (!lines.length) return [];
  let index = timeIndexes.get(times);
  if (!index) {
    index = new Map<number, number>();
    times.forEach((t, i) => index!.set(t, i));
    timeIndexes.set(times, index);
  }
  const positions = candles.map((c) => index!.get(c.t) ?? -1);
  const first = positions.find((p) => p >= 0) ?? 0;
  return lines.map((line, i) => {
    const nums = (values: (number | null)[] | undefined) =>
      positions.map((p) => {
        const v = p >= 0 ? values?.[p] : null;
        return v == null ? Number.NaN : Number(v);
      });
    const segments: FormulaView["segments"] = [];
    const raw = line.segments ?? [];
    for (let j = 0; j + 3 < raw.length; j += 4) {
      const [x1, y1, x2, y2] = raw.slice(j, j + 4);
      if ([x1, y1, x2, y2].every(Number.isFinite)) {
        segments.push({ x1: x1 - first, y1, x2: x2 - first, y2 });
      }
    }
    return {
      line,
      color: formulaLineColor(line, i),
      values: nums(line.values),
      from: nums(line.stickFrom),
      to: nums(line.stickTo),
      colors: positions.map((p) => (p >= 0 ? line.colors?.[p] ?? "" : "")),
      texts: positions.map((p) => (p >= 0 ? line.texts?.[p] ?? "" : "")),
      segments,
    };
  });
}

export function hyperFormulaValues(views: FormulaView[]): number[] {
  const values: number[] = [];
  for (const v of views) {
    if (!v.line.nodraw) {
      for (const n of v.values) if (Number.isFinite(n)) values.push(n);
      if (v.line.style === "STICKLINE" || v.line.style === "FILLRGN") {
        for (const n of [...v.from, ...v.to]) if (Number.isFinite(n)) values.push(n);
      }
    }
    for (const s of v.segments) values.push(s.y1, s.y2);
  }
  return values;
}

export function hyperFormulaTitle(views: FormulaView[]) {
  const outputs = views.filter((v) => v.line.output && v.line.name && v.line.name !== "输出");
  const status = outputs.filter((v) => v.line.nodraw);
  return status.length ? status : outputs;
}
