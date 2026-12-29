// SPDX-License-Identifier: GPL-3.0-only
import type { DockAreaLayout } from "nsh/base";

export const PANEL_LABEL: Record<string, string> = {
  quotes: "自选行情",
  kline: "K线主图",
  trade: "交易面板",
  formula: "公式",
  tools: "工具",
};

export type PanelId = "quotes" | "kline" | "trade" | "formula" | "tools";

export const ALL_PANELS: PanelId[] = ["quotes", "kline", "trade", "formula", "tools"];

const REQUIRED: PanelId[] = ["quotes", "kline", "trade"];

/** Saved shell layout: dock tree plus panels currently in their own windows. */
export type ShellLayoutV1 = {
  version: 1;
  dock: DockAreaLayout;
  detached: PanelId[];
};

export function defaultDockLayout(): DockAreaLayout {
  return {
    center: {
      type: "split",
      axis: "horizontal",
      children: [{ type: "tabs", panels: ["kline", "formula"] }],
    },
    left: {
      layout: { type: "tabs", panels: ["quotes"] },
      size: 760,
      open: true,
      collapsible: true,
    },
    bottom: {
      layout: { type: "tabs", panels: ["trade", "tools"] },
      size: 280,
      open: true,
      collapsible: true,
    },
  };
}

export function panelHome(panel: string): "left" | "center" | "bottom" {
  if (panel === "quotes") return "left";
  if (panel === "trade" || panel === "tools") return "bottom";
  return "center";
}

export function panelDefaultSize(panel: PanelId): number | null {
  if (panel === "quotes") return 760;
  if (panel === "trade" || panel === "tools") return 280;
  return null;
}

export function panelWindowId(panel: PanelId): string {
  return `panel-${panel}`;
}

export function isPanelId(value: string): value is PanelId {
  return (ALL_PANELS as string[]).includes(value);
}

function collectPanelIds(node: unknown, out: Set<string>): void {
  if (!node || typeof node !== "object") return;
  if (Array.isArray(node)) {
    for (const item of node) collectPanelIds(item, out);
    return;
  }
  const record = node as Record<string, unknown>;
  if (Array.isArray(record.panels)) {
    for (const item of record.panels) {
      if (typeof item === "string") out.add(item);
    }
  }
  for (const value of Object.values(record)) collectPanelIds(value, out);
}

function isDockLayout(value: unknown): value is DockAreaLayout {
  if (!value || typeof value !== "object") return false;
  const center = (value as DockAreaLayout).center;
  return center?.type === "split" || center?.type === "tabs";
}

function normalizeDetached(raw: unknown, dock: DockAreaLayout): PanelId[] {
  if (!Array.isArray(raw)) return [];
  const inDock = new Set<string>();
  collectPanelIds(dock, inDock);
  const seen = new Set<string>();
  const out: PanelId[] = [];
  for (const item of raw) {
    if (typeof item !== "string" || !isPanelId(item)) continue;
    if (inDock.has(item) || seen.has(item)) continue;
    seen.add(item);
    out.push(item);
  }
  return out;
}

export function parseShellLayout(raw: string): ShellLayoutV1 | null {
  if (!raw) return null;
  try {
    const value = JSON.parse(raw) as unknown;
    if (!value || typeof value !== "object") return null;

    const record = value as Record<string, unknown>;
    if (record.version === 1 && isDockLayout(record.dock)) {
      return {
        version: 1,
        dock: record.dock,
        detached: normalizeDetached(record.detached, record.dock),
      };
    }

    if (isDockLayout(value)) {
      return { version: 1, dock: value, detached: [] };
    }
    return null;
  } catch {
    return null;
  }
}

/** @deprecated use parseShellLayout; kept for call sites that only need the dock tree. */
export function parseDockLayout(raw: string): DockAreaLayout | null {
  return parseShellLayout(raw)?.dock ?? null;
}

export function serializeShellLayout(dock: DockAreaLayout, detached: PanelId[]): string {
  const clean = normalizeDetached(detached, dock);
  const payload: ShellLayoutV1 = { version: 1, dock, detached: clean };
  return JSON.stringify(payload);
}

export function requiredPanelsPresent(dock: DockAreaLayout, detached: PanelId[]): boolean {
  const present = new Set<string>(detached);
  collectPanelIds(dock, present);
  return REQUIRED.every((id) => present.has(id));
}
