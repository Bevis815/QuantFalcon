// SPDX-License-Identifier: GPL-3.0-only
import { cleanup, effect, keymap, lifecycle, signal, untracked, View, type GestureResponderEvent, type InputRef, type ViewRef } from "nsh";
import { currentWindow } from "nsh/desktop";
import { Text } from "../ui/localized";
import { Input } from "nsh/base";
import { Core } from "quantfalcon-native";
import { openPage } from "../menus/pages";
import { locked, pages } from "../menus/state";
import { TRADE_ENTRIES } from "../trade-entries";
import {
  currentWorkspace,
  loadLocalHistory,
  rememberBrowse,
  setHistoryPeriod,
  setWorkspace,
} from "../store";
import { klineChartPage, PERIOD_CODE_PERIODS } from "./kline-chart-state";
import { formulaCommonIndexes, libraryEntry, replaceChartStudy } from "./kline-studies";
import { currentQuoteTitle, showBottomTab, showHyperliquidContract } from "./quote-workbench";

export const WIZARD_MAX_RESULTS = 20;
export const WIZARD_VISIBLE_ROWS = 11;
const ROW_H = 25;
const LIST_H = WIZARD_VISIBLE_ROWS * ROW_H;
const MAX_QUERY = 16;
const HINTS = ["股票", "期货合约", "快捷功能", "切换指标", "调入页面", "资讯检索"];

export const wizardOpen = signal(false);
export const wizardQuery = signal("");
export const wizardPick = signal(0);
export const wizardTop = signal(0);

export type WizardItem = {
  code: string;
  name: string;
  market: string;
  /** Catalog symbol used to open the chart; empty for commands. */
  symbol: string;
  isMain: boolean;
  /** Bottom list a 我的合约 command switches to. */
  tab?: string;
  /** Period to show, indicator to load, or saved page to open. */
  period?: string;
  study?: string;
  page?: string;
  hyperliquid?: string;
};

export const WIZARD_COMMANDS: { code: string; name: string; tab: string }[] = [
  { code: "zx", name: "自选", tab: "自选" },
  ...(TRADE_ENTRIES ? [{ code: "cclb", name: "持仓列表", tab: "持仓列表" }] : []),
  { code: "yjhy", name: "预警合约", tab: "预警合约" },
  { code: "zlhy", name: "主力合约", tab: "主力合约" },
  { code: "qqzlhy", name: "期权主力合约", tab: "期权主力合约" },
  { code: "lljl", name: "浏览记录", tab: "浏览记录" },
];

let cachedQuery = "";
let cachedList: WizardItem[] = [];

function commandItem(command: { code: string; name: string; tab: string }): WizardItem {
  return { code: command.code, name: command.name, market: "我的合约", symbol: "", isMain: false, tab: command.tab };
}

function otherItem(code: string, name: string, market: string, target: Partial<WizardItem>): WizardItem {
  return { code, name, market, symbol: "", isMain: false, ...target };
}

/** Indicators whose name starts with the query. The chart they go on has to be open. */
function studyItems(query: string): WizardItem[] {
  if (currentWorkspace() !== "kline") return [];
  const names = new Set(formulaCommonIndexes().flatMap((row) => row.names));
  return [...names]
    .filter((name) => name.toLowerCase().startsWith(query) && libraryEntry(name) && !libraryEntry(name)?.encrypted)
    .map((name) => otherItem(name, name, "切换指标", { study: name }));
}

function buildCandidates(query: string): WizardItem[] {
  if (!query) return [];
  const contracts: WizardItem[] = Core.searchContracts(query, WIZARD_MAX_RESULTS).map((row) => ({
    code: row.code,
    name: row.name,
    market: row.market,
    symbol: row.symbol,
    isMain: row.isMainContract,
  }));
  if (/^[0-9]+$/.test(query)) {
    const period = currentWorkspace() === "kline" ? PERIOD_CODE_PERIODS[query] : undefined;
    return [...(period ? [otherItem(query, period === "Tick" ? "TICK" : period, "周期", { period })] : []), ...contracts];
  }
  const named = pages.get().filter((page) => page.name.toLowerCase().includes(query)).map((page) => otherItem(page.name, "", "调入页面", { page: page.name }));
  const studies = studyItems(query);
  const isExact = (item: WizardItem) => item.code.toLowerCase() === query;
  const exact = WIZARD_COMMANDS.filter((command) => command.code === query || command.name === query).map(commandItem);
  const prefix = WIZARD_COMMANDS
    .filter((command) => command.code !== query && command.name !== query && (command.code.startsWith(query) || command.name.includes(query)))
    .map(commandItem);
  // Command prefixes slot in after the exact code matches, as 预警合约 does after YJ.
  let exactCount = 0;
  while (exactCount < contracts.length && isExact(contracts[exactCount])) exactCount++;
  return [
    ...exact,
    ...studies.filter(isExact),
    ...contracts.slice(0, exactCount),
    ...prefix,
    ...contracts.slice(exactCount),
    ...studies.filter((item) => !isExact(item)),
    ...named,
  ];
}

type HyperContract = { symbol: string; name: string; marketType?: string };
const hyperCatalog = signal<HyperContract[]>([]);
let hyperLoading = false;

function onHyperliquid(): boolean {
  return currentWorkspace() === "quotes" && currentQuoteTitle() === "Hyperliquid";
}

async function loadHyperCatalog() {
  if (hyperLoading) return;
  hyperLoading = true;
  try {
    for (let attempt = 0; attempt < 20 && wizardOpen(); attempt++) {
      const result = JSON.parse(await Core.hyperliquid("catalog", JSON.stringify({ discover: true })));
      const rows: HyperContract[] = Array.isArray(result?.rows) ? result.rows : [];
      const previous = hyperCatalog();
      if (previous.length !== rows.length || previous.some((row, i) => row.symbol !== rows[i].symbol || row.name !== rows[i].name)) {
        const selectedIndex = wizardPick();
        const selected = selectedIndex > 0 ? wizardCandidates()[selectedIndex] : undefined;
        hyperCatalog.set(rows);
        cachedQuery = "";
        if (selected) {
          const next = wizardCandidates().findIndex((item) =>
            item.code === selected.code && item.market === selected.market &&
            item.symbol === selected.symbol && item.hyperliquid === selected.hyperliquid &&
            item.name === selected.name);
          wizardPick.set(next >= 0 ? next : 0);
          keepPickVisible(next >= 0 ? next : 0);
        }
      }
      if (result?.initialized && !result?.marketsPending) break;
      await new Promise((resolve) => setTimeout(resolve, 500));
    }
  } catch {
    // Existing markets remain searchable if Hyperliquid is unavailable.
  } finally {
    hyperLoading = false;
  }
}

function hyperCandidates(query: string): WizardItem[] {
  if (!query) return [];
  const marketQuery = query === "hl" || (query.length >= 3 && "hyperliquid".startsWith(query));
  return hyperCatalog()
    .flatMap((contract) => {
      const code = contract.symbol.toLowerCase();
      const name = contract.name.toLowerCase();
      const pos = code.indexOf(query);
      let tier = -1;
      if (code === query) tier = 0;
      else if (pos === 0) tier = 1;
      else if (pos > 0) tier = 2;
      else if (name.includes(query)) tier = 3;
      else if (marketQuery) tier = 4;
      if (tier < 0) return [];
      const item: WizardItem = {
        code: contract.symbol,
        name: contract.marketType === "spot" ? `${contract.name} 现货`
          : contract.marketType === "hip3" ? `${contract.name} HIP-3`
          : contract.name && contract.name !== contract.symbol ? contract.name : `${contract.symbol} 永续`,
        market: "Hyperliquid",
        symbol: "",
        isMain: false,
        hyperliquid: contract.symbol,
      };
      return [{ item, tier }];
    })
    .sort((a, b) => a.tier - b.tier || a.item.code.length - b.item.code.length || a.item.code.localeCompare(b.item.code))
    .slice(0, WIZARD_MAX_RESULTS)
    .map((match) => match.item);
}

function mergeHyperCandidates(base: WizardItem[], query: string, preferHyper: boolean): WizardItem[] {
  const hyper = hyperCandidates(query);
  if (!hyper.length) return base;
  if (preferHyper) return [...hyper, ...base];

  // Keep Hyperliquid matches visible even when existing markets fill the result list.
  const exact = hyper.filter((item) => item.code.toLowerCase() === query);
  const rest = hyper.slice(exact.length);
  let at = 0;
  while (at < base.length) {
    const item = base[at];
    if (item.tab && (item.code === query || item.name === query)) at++;
    else if (item.period) at++;
    else if (item.code.toLowerCase() === query) at++;
    else break;
  }
  const shown = [...exact, ...rest.slice(0, Math.max(0, 3 - exact.length))];
  return [...base.slice(0, at), ...shown, ...base.slice(at), ...hyper.slice(shown.length)];
}

/** Matches for the typed query, cached per query and page. */
export function wizardCandidates(): WizardItem[] {
  const query = wizardQuery().trim().toLowerCase();
  const preferHyper = onHyperliquid();
  hyperCatalog();
  const key = `${currentWorkspace()}|${preferHyper}|${query}`;
  if (key === cachedQuery) return cachedList;
  cachedQuery = key;
  let base: WizardItem[] = [];
  try {
    base = buildCandidates(query);
  } catch {
    base = [];
  }
  cachedList = mergeHyperCandidates(base, query, preferHyper);
  return cachedList;
}

let queryInput: InputRef | null = null;
let inputFocused = false;
/** The input method is composing: the arrows, Enter and Escape are its own. */
const composing = signal(false);
let session = 0;
let insidePointer = false;
let insidePresses = 0;

export function wizardClose() {
  session++;
  insidePointer = false;
  wizardOpen.set(false);
  inputFocused = false;
  composing.set(false);
  cachedQuery = "";
  wizardQuery.set("");
  wizardPick.set(0);
  wizardTop.set(0);
}

function setWizardQuery(text: string) {
  wizardQuery.set(text.slice(0, MAX_QUERY));
  wizardPick.set(0);
  wizardTop.set(0);
}

/** A letter or digit key outside the input: opens the popup and starts the query with it. */
export function wizardType(ch: string) {
  if (locked() || inputFocused) return;
  const next = (wizardOpen() ? wizardQuery() : "") + ch.toLowerCase();
  const opening = !wizardOpen();
  if (opening) session++;
  wizardOpen.set(true);
  setWizardQuery(next);
  if (opening) void loadHyperCatalog();
}

/** The letters typed before the input had the focus went past the input method. While it takes Chinese they are
 *  typed again; its state can be read only once a text input has the focus. */
function focusedInput() {
  inputFocused = true;
  const typed = wizardQuery();
  queryInput?.setSelection(typed.length, typed.length);
  if (!/^[a-z]+$/.test(typed)) return;
  setTimeout(() => {
    if (!inputFocused || composing() || wizardQuery() !== typed || !Core.imeComposes()) return;
    setWizardQuery("");
    setTimeout(() => {
      for (const letter of typed) Core.retypeLetter(letter);
    }, 0);
  }, 0);
}

function keepPickVisible(pick: number) {
  if (pick < wizardTop()) wizardTop.set(pick);
  else if (pick >= wizardTop() + WIZARD_VISIBLE_ROWS) wizardTop.set(pick - WIZARD_VISIBLE_ROWS + 1);
}

export function wizardMove(delta: number) {
  const list = wizardCandidates();
  if (!list.length) return;
  const pick = Math.min(list.length - 1, Math.max(0, wizardPick() + delta));
  wizardPick.set(pick);
  keepPickVisible(pick);
}

export function wizardPage(direction: -1 | 1) {
  const list = wizardCandidates();
  if (!list.length) return;
  const pick = Math.min(list.length - 1, Math.max(0, wizardPick() + direction * WIZARD_VISIBLE_ROWS));
  wizardPick.set(pick);
  keepPickVisible(pick);
}

export function wizardWheel(deltaY: number) {
  if (deltaY === 0) return;
  const list = wizardCandidates();
  const maxTop = Math.max(0, list.length - WIZARD_VISIBLE_ROWS);
  const rows = Math.max(1, Math.round(Math.abs(deltaY) / 50));
  const top = Math.min(maxTop, Math.max(0, wizardTop() + (deltaY < 0 ? rows : -rows)));
  wizardTop.set(top);
  const pick = wizardPick();
  if (pick < top) wizardPick.set(top);
  else if (pick >= top + WIZARD_VISIBLE_ROWS) wizardPick.set(top + WIZARD_VISIBLE_ROWS - 1);
}

function applyPeriod(period: string) {
  setHistoryPeriod(period);
  klineChartPage.set("K线图");
  void loadLocalHistory();
}

function openWizardSymbol(symbol: string) {
  rememberBrowse(symbol);
  klineChartPage.set("K线图");
  if (currentWorkspace() === "kline") {
    void loadLocalHistory(symbol);
    return;
  }
  setWorkspace("kline");
  setHistoryPeriod("日线");
  void loadLocalHistory(symbol);
}

/** Enter: opens what is highlighted, a contract, a list, a period, an indicator or a saved page. */
export function wizardAccept() {
  if (!wizardOpen()) return;
  const list = wizardCandidates();
  const item = list[wizardPick()] ?? list[0];
  wizardClose();
  if (!item) return;
  if (item.hyperliquid) {
    showHyperliquidContract(item.hyperliquid, hyperCatalog().find((c) => c.symbol === item.hyperliquid)?.name ?? item.hyperliquid);
    return;
  }
  if (item.tab) {
    showBottomTab(item.tab);
    return;
  }
  if (item.page) openPage(item.page);
  else if (item.period) applyPeriod(item.period);
  else if (item.study) void replaceChartStudy(item.study, libraryEntry(item.study)?.property === 1 ? "main" : 0);
  else if (item.symbol) openWizardSymbol(item.symbol);
}

function wizardBindings(): Record<string, () => void> {
  const bindings: Record<string, () => void> = {};
  for (const ch of "abcdefghijklmnopqrstuvwxyz0123456789") bindings[ch] = () => wizardType(ch);
  return bindings;
}

/** Keys of the open popup, taken before the query input. */
const OPEN_KEYS: Record<string, () => void> = {
  enter: wizardAccept,
  escape: wizardClose,
  up: () => wizardMove(-1),
  down: () => wizardMove(1),
  pageup: () => wizardPage(-1),
  pagedown: () => wizardPage(1),
};

function WizardRow(props: { item: WizardItem; index: number }) {
  const selected = () => wizardPick() === props.index;
  return (
    <View
      class={selected() ? "flex-row items-center bg-[#b9d1eb]" : "flex-row items-center bg-white hover:bg-[#e5f1fb] active:bg-[#b9d1eb]"}
      style={{ height: ROW_H }}
      accessibilityLabel={`键盘精灵项 ${props.item.code} ${props.item.name}`}
      focusable={false}
      onPress={() => {
        wizardPick.set(props.index);
        wizardAccept();
      }}
    >
      <View class="overflow-hidden" style={{ width: 96, paddingLeft: 3 }}>
        <Text class="text-[11px] text-black" style={{ numberOfLines: 1 }}>
          {props.item.code}
        </Text>
      </View>
      <View class="flex-row items-start overflow-hidden" style={{ width: 104 }}>
        <Text class="text-[11px] text-[#5a5a5a]" style={{ numberOfLines: 1 }}>
          {props.item.name}
        </Text>
        {props.item.isMain ? (
          <Text class="text-[8px] text-[#5a5a5a]" style={{ numberOfLines: 1, marginTop: 1 }}>
            M
          </Text>
        ) : null}
      </View>
      <View class="min-w-0 flex-1 overflow-hidden">
        <Text class="text-[11px] text-[#5a5a5a]" style={{ numberOfLines: 1 }}>
          {props.item.market}
        </Text>
      </View>
    </View>
  );
}

let popupView: ViewRef | null = null;

/** A press anywhere in the main window: outside the popup it hides the popup. */
export function wizardWindowPress(event?: GestureResponderEvent) {
  if (!wizardOpen()) return;
  const current = session;
  if (event && popupView) {
    const x = event.pageX;
    const y = event.pageY;
    void popupView.measure().then((measured) => {
      if (current !== session || !wizardOpen() || !measured) return;
      const left = measured.pagePosition.x;
      const top = measured.pagePosition.y;
      const inside = x >= left && x <= left + measured.bounds.size.width && y >= top && y <= top + measured.bounds.size.height;
      if (!inside) wizardClose();
      else {
        insidePresses++;
        if (!inputFocused && !insidePointer) queryInput?.focus();
      }
    });
    return;
  }
  insidePointer = false;
  setTimeout(() => {
    if (current === session && wizardOpen() && !insidePointer) wizardClose();
  }, 0);
}

function releaseInsidePointer() {
  if (!insidePointer) return;
  const current = session;
  // Let the row's press select its item before the popup goes away.
  setTimeout(() => {
    if (current !== session) return;
    insidePointer = false;
    if (!wizardOpen() || inputFocused) return;
    queryInput?.focus();
    setTimeout(() => {
      if (current === session && wizardOpen() && !inputFocused && !insidePointer) wizardClose();
    }, 250);
  }, 0);
}

/** The 键盘精灵 popup: blue title bar, white query box and the match list. */
export function KeyboardWizard() {
  const win = currentWindow();
  const hide = () => {
    if (wizardOpen()) wizardClose();
  };
  cleanup(win.on("focusChange", ({ focused }) => {
    if (!focused) hide();
  }));
  let previousLifecycle = untracked(lifecycle);
  effect(() => {
    const state = lifecycle();
    if (previousLifecycle === "active" && state !== "active") untracked(hide);
    previousLifecycle = state;
  });
  keymap.bind(wizardBindings(), { when: "notEditing", overFocused: true });
  effect(() => {
    if (!wizardOpen() || composing()) return;
    return keymap.bind(OPEN_KEYS, { when: "always", overFocused: true, repeat: true });
  });
  const trackH = LIST_H;
  const thumbHeight = () => {
    const total = wizardCandidates().length;
    if (total <= WIZARD_VISIBLE_ROWS) return trackH;
    return Math.max(20, Math.round((trackH * WIZARD_VISIBLE_ROWS) / total));
  };
  const thumbTop = () => {
    const total = wizardCandidates().length;
    if (total <= WIZARD_VISIBLE_ROWS) return 0;
    const maxTop = total - WIZARD_VISIBLE_ROWS;
    return Math.round(((trackH - thumbHeight()) * wizardTop()) / maxTop);
  };
  const list = () => wizardCandidates();
  const visible = () => list().slice(wizardTop(), wizardTop() + WIZARD_VISIBLE_ROWS);
  return (
    <View
      class="absolute z-50"
      style={{ right: 3, bottom: currentWorkspace() === "kline" ? 3 : 22 }}
    >
      {wizardOpen() ? (
        <View
          class="border border-[#646464] bg-[#ededed]"
          style={{ width: 300 }}
          accessibilityLabel="键盘精灵"
          ref={(view: ViewRef | null) => { popupView = view; }}
          onTouchStartCapture={() => { insidePointer = true; insidePresses++; }}
          onTouchEndCapture={() => releaseInsidePointer()}
          onTouchCancelCapture={() => releaseInsidePointer()}
        >
          <View class="flex-row items-center justify-between bg-[#307dc1]" style={{ height: 27, paddingLeft: 8, paddingRight: 4 }}>
            <Text class="text-[12px] text-white">键盘精灵</Text>
            <View
              class="items-center justify-center"
              style={{ width: 20, height: 20 }}
              accessibilityLabel="关闭键盘精灵"
              focusable={false}
              onPress={() => wizardClose()}
            >
              <Text class="text-[13px] text-white">✕</Text>
            </View>
          </View>
          <View style={{ paddingLeft: 4, paddingRight: 4, paddingTop: 4, paddingBottom: 4 }}>
            <Input
              ref={(input: InputRef | null) => {
                queryInput = input;
              }}
              autoFocus
              class="border border-[#646464] bg-white px-[3px] text-[12px] text-black"
              style={{ height: 25 }}
              accessibilityLabel="键盘精灵输入"
              value={wizardQuery()}
              maxLength={MAX_QUERY}
              autoCorrect={false}
              onChange={({ value }) => setWizardQuery(value)}
              onFocus={focusedInput}
              onBlur={() => {
                inputFocused = false;
                const current = session;
                const before = insidePresses;
                // On Windows the input can lose focus before the press inside the popup is reported.
                setTimeout(() => {
                  if (current !== session || !wizardOpen() || inputFocused || insidePointer) return;
                  if (insidePresses !== before) {
                    queryInput?.focus();
                    return;
                  }
                  wizardClose();
                }, 200);
              }}
              onCompositionChange={(event) => composing.set(event.composing)}
            />
            <View class="flex-row" style={{ marginTop: 4, height: LIST_H, backgroundColor: "#ffffff" }} onWheel={(event) => wizardWheel(event.delta.y)}>
              <View class="min-w-0 flex-1" accessibilityLabel="键盘精灵列表">
                {wizardQuery() ? null : HINTS.map((hint) => (
                  <View class="justify-center" style={{ height: ROW_H, paddingLeft: 3 }}>
                    <Text class="text-[11px] text-[#8a8a8a]">{hint}</Text>
                  </View>
                ))}
                {visible().map((item, index) => (
                  <WizardRow item={item} index={wizardTop() + index} />
                ))}
              </View>
              <View class="relative" style={{ width: 8, height: LIST_H, backgroundColor: "#ffffff" }}>
                {list().length > WIZARD_VISIBLE_ROWS ? (
                  <View
                    class="absolute"
                    style={{ top: thumbTop(), height: thumbHeight(), left: 1, width: 6, backgroundColor: "#cdcdcd" }}
                  />
                ) : null}
              </View>
            </View>
          </View>
        </View>
      ) : null}
    </View>
  );
}
