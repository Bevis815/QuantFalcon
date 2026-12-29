// SPDX-License-Identifier: GPL-3.0-only
import { localSetting } from "../local-settings";
import { signal } from "nsh";
import { Window } from "nsh/desktop";
import { Core } from "quantfalcon-native";
import { acceptLanguage, language, type Language } from "../i18n";
import type { Rule, RunDay } from "./alert-engine";
import { acceptColumnLayouts, type QuoteColumnLayout } from "../pages/quote-columns";

/** `always` is 持续预警: it keeps going off while the condition holds. */
export type TriggerMode = "once" | "repeat" | "always";
export const TRIGGER_LABEL: Record<TriggerMode, string> = { once: "触发一次", repeat: "触发多次", always: "持续预警" };

export interface PriceAlert {
  id: number;
  symbol: string;
  name: string;
  rules: Rule[];
  trigger: TriggerMode;
  sound: string;
  note: string;
  fired: string[];
}

export interface MarketRadar {
  id: number;
  ranges: string[];
  rules: Rule[];
  trigger: TriggerMode;
  sound: string;
  mainOnly: boolean;
  exclude: string[];
}

export interface AlertRecord {
  time: string;
  symbol: string;
  name: string;
  text: string;
}

export interface StatusQuote {
  symbol: string;
  label: string;
}

/** One saved page: what the main window shows. */
export interface SavedPage {
  name: string;
  shortcut: string;
  view: PageView;
}

export interface PageView {
  workspace: string;
  category: string;
  page: string;
  group: string;
  tab: string;
  bottom: string;
  symbol: string;
  period: string;
  chartPage: string;
}

export const OPTION_DEFAULTS = {
  limitHighlight: true,
  sideBar: true,
  gridH: false,
  gridV: false,
  warnToWatch: true,
  priceColor: "与昨日价格比较决定红绿",
  interestColor: "与上一笔比较决定红绿",
  tradeColor: "不变色",
  wheel: "缩放K线图显示比例",
  panSpeed: "1",
  deleteDrawing: false,
  timeshareWheel: "缩放分时图显示比例",
  alertPopup: true,
};
export type MenuOptions = typeof OPTION_DEFAULTS;

export const DEFAULT_STATUS_QUOTES: StatusQuote[] = [
  { symbol: "000001", label: "上证指数" },
  { symbol: localSetting("VALUE_2"), label: "QuantFalcon商品" },
];

/** A setting kept in the local database. Reads are reactive; a change is stored at once. */
function saved<T>(key: string, initial: T, accept: (value: unknown) => T | null) {
  const value = signal<T>(initial);
  return {
    key,
    get: () => value(),
    set(next: T) {
      value.set(next);
      void Core.saveSetting(key, JSON.stringify(next)).catch(() => {});
    },
    async load() {
      try {
        const text = await Core.loadSetting(key);
        const next = text ? accept(JSON.parse(text)) : null;
        value.set(next ?? initial);
      } catch {
        value.set(initial);
      }
    },
  };
}

const rows = <T>(value: unknown) => (Array.isArray(value) ? (value as T[]) : null);

export const alerts = saved<PriceAlert[]>("alerts", [], rows<PriceAlert>);
export const alertRecords = saved<AlertRecord[]>("alert_records", [], rows<AlertRecord>);
export const radars = saved<MarketRadar[]>("radars", [], rows<MarketRadar>);
export const radarRecords = saved<AlertRecord[]>("radar_records", [], rows<AlertRecord>);
export const statusQuotes = saved<StatusQuote[]>("status_quotes", DEFAULT_STATUS_QUOTES, rows<StatusQuote>);
export const pages = saved<SavedPage[]>("pages", [], rows<SavedPage>);
export const startPage = saved<string>("start_page", "", (value) => (typeof value === "string" ? value : null));
export const runDays = saved<RunDay[]>("run_days", [], rows<RunDay>);
/** Kept for this run only, so a forgotten password never outlives a restart. */
export const lockDigest = signal("");
export const options = saved<MenuOptions>("options", OPTION_DEFAULTS, (value) =>
  value && typeof value === "object" ? { ...OPTION_DEFAULTS, ...(value as Partial<MenuOptions>) } : null,
);

const strings = (value: unknown) => (Array.isArray(value) && value.every((item) => typeof item === "string") ? (value as string[]) : null);
/** Ticks of 画线工具箱: these tools have an icon on the main toolbar. */
export const drawTools = saved<string[]>("draw_tools", ["射线", "水平线"], strings);
/** Drawings that cannot be moved. */
export const lockedDrawings = saved<number[]>("locked_drawings", [], rows<number>);
/** Toolbar buttons the user hid or added in the `…` menu; empty keeps the default set. */
export const toolbarButtons = saved<string[]>("toolbar_buttons", [], strings);

/** Parameters the user gave a formula in 指标参数修改, by formula. */
export const indicatorParams = saved<Record<string, { name: string; min: number; max: number; default: number }[]>>("indicator_params", {}, (value) =>
  value && typeof value === "object" && !Array.isArray(value) ? (value as Record<string, { name: string; min: number; max: number; default: number }[]>) : null,
);
/** MA组合的算法. */
export const maAlgorithm = saved<string>("ma_algorithm", "算数平均MA", (value) => (typeof value === "string" ? value : null));

/** Interface language, chosen under 系统工具 → 语言. */
export function setLanguage(next: Language) {
  language.set(next);
  void Core.saveSetting("language", JSON.stringify(next)).catch(() => {});
}

const languageSetting = {
  async load() {
    try {
      const text = await Core.loadSetting("language");
      language.set((text ? acceptLanguage(JSON.parse(text)) : null) ?? "zh-CN");
    } catch {
      language.set("zh-CN");
    }
  },
};

export const quoteColumnLayouts = saved<Record<string, QuoteColumnLayout>>("quote_column_layouts", {}, acceptColumnLayouts);

const ALL = [quoteColumnLayouts, languageSetting, indicatorParams, maAlgorithm, alerts, alertRecords, radars, radarRecords, statusQuotes, pages, startPage, runDays, options, drawTools, lockedDrawings, toolbarButtons];

export async function loadMenuState() {
  await Promise.all(ALL.map((item) => item.load()));
}

export function nextId(list: { id: number }[]): number {
  return list.reduce((max, row) => Math.max(max, row.id), 0) + 1;
}

export type DialogName =
  | "radar" | "batch" | "alertList" | "radarList" | "statusQuotes" | "clean" | "drawings"
  | "network" | "cpu" | "servers" | "about" | "messages" | "newsHistory"
  | "options" | "backup" | "newPage" | "openPage" | "saveAs" | "startPage" | "managePages" | "lock";
export const windowId = (name: DialogName) => `quantfalcon-${name}`;
const openFlags = new Map<DialogName, ReturnType<typeof signal<boolean>>>();
/** One signal per dialog, so opening one leaves the other windows alone. */
function flag(name: DialogName) {
  let value = openFlags.get(name);
  if (!value) {
    value = signal(false);
    openFlags.set(name, value);
  }
  return value;
}
export const dialogOpen = (name: DialogName) => flag(name)();
export function openDialog(name: DialogName) {
  if (flag(name)()) Window.get(windowId(name))?.focus();
  else flag(name).set(true);
}
export function closeDialog(name: DialogName) {
  flag(name).set(false);
}

export const locked = signal(false);
