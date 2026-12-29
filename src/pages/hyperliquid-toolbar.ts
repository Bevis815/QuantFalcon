// SPDX-License-Identifier: GPL-3.0-only
import { signal } from "nsh";
import { currentWorkspace } from "../store";

export type HyperChartAction = "zoomin" | "zoomout" | "left" | "right" | "range";

export interface HyperToolbarController {
  symbol: () => string;
  interval: () => string;
  range: () => boolean;
  setInterval: (interval: string) => void;
  back: () => void;
  alerts: () => void;
  step: (delta: number) => void;
  chart: (action: HyperChartAction) => void;
}

export type HyperChartController = (action: HyperChartAction) => void;

export const hyperToolbar = signal<HyperToolbarController | null>(null);
export const hyperChartController = signal<{ run: (action: HyperChartAction) => void } | null>(null);
export const hyperRange = signal(false);

export function activeHyperToolbar(): HyperToolbarController | null {
  const controller = hyperToolbar();
  return controller && currentWorkspace() === "quotes" && controller.symbol() ? controller : null;
}

/** Separate storage namespace for Hyperliquid drawings. */
export function hyperDrawingSymbol(symbol: string): string {
  if (/^[A-Z0-9]{1,20}$/.test(symbol)) return `HYPERLIQUID_${symbol}`;
  // Preserve case and other characters with an unambiguous encoding.
  let encoded = "";
  for (let i = 0; i < symbol.length; i++) encoded += symbol.charCodeAt(i).toString(16).padStart(4, "0");
  if (encoded.length <= 28) return `HL-${encoded}`;
  let a = 2166136261, b = 5381;
  for (let i = 0; i < symbol.length; i++) {
    a = Math.imul(a ^ symbol.charCodeAt(i), 16777619) >>> 0;
    b = (Math.imul(b, 33) ^ symbol.charCodeAt(i)) >>> 0;
  }
  return `HL-${a.toString(16)}-${b.toString(16)}`;
}
