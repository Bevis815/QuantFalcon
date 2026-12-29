// SPDX-License-Identifier: GPL-3.0-only
import { signal } from "nsh";

export const klineChartPage = signal<"分时图" | "K线图" | "资讯链" | "F10资料">("K线图");
/** 画线工具箱 is open. */
export const klineChartToolsOpen = signal(false);
export const klineWarningOpen = signal(false);
export const klineQuotePanelOpen = signal(true);

export const klineShowSwingPrices = signal(true);
export const klineHideDrawings = signal(false);
export const klineHideMainIndicators = signal(false);
export const klineEnlargeMain = signal(false);
export const klineVerticalScale = signal(1);
export const klineReverseCoord = signal(false);
export const klineLogCoord = signal(false);
export const klineShowXAxis = signal(true);
export const klineShowYAxis = signal(true);
export const klineShowLimitLines = signal(false);
export const klineShowPressureLines = signal(false);
export const klineShowXGrid = signal(false);
export const klineShowYGrid = signal(true);
export const klineShowDaySplit = signal(false);
export const klineShowOvernightBox = signal(false);
export const klineShowOvernightGap = signal(false);
export const klineShowUnfilledGap = signal(false);
export const klineShowYearLine = signal(false);
export const klineIncludeOverlayInScale = signal(false);
export const klineShowWarningLines = signal(true);
export const klineShowCostLine = signal(true);
export const klineShowOrderLines = signal(true);
export const klineShowTradeDots = signal(false);
export const klineDrawColorDialogOpen = signal(false);
export const klineDrawManagerOpen = signal(false);
/** The drawing whose 画线属性 dialog is open. */
export const klineDrawPropsId = signal<number | null>(null);
/** The drawing under the pointer. */
export const klineHoverDrawingId = signal<number | null>(null);

/** 分析周期数字代码 typed into the 键盘精灵: 0 Tick, 1 1分钟, 2 3分钟 … 9 日线, 13 周线, 14 月线. */
export const PERIOD_CODE_PERIODS: Record<string, string> = {
  "0": "Tick", "1": "1分钟", "2": "3分钟", "3": "5分钟", "4": "10分钟", "5": "15分钟",
  "6": "30分钟", "7": "60分钟", "8": "3小时", "9": "日线", "13": "周线", "14": "月线",
  "17": "15秒", "18": "30秒",
};

export const klineChartStyle = signal<"K线" | "竹线" | "宝塔线" | "收盘线">("K线");
export const klineMainOverlays = signal<string[]>(["均线"]);
export const klineSubPanes = signal<string[]>(["CJL", "CCL"]);
export const klineSubPaneHeights = signal<number[]>([168, 188]);
export const SUB_PANE_MIN = 72;
export const SUB_PANE_MAX = 420;

/** Saved heights, or null when the text is not a list of usable numbers. */
export function parseSubPaneHeights(text: string): number[] | null {
  if (!text) return null;
  try {
    const value: unknown = JSON.parse(text);
    if (!Array.isArray(value) || value.length === 0) return null;
    if (!value.every((height) => typeof height === "number" && Number.isFinite(height))) return null;
    return value.map((height: number) => Math.min(SUB_PANE_MAX, Math.max(SUB_PANE_MIN, Math.round(height))));
  } catch {
    return null;
  }
}

export function showKlineWarningList() {
  klineWarningOpen.set(true);
}

export function toggleFlag(flag: { (): boolean; set(value: boolean): void }) {
  flag.set(!flag());
}

export function addKlineSubPane(name: string) {
  const current = klineSubPanes();
  if (current.includes(name)) return;
  klineSubPanes.set([...current, name]);
}

export function removeKlineSubPane() {
  const current = klineSubPanes();
  if (current.length <= 1) return;
  klineSubPanes.set(current.slice(0, -1));
}

export function setKlineSubPane(index: number, name: string) {
  const current = [...klineSubPanes()];
  if (index < 0) return;
  if (index >= current.length) {
    klineSubPanes.set([...current, name]);
    return;
  }
  current[index] = name;
  klineSubPanes.set(current);
}

export function toggleMainOverlay(name: string) {
  const current = klineMainOverlays();
  klineMainOverlays.set(current.includes(name) ? current.filter((item) => item !== name) : [...current, name]);
}
