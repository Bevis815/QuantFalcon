// SPDX-License-Identifier: GPL-3.0-only
import type { QuoteCell } from "./quote-display";

export type QuoteColumnLayout = {
  order: string[];
  hidden: string[];
  /** Custom widths, keyed by `${language}:${column}`. */
  widths: Record<string, number>;
};

export const emptyColumnLayout = (): QuoteColumnLayout => ({ order: [], hidden: [], widths: {} });

export function acceptColumnLayouts(value: unknown): Record<string, QuoteColumnLayout> | null {
  if (!value || typeof value !== "object" || Array.isArray(value)) return null;
  const out: Record<string, QuoteColumnLayout> = {};
  const strings = (items: unknown) => Array.isArray(items) ? items.filter((item): item is string => typeof item === "string") : [];
  for (const [key, raw] of Object.entries(value as Record<string, unknown>)) {
    if (!raw || typeof raw !== "object") continue;
    const item = raw as Partial<QuoteColumnLayout>;
    const widths: Record<string, number> = {};
    if (item.widths && typeof item.widths === "object") {
      for (const [column, width] of Object.entries(item.widths)) {
        if (typeof width === "number" && Number.isFinite(width)) widths[column] = clampColumnWidth(width);
      }
    }
    out[key] = { order: strings(item.order), hidden: strings(item.hidden), widths };
  }
  return out;
}

export const clampColumnWidth = (width: number) => Math.min(600, Math.max(28, Math.round(width)));

/** Every column of the page in the user's order, hidden ones included. */
export function orderedColumns<T extends { key: string }>(base: T[], order: string[]): T[] {
  const byKey = new Map(base.map((column) => [column.key, column]));
  const out: T[] = [];
  for (const key of order) {
    const column = byKey.get(key);
    if (column) {
      out.push(column);
      byKey.delete(key);
    }
  }
  base.forEach((column, index) => {
    if (!byKey.has(column.key)) return;
    let at = 0;
    for (let before = index - 1; before >= 0; before--) {
      const found = out.findIndex((item) => item.key === base[before].key);
      if (found >= 0) {
        at = found + 1;
        break;
      }
    }
    out.splice(at, 0, column);
    byKey.delete(column.key);
  });
  return [...out.filter((column) => column.key === "direction"), ...out.filter((column) => column.key !== "direction")];
}

/** Moves `key` into the place of `target`. */
export function moveColumn(order: string[], key: string, target: string): string[] {
  const from = order.indexOf(key);
  const to = order.indexOf(target);
  if (from < 0 || to < 0 || from === to || key === "direction" || target === "direction") return order;
  const next = [...order];
  next.splice(from, 1);
  next.splice(to, 0, key);
  return next;
}

export const TEXT_COLUMNS = new Set(["name", "exchange", "code", "nameId", "dynamic", "time", "quoteUnit", "tradeUnit", "optionType"]);

type SortValue = number | string | null;

export function quoteSortValue(key: string, cell?: QuoteCell): SortValue {
  if (!cell || cell.tone === "missing") return null;
  const text = (cell.text ?? "").trim();
  if (!text || text === "—" || /^-+$/.test(text)) return null;
  if (TEXT_COLUMNS.has(key)) return text;
  if (key === "direction") return text === "↑" ? 1 : text === "↓" ? -1 : null;
  const match = /^([+-]?(?:\d+(?:\.\d*)?|\.\d+)(?:e[+-]?\d+)?)\s*(%|万|亿)?$/i.exec(text.replace(/,/g, ""));
  if (!match) return text;
  const number = Number(match[1]);
  if (!Number.isFinite(number)) return null;
  return number * (match[2] === "万" ? 1e4 : match[2] === "亿" ? 1e8 : 1);
}

function compareText(a: string, b: string): number {
  return a.localeCompare(b, "zh-CN", { numeric: true });
}

/** Stable sort; contracts without a value stay at the end in both directions. */
export function sortQuoteRows<T>(rows: T[], key: string, descending: boolean, cell: (row: T, index: number) => QuoteCell | undefined): T[] {
  return rows
    .map((row, index) => ({ row, index, value: quoteSortValue(key, cell(row, index)) }))
    .sort((a, b) => {
      const x = a.value;
      const y = b.value;
      if (x === null || y === null) {
        if (x === y) return a.index - b.index;
        return x === null ? 1 : -1;
      }
      let result: number;
      if (typeof x === "number" && typeof y === "number") result = x - y;
      else if (typeof x === "number") result = -1;
      else if (typeof y === "number") result = 1;
      else result = compareText(x, y);
      if (result === 0) return a.index - b.index;
      return descending ? -result : result;
    })
    .map((item) => item.row);
}
