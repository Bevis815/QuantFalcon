// SPDX-License-Identifier: GPL-3.0-only
import type { ContractLookupDto } from "quantfalcon-native";
import { quoteText, type QuoteCell } from "./quote-display";

export function numeric(raw?: string): number | undefined {
  if (!raw?.trim() || raw === "—" || raw === "----") return undefined;
  const parsed = Number(raw.replace("%", ""));
  return Number.isFinite(parsed) ? parsed : undefined;
}

/** Days from today to a date, "—" without one. */
export function remainDays(date?: string): string {
  const raw = (date ?? "").replaceAll("-", "");
  if (raw.length !== 8) return "—";
  const end = Date.UTC(Number(raw.slice(0, 4)), Number(raw.slice(4, 6)) - 1, Number(raw.slice(6, 8)));
  const now = new Date();
  const today = Date.UTC(now.getFullYear(), now.getMonth(), now.getDate());
  if (!Number.isFinite(end)) return "—";
  return String(Math.round((end - today) / 86400000));
}

const OPTION_VALUES: Record<string, { raw: (row: ContractLookupDto) => string; digits?: number; percent?: boolean }> = {
  intrinsic: { raw: (row) => row.intrinsic },
  timeValue: { raw: (row) => row.timeValue },
  premium: { raw: (row) => row.premium, digits: 2 },
  moneyness: { raw: (row) => row.moneyness, digits: 2 },
  leverage: { raw: (row) => row.leverage, digits: 2 },
  realLeverage: { raw: (row) => row.realLeverage, digits: 2 },
  iv: { raw: (row) => row.impliedVolatility, digits: 2, percent: true },
  hv: { raw: (row) => row.historicalVolatility, digits: 2, percent: true },
  theory: { raw: (row) => row.theory },
  delta: { raw: (row) => row.delta, digits: 4 },
  gamma: { raw: (row) => row.gamma, digits: 4 },
  theta: { raw: (row) => row.theta, digits: 4 },
  vega: { raw: (row) => row.vega, digits: 4 },
  rho: { raw: (row) => row.rho, digits: 4 },
};

export function optionValue(row: ContractLookupDto, key: string): number | undefined {
  const column = OPTION_VALUES[key];
  const value = column ? numeric(column.raw(row)) : undefined;
  return value === undefined || !column?.percent ? value : value * 100;
}

/** The cell of an option column, undefined for any other column. */
export function optionCell(row: ContractLookupDto, key: string): QuoteCell | undefined {
  const column = OPTION_VALUES[key];
  if (!column) return undefined;
  const value = optionValue(row, key);
  if (value === undefined || (column.percent && value < 0)) return quoteText();
  return quoteText(`${value.toFixed(column.digits ?? (Number(row.decimal) || 0))}${column.percent ? "%" : ""}`);
}
