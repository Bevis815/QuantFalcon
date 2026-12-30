// SPDX-License-Identifier: GPL-3.0-only
import { cleanup, computed, effect, Scroll, signal, untracked, View, type GestureResponderEvent, type ScrollRef } from "nsh";
import { Scrollbar } from "nsh/base";
import { Core } from "quantfalcon-native";
import { Text } from "../ui/localized";
import { Button } from "../ui/button";
import { Input } from "../ui/input";
import { compact, fmt, HyperChart, price, tone, utc, type HL, type HyperChartMenu } from "./hyperliquid-chart";
import { Menu } from "nsh/desktop";
import { registerHyperliquidContractHandler, takeHyperliquidContract } from "./hyperliquid-navigation";
import { HyperFundingPage } from "./hyperliquid-funding";
import { PageHeader } from "./hyperliquid-info-kit";
import { HyperMarketInfo } from "./hyperliquid-market-info";
import { HyperOpenInterestPage } from "./hyperliquid-open-interest";
import { hyperChartController, hyperDrawingSymbol, hyperRange, hyperToolbar, type HyperToolbarController } from "./hyperliquid-toolbar";
import { setDrawTool, setHyperDrawingTarget } from "../store";
import { DrawColorDialog, DrawManagerDialog, DrawPropsDialog, DrawToolbox, SymbolPicker, symbolPickerOpen } from "./kline-drawbar";
import { klineChartToolsOpen, klineDrawColorDialogOpen, klineDrawManagerOpen, klineDrawPropsId } from "./kline-chart-state";
import { clampColumnWidth } from "./quote-columns";
import { compactChinese, tr, translateMenuItems } from "../i18n";

type Mode = "perp" | "hip3" | "spot" | "watch" | "browse";
type Column = { key: string; title: string; width: number; kind?: "price" | "qty" | "amount" | "pct" | "signed" | "text" };
type Layout = { order: string[]; hidden: string[]; widths: Record<string, number> };
const RESIZE_HANDLE_WIDTH = 6;

const layoutWidths = (value: HL | undefined): Record<string, number> => {
  const widths: Record<string, number> = {};
  if (!value || typeof value !== "object") return widths;
  for (const [key, width] of Object.entries(value)) {
    if (typeof width === "number" && Number.isFinite(width)) widths[key] = clampColumnWidth(width);
  }
  return widths;
};

const columns: Column[] = [
  { key: "name", title: "合约名称", width: 112, kind: "text" },
  { key: "last", title: "最新价（标记价）", width: 116, kind: "price" },
  { key: "markPx", title: "标记价", width: 92, kind: "price" },
  { key: "midPx", title: "中间价", width: 92, kind: "price" },
  { key: "oraclePx", title: "预言机价", width: 92, kind: "price" },
  { key: "change", title: "24h涨跌", width: 88, kind: "price" },
  { key: "changePct", title: "24h涨幅%", width: 84, kind: "pct" },
  { key: "dayBaseVlm", title: "24h成交量", width: 100, kind: "qty" },
  { key: "dayNtlVlm", title: "24h成交额", width: 100, kind: "amount" },
  { key: "openInterest", title: "持仓量", width: 100, kind: "qty" },
  { key: "oiNotional", title: "持仓金额", width: 100, kind: "amount" },
  { key: "funding", title: "资金费率", width: 92, kind: "pct" },
  { key: "premium", title: "溢价", width: 84, kind: "pct" },
  { key: "bid", title: "买一", width: 88, kind: "price" },
  { key: "bidSize", title: "买一量", width: 84, kind: "qty" },
  { key: "ask", title: "卖一", width: 88, kind: "price" },
  { key: "askSize", title: "卖一量", width: 84, kind: "qty" },
  { key: "open", title: "UTC开盘", width: 88, kind: "price" },
  { key: "high", title: "UTC日高", width: 88, kind: "price" },
  { key: "low", title: "UTC日低", width: 88, kind: "price" },
  { key: "previousClose", title: "UTC昨收", width: 88, kind: "price" },
  { key: "weekChange", title: "本周涨幅%", width: 88, kind: "pct" },
  { key: "monthChange", title: "本月涨幅%", width: 88, kind: "pct" },
  { key: "amplitude", title: "UTC振幅", width: 80, kind: "pct" },
  { key: "trend", title: "趋势度 ADX(14)", width: 108 },
  { key: "currentOi", title: "现增仓", width: 84, kind: "signed" },
  { key: "speculation", title: "投机度", width: 72 },
  { key: "watch", title: "自选", width: 64, kind: "text" },
];
const col = (key: string): Column => columns.find((c) => c.key === key)!;
const hip3Columns: Column[] = [
  { key: "dex", title: "DEX", width: 64, kind: "text" },
  col("watch"),
  { key: "name", title: "合约简称", width: 100, kind: "text" },
  { key: "category", title: "分类", width: 90, kind: "text" },
  col("last"), col("change"), col("changePct"),
  col("dayBaseVlm"), col("dayNtlVlm"),
  col("openInterest"),
  { key: "oiNotional", title: "持仓金额（估算）", width: 116, kind: "amount" },
  col("funding"), col("markPx"), col("oraclePx"), col("midPx"), col("premium"),
  { key: "lastTrade", title: "最新成交价", width: 100, kind: "price" },
  { key: "lastTradeSize", title: "最新成交量", width: 100, kind: "qty" },
  col("bid"), col("ask"),
  col("open"), col("high"), col("low"), col("previousClose"),
  col("weekChange"), col("monthChange"),
  { key: "status", title: "状态", width: 64, kind: "text" },
];
const spotColumns: Column[] = [
  { key: "name", title: "交易对", width: 130, kind: "text" },
  col("watch"),
  { key: "base", title: "基础币", width: 80, kind: "text" },
  { key: "quote", title: "计价币", width: 70, kind: "text" },
  { key: "last", title: "最新价", width: 100, kind: "price" },
  { key: "priceSource", title: "价格来源", width: 88, kind: "text" },
  col("change"), col("changePct"),
  { key: "dayBaseVlm", title: "24h成交量（本地）", width: 160, kind: "qty" },
  col("dayNtlVlm"),
  col("bid"), col("ask"),
  { key: "spread", title: "价差", width: 80, kind: "price" },
  { key: "precision", title: "基础/计价精度", width: 100, kind: "text" },
  { key: "canonical", title: "规范交易对", width: 84, kind: "text" },
  col("midPx"),
  { key: "spotPrice", title: "现货参考价", width: 100, kind: "price" },
  { key: "exchangeDayBaseVlm", title: "24h成交量（交易所）", width: 140, kind: "qty" },
  col("open"), col("high"), col("low"), col("previousClose"),
  col("weekChange"), col("monthChange"),
];
const watchColumns: Column[] = [
  { key: "market", title: "市场", width: 72, kind: "text" },
  col("watch"),
  { key: "name", title: "名称", width: 130, kind: "text" },
  { key: "last", title: "最新价", width: 100, kind: "price" },
  { key: "priceSource", title: "价格来源", width: 88, kind: "text" },
  col("change"), col("changePct"), col("dayBaseVlm"), col("dayNtlVlm"),
  col("bid"), col("ask"),
  { key: "status", title: "状态", width: 64, kind: "text" },
];
type FilterKey = "dex" | "category" | "base" | "quote" | "canonical" | "marketType";
const emptyFilters = (): Record<FilterKey, string> => ({
  dex: "", category: "", base: "", quote: "", canonical: "", marketType: "",
});
const categoryNames: Record<string, string> = {
  stocks: "股票", stock: "股票", indices: "指数", commodities: "商品",
  fx: "外汇", FX: "外汇", preipo: "Pre-IPO", crypto: "加密货币", rates: "利率",
};
const categoryLabel = (v: string) => categoryNames[v] ? `${categoryNames[v]} (${v})` : v;
const marketOf = (symbol: string): "perp" | "hip3" | "spot" =>
  symbol.includes(":") ? "hip3" : symbol.startsWith("@") || symbol.includes("/") ? "spot" : "perp";

const statColumns = new Set(["open", "high", "low", "previousClose", "weekChange", "monthChange", "amplitude", "trend"]);
const intervals = ["timeshare", "1m", "3m", "5m", "10m", "15m", "30m", "1h", "2h", "3h", "4h", "8h", "12h", "1d", "3d", "1w", "1M"];
const defaultOrder = () => columns.flatMap((c) => c.key === "watch" ? [] : c.key === "name" ? ["name", "watch"] : [c.key]);
const ROW = 26;
let sequence = 0;

function cell(row: HL, c: Column): string {
  const v = row[c.key];
  if (c.key === "watch") return v ? "★" : "☆";
  if (c.key === "market") return row.marketType === "hip3" ? "HIP-3" : row.marketType === "spot" ? "现货" : "永续合约";
  if (c.key === "status") return row.isDelisted ? "已下架" : "正常";
  if (c.key === "priceSource" && !row.marketType) return "标记价";
  if (c.key === "category" && typeof v === "string") return categoryNames[v] ?? v;
  if (c.key === "dayBaseVlm" && row.marketType === "spot" && !row.volumeComplete) {
    if (v == null) return "--（不完整）";
    return `${fmt(v, Math.min(8, Number(row.szDecimals ?? 4)))}（不完整）`;
  }
  if (v === null || v === undefined) return row.marketType ? "—" : "--";
  switch (c.kind) {
    case "text": return String(v);
    case "price": return price(v);
    case "qty": return fmt(v, Math.min(8, Number(row.szDecimals ?? 4)));
    case "amount": return compact(v);
    case "pct": return fmt(v, c.key === "funding" || c.key === "premium" ? 4 : 2, "%");
    case "signed": return fmt(v, Math.min(8, Number(row.szDecimals ?? 4)));
    default: return fmt(v, 2);
  }
}

function Metric(props: { label: string; value: string; color?: string }) {
  return (
    <View class="flex-row items-center gap-1">
      <Text class="text-xs text-muted-foreground">{props.label}</Text>
      <Text raw class={`text-xs ${props.color ?? "text-foreground"}`}>{tr(props.value)}</Text>
    </View>
  );
}

export function HyperliquidWorkbench(props: { onDetailChange?: (open: boolean) => void }) {
  const owner = `hyperliquid-${Date.now()}-${++sequence}`;
  const initialContract = takeHyperliquidContract();
  const mode = signal<Mode>(initialContract ? marketOf(initialContract.symbol) : "perp");
  const filters = signal<Record<FilterKey, string>>(emptyFilters());
  const watchOnly = signal(false);
  const filterOpen = signal<FilterKey | "">("");
  const filterSearch = signal("");
  const marketLayouts = signal<Record<string, Layout>>({});
  const bookDepth = signal(5);
  const selected = signal(initialContract?.symbol ?? "");
  const highlighted = signal(initialContract?.symbol ?? "");
  const interval = signal("15m");
  const sort = signal("");
  const descending = signal(false);
  const data = signal<HL | null>(null);
  const error = signal("");
  const layout = signal<Layout>({
    order: defaultOrder(),
    hidden: ["markPx", "midPx", "oraclePx"],
    widths: {},
  });
  const resizePreview = signal<{ key: string; width: number } | null>(null);
  const resizing = signal("");
  const scrollY = signal(0);
  const height = signal(600);
  const lowerTab = signal("逐笔成交");
  const displayName = signal(initialContract && initialContract.name !== initialContract.symbol ? initialContract.name : "");
  let disposed = false;
  let navigationSymbols: string[] = [];
  let pending = false;
  let again = false;
  let layoutLoaded = false;
  let headerGesture: { key: string; startX: number; width: number; moved: boolean } | null = null;
  let suppressHeaderPress = false;
  let chain: Promise<unknown> = Promise.resolve();
  let vertical: ScrollRef | undefined;
  let horizontal: ScrollRef | undefined;

  const call = (action: string, payload: HL = {}): Promise<any> => {
    const result = chain.then(async () => {
      const raw = await Core.hyperliquid(action, JSON.stringify(payload));
      return JSON.parse(raw);
    });
    chain = result.catch(() => {});
    return result;
  };

  const layoutGroup = () => mode() === "browse" ? "watch" : mode();
  const currentLayout = () => {
    const group = layoutGroup();
    if (group === "perp") return layout();
    const saved = marketLayouts()[group];
    if (saved) return saved;
    const defs = group === "hip3" ? hip3Columns : group === "spot" ? spotColumns : watchColumns;
    return {
      order: defs.map((c) => c.key),
      hidden: group === "watch" ? [] : ["open", "high", "low", "previousClose", "weekChange", "monthChange"],
      widths: {},
    };
  };
  const arranged = computed(() => {
    const group = layoutGroup();
    const defs = group === "hip3" ? hip3Columns : group === "spot" ? spotColumns : group === "watch" ? watchColumns : columns;
    const map = new Map(defs.map((c) => [c.key, c]));
    const out: Column[] = [];
    for (const key of currentLayout().order) {
      const c = map.get(key);
      if (c) { out.push(c); map.delete(key); }
    }
    out.push(...map.values());
    return out;
  });
  const visibleColumns = computed(() => {
    const preview = resizePreview();
    const widths = currentLayout().widths ?? {};
    return arranged()
      .filter((c) => c.key === "name" || !currentLayout().hidden.includes(c.key))
      .map((c) => {
        if (preview?.key === c.key) return { ...c, width: preview.width };
        const custom = widths[c.key];
        const width = custom === undefined ? c.width : custom;
        if (custom !== undefined || compactChinese()) return { ...c, width };
        const title = tr(c.title);
        return { ...c, width: Math.max(width, Math.ceil(title.length * 7.2) + 16) };
      });
  });
  const width = computed(() => visibleColumns().reduce((n, c) => n + c.width, 0));
  const resizeGuideX = computed(() => {
    const key = resizing();
    if (!key) return 0;
    let x = 0;
    for (const column of visibleColumns()) {
      x += column.width;
      if (column.key === key) return x;
    }
    return 0;
  });
  const visibleStatColumns = computed(() => visibleColumns().some((c) => statColumns.has(c.key)));
  const rows = computed<HL[]>(() => data()?.rows ?? []);
  const first = computed(() => Math.max(0, Math.min(Math.floor(scrollY() / ROW), Math.max(0, rows().length - 1))));
  const visibleCount = computed(() => Math.max(1, Math.ceil(height() / ROW)));
  const visibleRows = computed(() => rows().slice(first(), first() + visibleCount()));
  const detail = computed<HL | null>(() => {
    const d = data()?.detail;
    return d && d.instrument?.symbol === selected() && d.interval === interval() ? d : null;
  });

  const poll = async () => {
    if (disposed) return;
    if (headerGesture) { again = true; return; }
    if (pending) { again = true; return; }
    pending = true;
    try {
      const request = {
        owner,
        mode: mode(),
        detail: selected(),
        interval: interval(),
        search: "",
        ...filters(),
        watchOnly: watchOnly(),
        sort: sort(),
        descending: descending(),
        minChangePct: "",
        maxChangePct: "",
        visible: selected() ? [] : visibleRows().map((r) => r.symbol),
        stats: visibleStatColumns(),
      };
      const result = await call("view", request);
      if (disposed) return;
      if (request.mode !== mode() || request.detail !== selected() || request.interval !== interval()) {
        again = true;
        return;
      }
      if (!layoutLoaded) {
        layoutLoaded = true;
        if (result.columns && Array.isArray(result.columns.order) && Array.isArray(result.columns.hidden)) {
          layout.set({
            order: result.columns.order,
            hidden: result.columns.hidden,
            widths: layoutWidths(result.columns.widths),
          });
        }
        const saved: Record<string, Layout> = {};
        for (const group of ["hip3", "spot", "watch"]) {
          const value = result.marketColumns?.[group];
          if (value && Array.isArray(value.order) && Array.isArray(value.hidden)) {
            saved[group] = { order: value.order, hidden: value.hidden, widths: layoutWidths(value.widths) };
          }
        }
        marketLayouts.set(saved);
      }
      if (!request.detail && Array.isArray(result.rows)) {
        navigationSymbols = result.rows.map((r: HL) => String(r.symbol));
      }
      const before = visibleRows().map((r) => r.symbol).join(",");
      const previous = untracked(data)?.detail;
      const incoming = result.detail;
      if (previous && incoming && previous.instrument?.symbol === incoming.instrument?.symbol && previous.interval === incoming.interval) {
        // Keep unchanged series stable so live quote updates do not rebuild the chart.
        const candleFields = ["t", "T", "o", "h", "l", "c", "v", "n", "closed"];
        if (Array.isArray(previous.candles) && Array.isArray(incoming.candles)) {
          const old: HL[] = previous.candles;
          const next: HL[] = incoming.candles;
          let offset = 0;
          if (old.length && next.length && old[0].t !== next[0].t) {
            offset = next.findIndex((c) => c.t === old[0].t);
          }
          let identical = old.length === next.length && offset === 0;
          for (let i = 0; i < next.length; i++) {
            const prev = offset >= 0 ? old[i - offset] : undefined;
            let same = !!prev;
            if (prev) {
              for (const field of candleFields) {
                if (prev[field] !== next[i][field]) { same = false; break; }
              }
            }
            if (same) next[i] = prev!;
            else identical = false;
          }
          if (identical) incoming.candles = old;
        }
        if (Array.isArray(previous.oiHistory) && Array.isArray(incoming.oiHistory)) {
          const old: HL[] = previous.oiHistory;
          const next: HL[] = incoming.oiHistory;
          if (old.length === next.length && old.every((o, i) =>
            o.time === next[i].time && o.openInterest === next[i].openInterest && o.markPx === next[i].markPx)) {
            incoming.oiHistory = old;
          }
        }
      }
      data.set(result);
      error.set("");
      const after = visibleRows().map((r) => r.symbol).join(",");
      if (!selected() && before === "" && after !== "") again = true;
    } catch (e) {
      if (!disposed) error.set(String(e));
    } finally {
      pending = false;
      if (again && !disposed) {
        again = false;
        setTimeout(() => void poll(), 30);
      }
    }
  };

  const act = async (action: string, payload: HL = {}) => {
    try {
      await call(action, payload);
      error.set("");
      void poll();
    } catch (e) {
      error.set(String(e));
    }
  };

  effect(() => {
    const timer = setInterval(() => void poll(), 700);
    untracked(() => void poll());
    return () => {
      disposed = true;
      unregisterContractHandler();
      props.onDetailChange?.(false);
      clearInterval(timer);
      void call("release", { owner }).catch(() => {});
    };
  });

  effect(() => {
    mode(); selected(); interval(); filters(); watchOnly(); sort(); descending(); scrollY(); height(); visibleStatColumns();
    untracked(() => void poll());
  });

  const resetScroll = () => {
    scrollY.set(0);
    vertical?.scrollTo({ y: 0, animated: false });
  };
  const syncDrawings = () => {
    setHyperDrawingTarget(selected() ? hyperDrawingSymbol(selected()) : null);
  };
  const changeMode = (next: Mode) => {
    selected.set("");
    syncDrawings();
    props.onDetailChange?.(false);
    if (mode() !== next) {
      filters.set(emptyFilters());
      watchOnly.set(false);
      filterOpen.set("");
      sort.set("");
      descending.set(false);
      if (data()) data.set({ ...data()!, rows: [] });
      horizontal?.scrollTo({ x: 0, animated: false });
    }
    mode.set(next);
    resetScroll();
  };
  const pressRow = (symbol: string, clickCount?: number) => {
    if (clickCount === 2 && highlighted() === symbol) {
      open(symbol);
      return;
    }
    highlighted.set(symbol);
  };
  const open = (symbol: string) => {
    // An open information page follows the contract; spot pairs have no funding or open interest.
    const keepPage = selected() !== "" && (lowerTab() === "合约资料"
      || marketOf(symbol) !== "spot" && (lowerTab() === "资金费率" || lowerTab() === "持仓量"));
    selected.set(symbol);
    syncDrawings();
    hyperRange.set(false);
    props.onDetailChange?.(true);
    displayName.set(data()?.displayNames?.[symbol] ?? "");
    if (!keepPage) lowerTab.set("逐笔成交");
  };
  const backToList = () => {
    selected.set("");
    syncDrawings();
    hyperRange.set(false);
    props.onDetailChange?.(false);
  };
  const toolbarController: HyperToolbarController = {
    symbol: () => selected(),
    interval: () => interval(),
    range: () => hyperRange(),
    setInterval: (next) => {
      if (next !== interval()) {
        setDrawTool("选择");
        hyperRange.set(false);
      }
      interval.set(next);
      if (next !== "timeshare") lastCandleInterval = next;
      lowerTab.set("逐笔成交");
    },
    back: backToList,
    step: (delta) => {
      const current = selected();
      const moveTo = (list: string[]) => {
        if (disposed || selected() !== current || !list.length) return;
        const index = list.indexOf(current);
        const next = index < 0 ? (delta > 0 ? 0 : list.length - 1) : (index + delta + list.length) % list.length;
        if (list[next] !== current) {
          open(list[next]);
          highlighted.set(list[next]);
        }
      };
      if (navigationSymbols.includes(current)) {
        moveTo(navigationSymbols);
      } else {
        void Core.hyperliquid("catalog", "{}").then((raw) => {
          const result = JSON.parse(raw);
          moveTo((result.rows ?? []).map((r: HL) => String(r.symbol)));
        }).catch((e) => error.set(String(e)));
      }
    },
    chart: (action) => {
      if (interval() === "timeshare") return;
      const current = hyperChartController();
      lowerTab.set("逐笔成交");
      if (current) {
        current.run(action);
        return;
      }
      let attempts = 0;
      const symbol = selected();
      const retry = () => {
        if (disposed || selected() !== symbol || lowerTab() !== "逐笔成交") return;
        const mounted = hyperChartController();
        if (mounted) mounted.run(action);
        else if (++attempts < 20) setTimeout(retry, 25);
      };
      setTimeout(retry, 25);
    },
  };
  // Register after mounting so the toolbar follows this view without writing during rendering.
  queueMicrotask(() => {
    if (disposed) return;
    hyperToolbar.set(toolbarController);
    syncDrawings();
  });
  cleanup(() => {
    if (hyperToolbar() === toolbarController) {
      hyperToolbar.set(null);
      setHyperDrawingTarget(null);
      hyperRange.set(false);
      klineChartToolsOpen.set(false);
      klineDrawColorDialogOpen.set(false);
      klineDrawManagerOpen.set(false);
      klineDrawPropsId.set(null);
      symbolPickerOpen.set(false);
    }
  });
  const unregisterContractHandler = registerHyperliquidContractHandler((request) => {
    const target = marketOf(request.symbol);
    if (mode() !== target && mode() !== "watch" && mode() !== "browse") {
      filters.set(emptyFilters());
      watchOnly.set(false);
      filterOpen.set("");
      sort.set("");
      mode.set(target);
    }
    open(request.symbol);
    highlighted.set(request.symbol);
    displayName.set(data()?.displayNames?.[request.symbol] ?? (request.name !== request.symbol ? request.name : ""));
    if (interval() === "timeshare") interval.set(lastCandleInterval);
  });
  const saveLayout = (next: Layout) => {
    const group = layoutGroup();
    const saved = { order: next.order, hidden: next.hidden, widths: next.widths ?? {} };
    if (group === "perp") {
      layout.set(saved);
      void act("setting", { key: "columns", value: saved });
      return;
    }
    marketLayouts.set({ ...marketLayouts(), [group]: saved });
    const key = group === "hip3" ? "columnsHip3" : group === "spot" ? "columnsSpot" : "columnsWatch";
    void act("setting", { key, value: saved });
  };
  const setColumnWidth = (key: string, width: number | null) => {
    resizePreview.set(null);
    const widths = { ...(currentLayout().widths ?? {}) };
    if (width == null) delete widths[key];
    else widths[key] = clampColumnWidth(width);
    saveLayout({ ...currentLayout(), widths });
  };
  const beginResize = (key: string, event: GestureResponderEvent) => {
    event.stopPropagation();
    suppressHeaderPress = false;
    const column = visibleColumns().find((c) => c.key === key);
    if (!column) return;
    headerGesture = { key, startX: event.pageX, width: column.width, moved: false };
    resizing.set(key);
  };
  const updateResize = (event: GestureResponderEvent) => {
    const gesture = headerGesture;
    if (!gesture) return;
    event.stopPropagation();
    const dx = event.pageX - gesture.startX;
    if (!gesture.moved && Math.abs(dx) < 5) return;
    gesture.moved = true;
    suppressHeaderPress = true;
    resizePreview.set({ key: gesture.key, width: clampColumnWidth(gesture.width + dx) });
  };
  const cancelResize = () => {
    headerGesture = null;
    resizePreview.set(null);
    resizing.set("");
    void poll();
  };
  const endResize = (event: GestureResponderEvent) => {
    const gesture = headerGesture;
    if (!gesture) return;
    event.stopPropagation();
    updateResize(event);
    const preview = resizePreview();
    headerGesture = null;
    resizing.set("");
    if (!gesture.moved || !preview) {
      resizePreview.set(null);
      void poll();
      return;
    }
    setColumnWidth(gesture.key, preview.width);
    void poll();
  };
  const restoreDefaultLayout = () => {
    resizePreview.set(null);
    headerGesture = null;
    resizing.set("");
    const group = layoutGroup();
    if (group === "perp") {
      saveLayout({ order: defaultOrder(), hidden: ["markPx", "midPx", "oraclePx"], widths: {} });
      return;
    }
    const defs = group === "hip3" ? hip3Columns : group === "spot" ? spotColumns : watchColumns;
    saveLayout({
      order: defs.map((c) => c.key),
      hidden: group === "watch" ? [] : ["open", "high", "low", "previousClose", "weekChange", "monthChange"],
      widths: {},
    });
  };
  const columnMenu = (key: string, position: { x: number; y: number }) => {
    const cols = visibleColumns();
    const index = cols.findIndex((c) => c.key === key);
    const left = cols[index - 1];
    const right = cols[index + 1];
    const item = (label: string, onSelect: () => void, disabled = false) => ({ label: tr(label), onSelect, disabled });
    void Menu.popup([
      item("升序排列", () => { sort.set(key); descending.set(false); resetScroll(); }, key === "watch"),
      item("降序排列", () => { sort.set(key); descending.set(true); resetScroll(); }, key === "watch"),
      item("取消排序", () => { sort.set(""); resetScroll(); }, !sort()),
      { type: "separator" },
      item("向左移动", () => left && move(key, -1), !left),
      item("向右移动", () => right && move(key, 1), !right),
      item("移到最前", () => {
        const order = arranged().map((c) => c.key).filter((k) => k !== key);
        saveLayout({ ...currentLayout(), order: [key, ...order] });
      }, index <= 0),
      item("移到最后", () => {
        const order = arranged().map((c) => c.key).filter((k) => k !== key);
        saveLayout({ ...currentLayout(), order: [...order, key] });
      }, index < 0 || index === cols.length - 1),
      { type: "separator" },
      item("隐藏此列", () => {
        if (key === "name") return;
        saveLayout({ ...currentLayout(), hidden: [...currentLayout().hidden, key] });
      }, key === "name" || currentLayout().hidden.includes(key)),
      {
        label: tr("显示栏目"),
        submenu: arranged().map((c) => ({
          label: tr(c.title),
          checked: c.key === "name" || !currentLayout().hidden.includes(c.key),
          disabled: c.key === "name",
          onSelect: () => {
            const hidden = currentLayout().hidden.includes(c.key)
              ? currentLayout().hidden.filter((k) => k !== c.key)
              : [...currentLayout().hidden, c.key];
            saveLayout({ ...currentLayout(), hidden });
          },
        })),
      },
      { type: "separator" },
      item("恢复此列宽度", () => setColumnWidth(key, null), currentLayout().widths[key] === undefined),
      item("恢复默认栏目", restoreDefaultLayout),
    ], position);
  };
  const move = (key: string, delta: number) => {
    const order = arranged().map((c) => c.key);
    const i = order.indexOf(key), j = i + delta;
    if (i < 0 || j < 0 || j >= order.length) return;
    [order[i], order[j]] = [order[j], order[i]];
    saveLayout({ ...currentLayout(), order });
  };
  const sortBy = (key: string) => {
    if (key === "watch") return;
    const textual = ["name", "exchange", "dex", "market", "category", "base", "quote", "canonical", "priceSource", "precision", "status"].includes(key);
    if (sort() !== key) {
      sort.set(key);
      descending.set(!textual);
    } else if (descending() === !textual) {
      descending.set(!descending());
    } else {
      sort.set("");
    }
    resetScroll();
  };
  const connection = () => {
    const d = data();
    if (!d) return "正在连接";
    const spotView = selected() ? marketOf(selected()) === "spot" : mode() === "spot";
    if (d.live && spotView && !d.markets?.sacSynced) return "正在同步现货行情";
    if (d.live) return "实时行情";
    if (d.connection === "connected") return "正在同步";
    if (d.connection === "connecting") return "正在连接";
    if (d.connection === "reconnecting") return "正在重连 · 数据已过期";
    return "未连接";
  };

  const q = () => detail()?.quote ?? {};
  const book = () => bookDepth() === 20 && detail()?.fullBook ? detail()?.fullBook : detail()?.book;
  const selectedMarket = () => detail()?.instrument?.key?.marketType ?? marketOf(selected());
  let lastCandleInterval = "15m";
  const tradeTab = signal("明细");
  const quotePanelOpen = signal(true);
  const chartMenu: HyperChartMenu = {
    watched: () => !!q().watch,
    toggleWatch: () => void act("watch", { symbol: selected(), enabled: !q().watch }),
    setInterval: (next) => toolbarController.setInterval(next),
    back: backToList,
    step: (delta) => toolbarController.step(delta),
    openContract: (symbol) => {
      const target = marketOf(symbol);
      if (mode() !== target && mode() !== "watch" && mode() !== "browse") {
        filters.set(emptyFilters());
        watchOnly.set(false);
        sort.set("");
        mode.set(target);
      }
      open(symbol);
      highlighted.set(symbol);
    },
    refresh: () => void act("refresh", { symbol: selected(), interval: interval(), mode: mode() }),
    panelOpen: () => quotePanelOpen(),
    togglePanel: () => quotePanelOpen.set(!quotePanelOpen()),
    openTab: (tab) => lowerTab.set(tab),
  };
  const relativeTone = (value: unknown) => {
    const base = q().prevDayPx;
    if (value == null || base == null) return "text-[#f0f0f0]";
    const v = Number(value), b = Number(base);
    return v > b ? "text-up" : v < b ? "text-down" : "text-[#f0f0f0]";
  };
  const depthPeak = computed(() => {
    const levels: HL[] = [...(book()?.asks ?? []), ...(book()?.bids ?? [])];
    return levels.reduce((m, l) => Math.max(m, Number(l.size) || 0), 0);
  });
  const bookRow = (side: "卖" | "买", i: number) => {
    const l = () => (side === "卖" ? book()?.asks : book()?.bids)?.[i];
    return (
      <View class="flex-row items-center" style={{ height: 19 }}>
        <Text class="w-10 text-xs text-[#f0f0f0]">{i < 5 ? `${side}${"一二三四五"[i]}` : `${tr(side)}${i + 1}`}</Text>
        <Text raw class={`w-24 text-xs ${relativeTone(l()?.price)}`}>{price(l()?.price)}</Text>
        <Text raw class="flex-1 text-right text-xs text-[#d8d800]">{fmt(l()?.size, Number(q().szDecimals ?? 5))}</Text>
        <View class="ml-2 w-16 items-end">
          <View class="h-2" style={{
            width: depthPeak() > 0 ? Math.round((Number(l()?.size) || 0) / depthPeak() * 64) : 0,
            backgroundColor: side === "卖" ? "#00e000" : "#ff3c3c",
          }} />
        </View>
      </View>
    );
  };
  type PanelItem = [string, string, string?];
  const panelPairs = (): [PanelItem, PanelItem][] => {
    const r = q();
    const qty = (v: unknown) => v == null ? "--" : Math.abs(Number(v)) >= 10000 ? compact(v) : fmt(v, Number(r.szDecimals ?? 4));
    const latest = detail()?.trades?.[0];
    if (selectedMarket() === "spot") {
      const volume = r.dayBaseVlm == null ? "--" : `${qty(r.dayBaseVlm)}${r.volumeComplete ? "" : " *"}`;
      return [
        [["最新价", price(r.last), tone(r.change)], ["价格来源", r.priceSource ?? "--", "text-[#f0f0f0]"]],
        [["最新成交", price(r.lastTrade), tone(detail()?.lastTradeChange)], ["24h涨跌", price(r.change), tone(r.change)]],
        [["现手", fmt(latest?.size, Number(r.szDecimals ?? 5))], ["24h涨幅", fmt(r.changePct, 2, "%"), tone(r.changePct)]],
        [["24h量", volume], ["UTC开盘", price(r.open), relativeTone(r.open)]],
        [["24h额", compact(r.dayNtlVlm)], ["UTC日高", price(r.high), relativeTone(r.high)]],
        [["中间价", price(r.midPx)], ["UTC日低", price(r.low), relativeTone(r.low)]],
        [["价差", price(r.spread)], ["UTC昨收", price(r.previousClose), "text-[#f0f0f0]"]],
        [["基础币", r.base ?? "--"], ["计价币", r.quote ?? "--"]],
        [["现货参考价", price(r.spotPrice)], ["24h参考", price(r.prevDayPx), "text-[#f0f0f0]"]],
      ];
    }
    return [
      [["标记价", price(r.markPx), tone(r.change)], ["标记涨跌", price(r.change), tone(r.change)]],
      [["最新成交", price(r.lastTrade), tone(detail()?.lastTradeChange)], ["标记涨幅", fmt(r.changePct, 2, "%"), tone(r.changePct)]],
      [["现手", fmt(latest?.size, Number(r.szDecimals ?? 5))], ["成交涨幅", fmt(detail()?.lastTradeChangePct, 2, "%"), tone(detail()?.lastTradeChangePct)]],
      [["24h量", qty(r.dayBaseVlm)], ["UTC开盘", price(r.open), relativeTone(r.open)]],
      [["24h额", compact(r.dayNtlVlm)], ["UTC日高", price(r.high), relativeTone(r.high)]],
      [["持仓", qty(r.openInterest)], ["UTC日低", price(r.low), relativeTone(r.low)]],
      [["UTC日增", qty(r.dailyOi)], ["UTC昨收", price(r.previousClose), "text-[#f0f0f0]"]],
      [["资金费率", fmt(r.funding, 4, "%")], ["24h参考", price(r.prevDayPx), "text-[#f0f0f0]"]],
      [["最大杠杆", r.maxLeverage == null ? "--" : `${r.maxLeverage}x`], ["持仓金额", compact(r.oiNotional)]],
    ];
  };
  const filterDefinitions = computed<{ key: FilterKey; label: string; options: { value: string; label: string }[] }[]>(() => {
    const m = data()?.markets ?? {};
    const simple = (values: unknown) => (Array.isArray(values) ? values.map((v) => ({ value: String(v), label: String(v) })) : []);
    if (mode() === "hip3") {
      return [
        {
          key: "dex", label: "DEX",
          options: (m.dexes ?? []).map((d: HL) => ({
            value: String(d.dex),
            label: `${d.dex}${d.fullName && d.fullName !== d.dex ? ` · ${d.fullName}` : ""}${d.active === false ? tr("（已移除）") : ""}`,
          })),
        },
        {
          key: "category", label: "分类",
          options: (m.categories ?? []).map((c: string) => ({ value: c, label: categoryLabel(c) })),
        },
      ];
    }
    if (mode() === "spot") {
      return [
        { key: "base", label: "基础币", options: simple(m.bases) },
        { key: "quote", label: "计价币", options: simple(m.quotes) },
        { key: "canonical", label: "交易对类型", options: simple(["规范", "非规范"]) },
      ];
    }
    if (mode() === "watch" || mode() === "browse") {
      return [{
        key: "marketType", label: "市场",
        options: [
          { value: "perp", label: "永续合约" },
          { value: "hip3", label: "HIP-3 合约" },
          { value: "spot", label: "现货" },
        ],
      }];
    }
    return [];
  });
  const setFilter = (key: FilterKey, value: string) => {
    filters.set({ ...filters(), [key]: value });
    filterOpen.set("");
    filterSearch.set("");
    resetScroll();
  };
  const filterOptions = computed(() => {
    const def = filterDefinitions().find((d) => d.key === filterOpen());
    if (!def) return [];
    const term = filterSearch().trim().toLowerCase();
    return [
      { value: "", label: "全部" },
      ...def.options.filter((o) => !term || o.label.toLowerCase().includes(term) || o.value.toLowerCase().includes(term)),
    ];
  });

  return (
    <View class="min-h-0 min-w-0 flex-1 bg-background" accessibilityLabel="Hyperliquid行情">
      <If when={!selected()}>
      <View class="shrink-0 flex-row flex-wrap items-center gap-2 border-b border-border px-2 py-1">
        <Text raw class="text-sm text-foreground">Hyperliquid</Text>
        {([
          ["perp", "永续合约"], ["hip3", "HIP-3 合约"], ["spot", "现货"], ["watch", "自选"], ["browse", "浏览记录"],
        ] as [Mode, string][]).map(([key, label]) => (
          <Button label={label} accessibilityLabel={`Hyperliquid ${label}`} size="sm" selected={mode() === key} onPress={() => changeMode(key)} />
        ))}
        <View class="flex-1" />
        <Text class={`text-xs ${data()?.live ? "text-muted-foreground" : "text-[#e8b04a]"}`}>{connection()}</Text>
        <Button label="刷新" size="sm" onPress={() => void act("refresh", { mode: mode() })} />
      </View>

      </If>
      {error() ? <Text raw class="shrink-0 px-2 py-1 text-xs text-up">{error()}</Text> : null}
      {Object.keys(data()?.errors ?? {}).length > 0 ? (
        <Text raw class="shrink-0 px-2 py-1 text-xs text-[#e8b04a]" style={{ numberOfLines: 2 }}>
          {Object.entries(data()?.errors ?? {}).slice(0, 3).map(([k, v]) => `${k}: ${v}`).join("；")}
        </Text>
      ) : null}
      {selected() ? (
        <View class="relative min-h-0 flex-1 flex-row bg-background" accessibilityLabel="Hyperliquid合约详情">
          <View class={`${compactChinese() ? "w-7" : "w-20"} shrink-0 flex-col overflow-hidden bg-sidebar`}>
            {["分时图", "K线图", "资金费率", "持仓量", "合约资料"].map((tab) => {
              const active = () => tab === "分时图"
                ? lowerTab() === "逐笔成交" && interval() === "timeshare"
                : tab === "K线图" ? lowerTab() === "逐笔成交" && interval() !== "timeshare"
                : lowerTab() === tab;
              return (
                <View class={`${compactChinese() ? "w-7" : "w-20"} flex-col items-center gap-1 overflow-hidden py-4 ${active() ? "bg-accent" : "bg-sidebar hover:bg-muted"}`}
                  accessibilityLabel={tab}
                  style={{ display: selectedMarket() === "spot" && (tab === "资金费率" || tab === "持仓量") ? "none" : "flex" }}
                  onPress={() => {
                    if (tab === "分时图") {
                      interval.set("timeshare");
                      lowerTab.set("逐笔成交");
                    } else if (tab === "K线图") {
                      if (interval() === "timeshare") interval.set(lastCandleInterval);
                      lowerTab.set("逐笔成交");
                    } else {
                      lowerTab.set(tab);
                    }
                  }}>
                  {(compactChinese() ? [...tr(tab)] : [tr(tab)]).map((part) => (
                    <Text class={`text-center text-sm ${active() ? "text-accent-foreground" : "text-sidebar-foreground"}`} style={{ lineHeight: 20, numberOfLines: 2 }}>{part}</Text>
                  ))}
                </View>
              );
            })}
          </View>

          <View class="min-h-0 min-w-0 flex-1">
            <If when={lowerTab() === "逐笔成交"}>
              <HyperChart detail={detail} menu={chartMenu} onOlder={() => void act("older", { symbol: selected(), interval: interval() })} />
              <View class="h-6 shrink-0 flex-row items-center gap-1 overflow-hidden border-t border-[#402020] px-2">
                {intervals.map((i) => (
                  <View class={`h-5 shrink-0 items-center justify-center px-1.5 ${interval() === i ? "bg-accent" : "hover:bg-accent"}`}
                    accessibilityLabel={`Hyperliquid周期 ${i}`}
                    onPress={() => {
                      interval.set(i);
                      if (i !== "timeshare") lastCandleInterval = i;
                    }}>
                    <Text class={`text-xs ${interval() === i ? "text-[#d8d800]" : "text-[#c8c8c8]"}`}>{i === "timeshare" ? "分时" : i}</Text>
                  </View>
                ))}
                <View class="flex-1" />
                {interval() !== "timeshare" ? (
                  <Text class="shrink-0 text-xs text-[#c8c8c8]" onPress={() => void act("older", { symbol: selected(), interval: interval() })}>加载更早K线</Text>
                ) : null}
                <Text class={`shrink-0 px-1 text-xs ${data()?.live ? "text-muted-foreground" : "text-[#e8b04a]"}`}>{connection()}</Text>
              </View>
            </If>
            <If when={lowerTab() === "资金费率"}>
              <HyperFundingPage symbol={selected} detail={detail} now={() => data()?.serverTime} />
            </If>
            <If when={lowerTab() === "持仓量"}>
              <HyperOpenInterestPage symbol={selected} detail={detail} />
            </If>
            <If when={lowerTab() === "合约资料"}>
              {selectedMarket() === "spot" ? (
                <View class="h-6 shrink-0 flex-row items-center gap-3 border-b border-[#402020] px-2">
                  <Text raw class="text-xs text-[#d8d800]">{`${q().displaySymbol ?? selected()} [${selected()}](Hyperliquid)`}</Text>
                  <Text class="text-xs text-[#f0f0f0]">现货资料</Text>
                </View>
              ) : <PageHeader symbol={selected()} page="合约资料" detail={detail} />}
              <Scroll class="min-h-0 flex-1">
                <View class={selectedMarket() === "spot" ? "gap-2 p-2" : ""}>
                  <HyperMarketInfo detail={detail} />
                  <View class={`gap-1 ${selectedMarket() === "spot" ? "" : "p-2"}`}>
                    <Text class="text-xs text-[#d8d800]">自定义显示名称</Text>
                    <View class="w-96 max-w-full flex-row items-center gap-2">
                      <Input value={displayName()} placeholder="自定义显示名称" accessibilityLabel="Hyperliquid显示名称" onChange={(v) => displayName.set(v)} />
                      <Button label="保存名称" size="sm" onPress={() => {
                        const names = { ...(data()?.displayNames ?? {}) };
                        if (displayName().trim()) names[selected()] = displayName().trim();
                        else delete names[selected()];
                        void act("setting", { key: "displayNames", value: names });
                      }} />
                    </View>
                  </View>
                </View>
              </Scroll>
            </If>
          </View>

          <View class="w-80 shrink-0 flex-col border-l border-[#402020] bg-background" accessibilityLabel="Hyperliquid右侧行情"
            style={{ display: quotePanelOpen() ? "flex" : "none" }}>
            <View class="shrink-0 border border-[#c04040] px-1 pb-1">
              <View class="gap-1 py-1">
                <Text raw class="text-sm text-[#d8d800]" style={{ numberOfLines: 2 }}>{
                  selectedMarket() === "spot" ? tr("{0} · Hyperliquid 现货").replace("{0}", String(q().displaySymbol ?? selected()))
                  : selectedMarket() === "hip3" ? `${selected()} · Hyperliquid HIP-3`
                  : tr("{0} · Hyperliquid 永续合约").replace("{0}", String(selected()))
                }</Text>
                <View class="flex-row items-center justify-end gap-2">
                  <Text class="text-xs text-muted-foreground">
                    {!book() ? "等待盘口" : book().isStale ? "等待同步" : "实时"}
                  </Text>
                  <Text class="text-xs text-[#d8d800]" onPress={() => void act("watch", { symbol: selected(), enabled: !q().watch })}>
                    {q().watch ? "移出自选" : "加入自选"}
                  </Text>
                </View>
              </View>

              <If when={selectedMarket() === "perp" || bookDepth() === 5}>
                {[4, 3, 2, 1, 0].map((i) => bookRow("卖", i))}
                <View class="h-px bg-[#802020]" />
                {[0, 1, 2, 3, 4].map((i) => bookRow("买", i))}
              </If>
              <If when={selectedMarket() !== "perp" && bookDepth() === 20}>
                <Scroll style={{ height: 190 }} accessibilityLabel="Hyperliquid二十档盘口" ref={(r) => {
                  setTimeout(() => r?.scrollTo({ y: 20 * 19 - 95, animated: false }), 50);
                }}>
                  {Array.from({ length: 20 }, (_, n) => 19 - n).map((i) => bookRow("卖", i))}
                  <View class="h-px bg-[#802020]" />
                  {Array.from({ length: 20 }, (_, i) => i).map((i) => bookRow("买", i))}
                </Scroll>
              </If>
              <View class="h-px bg-[#802020]" />
              <If when={selectedMarket() !== "perp"}>
                <View class="flex-row items-center justify-between py-1">
                  <Text raw class="text-xs text-muted-foreground">{tr("买一 {0}　卖一 {1}　价差 {2}").replace("{0}", price(q().bid)).replace("{1}", price(q().ask)).replace("{2}", price(q().spread))}</Text>
                  <Text class="text-xs text-[#d8d800]" accessibilityLabel="Hyperliquid切换盘口深度"
                    onPress={() => bookDepth.set(bookDepth() === 5 ? 20 : 5)}>
                    {bookDepth() === 5 ? "显示20档" : "显示5档"}
                  </Text>
                </View>
              </If>

              {panelPairs().map((pair) => (
                <View class="flex-row" style={{ height: 19 }}>
                  {pair.map((item, i) => (
                    <View class={`min-w-0 flex-1 flex-row items-center justify-between ${i === 0 ? "pr-2" : ""}`}>
                      <Text class="shrink-0 text-xs text-[#f0f0f0]">{item[0]}</Text>
                      <Text raw class={`text-xs ${item[2] ?? "text-[#d8d800]"}`} style={{ numberOfLines: 1 }}>{item[1]}</Text>
                    </View>
                  ))}
                </View>
              ))}
            </View>

            <View class="min-h-0 flex-1 px-1">
              {tradeTab() === "统计" ? (
                <Scroll class="min-h-0 flex-1">
                  <View class="gap-1 py-1">
                    <Metric label="本地采集主动买量" value={fmt(detail()?.tradeMetrics?.buyVolume, 5)} color="text-up" />
                    <Metric label="本地采集主动卖量" value={fmt(detail()?.tradeMetrics?.sellVolume, 5)} color="text-down" />
                    <Metric label="主动买成交额" value={compact(detail()?.tradeMetrics?.buyNotional)} />
                    <Metric label="主动卖成交额" value={compact(detail()?.tradeMetrics?.sellNotional)} />
                    <If when={selectedMarket() !== "spot"}>
                      <Metric label="预言机价" value={price(q().oraclePx)} />
                      <Metric label="溢价" value={fmt(q().premium, 4, "%")} />
                    </If>
                    <Metric label="中间价" value={price(q().midPx)} />
                    <Metric label="数量精度" value={q().szDecimals == null ? "--" : String(q().szDecimals)} />
                  </View>
                </Scroll>
              ) : (
                <>
                  <View class="h-5 shrink-0 flex-row items-center">
                    <Text class="w-16 shrink-0 text-xs text-[#909090]" style={{ numberOfLines: 1 }}>时间 UTC</Text>
                    <Text class={`${compactChinese() ? "w-10" : "w-24"} shrink-0 text-xs text-[#909090]`} style={{ numberOfLines: 1 }}>方向</Text>
                    <Text class="min-w-0 flex-1 text-right text-xs text-[#909090]" style={{ numberOfLines: 1 }}>价格</Text>
                    <Text class="min-w-0 flex-1 text-right text-xs text-[#909090]" style={{ numberOfLines: 1 }}>数量</Text>
                    <Text class="min-w-0 flex-1 text-right text-xs text-[#909090]" style={{ numberOfLines: 1 }}>成交额</Text>
                  </View>
                  <Scroll class="min-h-0 flex-1">
                    {(detail()?.trades ?? []).map((trade: HL) => (
                      <View class="h-5 shrink-0 flex-row items-center">
                        <Text raw class="w-16 shrink-0 text-xs text-[#909090]" style={{ numberOfLines: 1 }}>{utc(trade.time)}</Text>
                        <Text class={`${compactChinese() ? "w-10" : "w-24"} shrink-0 text-xs ${trade.side === "B" ? "text-up" : trade.side === "A" ? "text-down" : "text-foreground"}`} style={{ fontSize: 10, numberOfLines: 1 }}>
                          {trade.side === "B" ? "主动买" : trade.side === "A" ? "主动卖" : "未知"}
                        </Text>
                        <Text raw class={`min-w-0 flex-1 text-right text-xs ${relativeTone(trade.price)}`} style={{ numberOfLines: 1 }}>{price(trade.price)}</Text>
                        <Text raw class={`min-w-0 flex-1 text-right text-xs ${trade.side === "B" ? "text-up" : trade.side === "A" ? "text-down" : "text-foreground"}`} style={{ numberOfLines: 1 }}>{fmt(trade.size, Number(q().szDecimals ?? 5))}</Text>
                        <Text raw class="min-w-0 flex-1 text-right text-xs text-[#d8d800]" style={{ numberOfLines: 1 }}>{compact(trade.notional)}</Text>
                      </View>
                    ))}
                  </Scroll>
                </>
              )}
            </View>
            <View class="h-6 shrink-0 flex-row items-center border-t border-[#402020]">
              {["明细", "统计"].map((tab) => (
                <View class="h-full flex-1 items-center justify-center hover:bg-[#202020]"
                  accessibilityLabel={`Hyperliquid右侧${tab}`} onPress={() => tradeTab.set(tab)}>
                  <Text class={`text-xs ${tradeTab() === tab ? "text-[#d8d800]" : "text-[#c8c8c8]"}`}>{tab}</Text>
                </View>
              ))}
            </View>
          </View>
          <If when={klineChartToolsOpen()}><DrawToolbox /></If>
          <If when={symbolPickerOpen()}><SymbolPicker /></If>
          <If when={klineDrawColorDialogOpen()}><DrawColorDialog /></If>
          <If when={klineDrawManagerOpen()}><DrawManagerDialog /></If>
          <If when={klineDrawPropsId() != null}><DrawPropsDialog /></If>
        </View>
      ) : (
        <View class="min-h-0 flex-1">
          <If when={mode() !== "perp"}>
            <View class="shrink-0 flex-row flex-wrap items-center gap-2 border-b border-border px-2 py-1">
              {filterDefinitions().map((def) => (
                <Button
                  label={`${def.label}：${filters()[def.key] ? (def.options.find((o) => o.value === filters()[def.key])?.label ?? filters()[def.key]) : "全部"}`}
                  accessibilityLabel={`Hyperliquid筛选 ${def.label}`}
                  size="sm"
                  selected={filterOpen() === def.key}
                  onPress={() => {
                    filterSearch.set("");
                    filterOpen.set(filterOpen() === def.key ? "" : def.key);
                  }}
                />
              ))}
              <If when={mode() === "hip3" || mode() === "spot"}>
                <Button label="仅显示自选" accessibilityLabel="Hyperliquid仅显示自选" size="sm" selected={watchOnly()}
                  onPress={() => { watchOnly.set(!watchOnly()); resetScroll(); }} />
              </If>
              <Button label="清除筛选" size="sm" onPress={() => {
                filters.set(emptyFilters());
                watchOnly.set(false);
                filterOpen.set("");
                resetScroll();
              }} />
              <If when={mode() === "hip3" && !!filters().dex}>
                <Text raw class="text-xs text-muted-foreground">{(() => {
                  const d = (data()?.markets?.dexes ?? []).find((x: HL) => x.dex === filters().dex);
                  return d ? tr("{0}　部署者 {1}　共 {2} 个合约").replace("{0}", String(d.fullName ?? d.dex)).replace("{1}", String(d.deployer ?? "—")).replace("{2}", String(d.count ?? "")) : "";
                })()}</Text>
              </If>
            </View>
            <If when={filterOpen() !== ""}>
              <View class="h-48 shrink-0 gap-1 border-b border-border px-2 py-1">
                <View class="w-52 flex-row">
                  <Input value={filterSearch()} placeholder="搜索筛选项" accessibilityLabel="搜索Hyperliquid筛选项" onChange={(v) => filterSearch.set(v)} />
                </View>
                <Scroll class="min-h-0 flex-1">
                  <View class="flex-row flex-wrap gap-1">
                    <Each of={filterOptions()} key={(o) => `${o.value}|${o.label}`}>
                      {(o) => (
                        <Button label={o().label} accessibilityLabel={`Hyperliquid筛选项 ${o().value || "全部"}`} size="sm"
                          selected={filters()[filterOpen() as FilterKey] === o().value}
                          onPress={() => { const key = filterOpen(); if (key) setFilter(key, o().value); }} />
                      )}
                    </Each>
                  </View>
                </Scroll>
              </View>
            </If>
          </If>
          <View class="min-h-0 flex-1 flex-row">
            <Scroll horizontal scrollbar={false} class="min-h-0 min-w-0 flex-1" accessibilityLabel="Hyperliquid行情列表" ref={(r) => { horizontal = r; }}>
              <View class="relative min-h-0 flex-col" style={{ width: width(), minWidth: "100%", height: "100%" }}>
                <View class="shrink-0 flex-row border-b border-[#704819]" style={{ height: 28 }}>
                  <Each of={visibleColumns()} key={(c) => c.key}>
                    {(column) => (
                    <View class="relative shrink-0 justify-center px-1 hover:bg-accent" style={{ width: column().width }}
                      accessibilityLabel={`Hyperliquid排序 ${column().title}`}
                      onPress={() => {
                        if (suppressHeaderPress) {
                          suppressHeaderPress = false;
                          return;
                        }
                        sortBy(column().key);
                      }}
                      onContextMenu={(event) => columnMenu(column().key, event.pagePosition)}>
                      <Text class="text-xs text-[#00c8c8]" style={{ numberOfLines: 1 }}>
                        {`${column().title}${sort() === column().key ? (descending() ? " ▼" : " ▲") : ""}`}
                      </Text>
                      <View
                        class={`absolute right-0 top-0 bottom-0 z-10 border-r ${resizing() === column().key ? "border-[#c8a050]" : "border-transparent hover:border-[#8a7848]"}`}
                        style={{ width: RESIZE_HANDLE_WIDTH, cursor: "col-resize" }}
                        accessibilityLabel={`调整列宽 ${column().title}`}
                        focusable={false}
                        onPress={(event) => {
                          if (event?.clickCount === 2) setColumnWidth(column().key, null);
                        }}
                        onTouchStart={(event) => beginResize(column().key, event)}
                        onTouchMove={(event) => updateResize(event)}
                        onTouchEnd={(event) => endResize(event)}
                        onTouchCancel={() => cancelResize()}
                      />
                    </View>
                    )}
                  </Each>
                </View>
                <View class="min-h-0 flex-1" onLayout={(e) => {
                  if (height() !== e.bounds.size.height) height.set(e.bounds.size.height);
                }}>
                  <Scroll scrollbar={false} class="min-h-0 flex-1" accessibilityLabel="Hyperliquid合约行"
                    ref={(r) => { vertical = r; }}
                    onScroll={({ offset }) => { if (scrollY() !== offset.y) scrollY.set(offset.y); }}>
                    {first() > 0 ? <View style={{ height: first() * ROW }} /> : null}
                    <Each of={visibleRows()} key={(r) => r.symbol}>
                      {(r) => (
                      <View class={`shrink-0 flex-row items-center border-b border-[#181818] ${highlighted() === r().symbol ? "bg-[#173a5e] hover:bg-[#173a5e]" : "hover:bg-accent"}`}
                        style={{ height: ROW, cursor: "pointer" }} accessibilityLabel={`查看 Hyperliquid ${r().symbol}`}
                        accessibilityState={{ selected: highlighted() === r().symbol }}
                        onPress={(event) => pressRow(r().symbol, event?.clickCount)}
                        onContextMenu={(event) => {
                          const symbol = String(r().symbol);
                          const watched = !!r().watch;
                          highlighted.set(symbol);
                          void Menu.popup(translateMenuItems([
                            { label: "查看K线图", onSelect: () => {
                              open(symbol);
                              highlighted.set(symbol);
                              if (interval() === "timeshare") interval.set(lastCandleInterval);
                            } },
                            { label: "查看分时图", onSelect: () => {
                              open(symbol);
                              highlighted.set(symbol);
                              toolbarController.setInterval("timeshare");
                            } },
                            { type: "separator" },
                            { label: watched ? "移出自选" : "加入自选", onSelect: () => void act("watch", { symbol, enabled: !watched }) },
                            { label: "合约资料", onSelect: () => {
                              open(symbol);
                              highlighted.set(symbol);
                              lowerTab.set("合约资料");
                            } },
                            { type: "separator" },
                            { label: "刷新行情", onSelect: () => void act("refresh", { mode: mode() }) },
                          ]), event.pagePosition);
                        }}>
                        <Each of={visibleColumns()} key={(c) => c.key}>
                          {(column) => (
                          <View class="shrink-0 self-stretch justify-center px-1" style={{ width: column().width }}
                            onPress={column().key === "watch"
                              ? () => void act("watch", { symbol: r().symbol, enabled: !r().watch }) : undefined}
                            accessibilityLabel={column().key === "watch" ? `Hyperliquid自选 ${r().symbol}` : undefined}>
                            <Text raw
                              class={`text-xs ${column().kind === "text" ? "text-foreground" : ["last", "markPx", "change", "changePct"].includes(column().key) ? tone(r().change) : column().kind === "pct" || column().kind === "signed" ? tone(r()[column().key]) : "text-foreground"}`}
                              style={{ numberOfLines: 1, fontVariant: "tabular-nums" }}>
                              {column().key === "name" ? cell(r(), column()) : tr(cell(r(), column()))}
                            </Text>
                          </View>
                          )}
                        </Each>
                      </View>
                      )}
                    </Each>
                    {first() + visibleRows().length < rows().length ? (
                      <View style={{ height: (rows().length - first() - visibleRows().length) * ROW }} />
                    ) : null}
                    {rows().length === 0 ? (
                      <View class="px-3 py-8">
                        <Text class="text-xs text-muted-foreground">
                          {mode() === "hip3" && (!data()?.markets?.hip3Loaded || data()?.markets?.hip3Pending)
                            ? "正在加载 Hyperliquid HIP-3 合约…"
                            : mode() === "spot" && (!data()?.markets?.spotLoaded || data()?.markets?.spotPending)
                            ? "正在加载 Hyperliquid 现货交易对…"
                            : !data()?.initialized && !data()?.rows?.length && data()?.connection !== "connected"
                            ? (mode() === "watch" ? "Hyperliquid 自选列表为空" : "正在加载 Hyperliquid 合约…")
                            : mode() === "watch" ? "Hyperliquid 自选列表为空" : "没有符合条件的合约"}
                        </Text>
                      </View>
                    ) : null}
                  </Scroll>
                </View>
                <If when={!!resizing() && resizeGuideX() > 0}>
                  <View class="absolute top-0 bottom-0 z-20 bg-[#c8a050]"
                    style={{ left: resizeGuideX() - 1, width: 1, pointerEvents: "none" }} />
                </If>
              </View>
            </Scroll>
            <Scrollbar scroll={vertical} mode="always" class="w-3.5 shrink-0 bg-[#2a2a2a] px-1 py-0.5"
              thumbClass="w-full rounded-full bg-[#c8c8c8]" accessibilityLabel="Hyperliquid纵向滚动条" />
          </View>
          <Scrollbar axis="horizontal" scroll={horizontal} mode="always" class="h-3 shrink-0 bg-[#2a2a2a] px-1 py-0.5"
            thumbClass="h-full rounded-full bg-[#c8c8c8]" accessibilityLabel="Hyperliquid横向滚动条" />
          <Text class="shrink-0 border-t border-border px-2 py-1 text-xs text-muted-foreground">
            {mode() === "spot"
              ? "现货涨跌按最新成交价计算，没有成交时使用中间价或现货参考价，并标明来源。24h 成交额以各交易对的计价币计算。本地 24h 成交量在连续采集不足 24 小时时标记为不完整。"
              : mode() === "hip3"
              ? "HIP-3 列表涨跌以标记价和24小时参考价计算。资金费率为各市场 API 原始费率，结算周期以对应 DEX 规则为准。持仓金额按持仓量 × 标记价估算。"
              : mode() === "watch" || mode() === "browse"
              ? "自选和浏览记录包含永续合约、HIP-3 合约及现货。涨跌按价格来源列所示价格和24小时参考价计算。"
              : "列表涨跌以标记价和24小时参考价计算；周、月涨幅以 UTC 上一完整周期收盘价计算。资金费率为 API 原始费率。"}
          </Text>
        </View>
      )}
    </View>
  );
}
