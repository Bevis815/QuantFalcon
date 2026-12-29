// SPDX-License-Identifier: GPL-3.0-only
import { cleanup, computed, effect, Scroll, signal, untracked, View, type ScrollRef } from "nsh";
import { Scrollbar } from "nsh/base";
import { Core } from "quantfalcon-native";
import { Text } from "../ui/localized";
import { Button } from "../ui/button";
import { Input } from "../ui/input";
import { compact, fmt, HyperChart, price, tone, utc, type HL, type HyperChartMenu } from "./hyperliquid-chart";
import { Menu } from "nsh/desktop";
import { registerHyperliquidContractHandler, takeHyperliquidContract } from "./hyperliquid-navigation";
import { HyperMarketInfo } from "./hyperliquid-market-info";
import { hyperChartController, hyperDrawingSymbol, hyperRange, hyperToolbar, type HyperToolbarController } from "./hyperliquid-toolbar";
import { setDrawTool, setHyperDrawingTarget } from "../store";
import { DrawColorDialog, DrawManagerDialog, DrawPropsDialog, DrawToolbox, SymbolPicker, symbolPickerOpen } from "./kline-drawbar";
import { klineChartToolsOpen, klineDrawColorDialogOpen, klineDrawManagerOpen, klineDrawPropsId } from "./kline-chart-state";

type Mode = "perp" | "hip3" | "spot" | "watch" | "browse";
type Column = { key: string; title: string; width: number; kind?: "price" | "qty" | "amount" | "pct" | "signed" | "text" };

const columns: Column[] = [
  { key: "index", title: "序号", width: 44, kind: "text" },
  { key: "symbol", title: "代码", width: 100, kind: "text" },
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
  { key: "dailyOi", title: "UTC日增仓", width: 92, kind: "signed" },
  { key: "currentOi", title: "现增仓", width: 84, kind: "signed" },
  { key: "speculation", title: "投机度", width: 72 },
  { key: "fastRise", title: "速涨", width: 76, kind: "pct" },
  { key: "currentRise", title: "现涨", width: 76, kind: "pct" },
  { key: "watch", title: "自选", width: 64, kind: "text" },
];
const col = (key: string): Column => columns.find((c) => c.key === key)!;
const hip3Columns: Column[] = [
  col("index"),
  { key: "dex", title: "DEX", width: 64, kind: "text" },
  { key: "symbol", title: "合约代码", width: 140, kind: "text" },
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
  col("index"),
  { key: "name", title: "交易对", width: 130, kind: "text" },
  { key: "symbol", title: "API coin", width: 100, kind: "text" },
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
  col("index"),
  { key: "market", title: "市场", width: 72, kind: "text" },
  { key: "symbol", title: "代码", width: 130, kind: "text" },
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
const defaultOrder = () => columns.flatMap((c) => c.key === "watch" ? [] : c.key === "symbol" ? ["symbol", "watch"] : [c.key]);
const ROW = 26;
let sequence = 0;

function cell(row: HL, c: Column, index: number): string {
  if (c.key === "index") return String(index + 1);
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
      <Text raw class={`text-xs ${props.color ?? "text-foreground"}`}>{props.value}</Text>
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
  const marketLayouts = signal<Record<string, { order: string[]; hidden: string[] }>>({});
  const bookDepth = signal(5);
  const selected = signal(initialContract?.symbol ?? "");
  const highlighted = signal(initialContract?.symbol ?? "");
  const interval = signal("15m");
  const search = signal("");
  const minChange = signal("");
  const maxChange = signal("");
  const sort = signal("");
  const descending = signal(false);
  const data = signal<HL | null>(null);
  const error = signal("");
  const showColumns = signal(false);
  const layout = signal<{ order: string[]; hidden: string[] }>({
    order: defaultOrder(),
    hidden: ["markPx", "midPx", "oraclePx"],
  });
  const scrollY = signal(0);
  const height = signal(600);
  const lowerTab = signal("逐笔成交");
  const alertPrice = signal("");
  const alertCompare = signal(">=");
  const alertBasis = signal("mark");
  const displayName = signal(initialContract && initialContract.name !== initialContract.symbol ? initialContract.name : "");
  let disposed = false;
  let navigationSymbols: string[] = [];
  let pending = false;
  let again = false;
  let layoutLoaded = false;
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
  const visibleColumns = computed(() => arranged().filter((c) => c.key === "symbol" || !currentLayout().hidden.includes(c.key)));
  const width = computed(() => visibleColumns().reduce((n, c) => n + c.width, 0));
  const rows = computed<HL[]>(() => data()?.rows ?? []);
  const first = computed(() => Math.max(0, Math.min(Math.floor(scrollY() / ROW), Math.max(0, rows().length - 1))));
  const visibleCount = computed(() => Math.max(1, Math.ceil(height() / ROW)));
  const visibleRows = computed(() => rows().slice(first(), first() + visibleCount()));
  const detail = computed<HL | null>(() => {
    const d = data()?.detail;
    return d && d.instrument?.symbol === selected() && d.interval === interval() ? d : null;
  });

  const validDecimal = (s: string) => s.trim() === "" || /^-?\d+(?:\.\d+)?$/.test(s.trim());

  const poll = async () => {
    if (disposed) return;
    if (pending) { again = true; return; }
    pending = true;
    try {
      const request = {
        owner,
        mode: mode(),
        detail: selected(),
        interval: interval(),
        search: search(),
        ...filters(),
        watchOnly: watchOnly(),
        sort: sort(),
        descending: descending(),
        minChangePct: validDecimal(minChange()) ? minChange().trim() : "",
        maxChangePct: validDecimal(maxChange()) ? maxChange().trim() : "",
        visible: selected() ? [] : visibleRows().map((r) => r.symbol),
        stats: visibleColumns().some((c) => statColumns.has(c.key)),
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
          layout.set(result.columns);
        }
        const saved: Record<string, { order: string[]; hidden: string[] }> = {};
        for (const group of ["hip3", "spot", "watch"]) {
          const value = result.marketColumns?.[group];
          if (value && Array.isArray(value.order) && Array.isArray(value.hidden)) saved[group] = value;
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
    mode(); selected(); interval(); search(); filters(); watchOnly(); sort(); descending(); minChange(); maxChange(); scrollY(); height(); visibleColumns();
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
    selected.set(symbol);
    syncDrawings();
    hyperRange.set(false);
    props.onDetailChange?.(true);
    displayName.set(data()?.displayNames?.[symbol] ?? "");
    alertPrice.set("");
    lowerTab.set("逐笔成交");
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
    alerts: () => lowerTab.set("价格预警"),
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
  const saveLayout = (next: { order: string[]; hidden: string[] }) => {
    const group = layoutGroup();
    if (group === "perp") {
      layout.set(next);
      void act("setting", { key: "columns", value: next });
      return;
    }
    marketLayouts.set({ ...marketLayouts(), [group]: next });
    const key = group === "hip3" ? "columnsHip3" : group === "spot" ? "columnsSpot" : "columnsWatch";
    void act("setting", { key, value: next });
  };
  const move = (key: string, delta: number) => {
    const order = arranged().map((c) => c.key);
    const i = order.indexOf(key), j = i + delta;
    if (i < 0 || j < 0 || j >= order.length) return;
    [order[i], order[j]] = [order[j], order[i]];
    saveLayout({ ...currentLayout(), order });
  };
  const sortBy = (key: string) => {
    if (key === "index" || key === "watch") return;
    const textual = ["symbol", "name", "exchange", "dex", "market", "category", "base", "quote", "canonical", "priceSource", "precision", "status"].includes(key);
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
    alert: (value) => {
      if (value != null) alertPrice.set(value);
      lowerTab.set("价格预警");
    },
    alerts: () => data()?.alerts ?? [],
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
        <Text class="w-10 text-xs text-[#f0f0f0]">{`${side}${i < 5 ? "一二三四五"[i] : String(i + 1)}`}</Text>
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
  const triggered = computed<HL[]>(() => (data()?.alerts ?? []).filter((a: HL) => a.status === "triggered"));

  const filterDefinitions = computed<{ key: FilterKey; label: string; options: { value: string; label: string }[] }[]>(() => {
    const m = data()?.markets ?? {};
    const simple = (values: unknown) => (Array.isArray(values) ? values.map((v) => ({ value: String(v), label: String(v) })) : []);
    if (mode() === "hip3") {
      return [
        {
          key: "dex", label: "DEX",
          options: (m.dexes ?? []).map((d: HL) => ({
            value: String(d.dex),
            label: `${d.dex}${d.fullName && d.fullName !== d.dex ? ` · ${d.fullName}` : ""}${d.active === false ? "（已移除）" : ""}`,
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
      {triggered().length > 0 ? (
        <View class="shrink-0 flex-row flex-wrap items-center gap-2 border-b border-border px-2 py-1">
          <Each of={triggered().slice(-3)} key={(a) => a.id}>
            {(a) => (
            <View class="flex-row items-center gap-1">
              <Text raw class="text-xs text-[#e8b04a]">{`预警：${a().symbol} ${a().basis === "last" ? "最新成交价" : "标记价"} ${a().compare} ${a().price}，触发价 ${a().triggeredPrice}`}</Text>
              <Button label="清除" size="sm" onPress={() => void act("deleteAlert", { id: a().id })} />
            </View>
            )}
          </Each>
        </View>
      ) : null}

      {selected() ? (
        <View class="relative min-h-0 flex-1 flex-row bg-background" accessibilityLabel="Hyperliquid合约详情">
          <View class="w-7 shrink-0 bg-sidebar">
            <View class="w-7 items-center py-2 bg-sidebar hover:bg-muted" accessibilityLabel="返回列表"
              onPress={backToList}>
              {"返回列表".split("").map((ch) => <Text class="text-sm text-sidebar-foreground" style={{ lineHeight: 18 }}>{ch}</Text>)}
            </View>
            {["分时图", "K线图", "资金费率", "持仓量", "合约资料", "价格预警"].map((tab) => {
              const active = () => tab === "分时图"
                ? lowerTab() === "逐笔成交" && interval() === "timeshare"
                : tab === "K线图" ? lowerTab() === "逐笔成交" && interval() !== "timeshare"
                : lowerTab() === tab;
              return (
                <View class={`w-7 items-center py-2 ${active() ? "bg-accent" : "bg-sidebar hover:bg-muted"}`}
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
                  {tab.split("").map((ch) => (
                    <Text class={`text-sm ${active() ? "text-accent-foreground" : "text-sidebar-foreground"}`} style={{ lineHeight: 18 }}>{ch}</Text>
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
                    <Text raw class={`text-xs ${interval() === i ? "text-[#d8d800]" : "text-[#c8c8c8]"}`}>{i === "timeshare" ? "分时" : i}</Text>
                  </View>
                ))}
                <View class="flex-1" />
                {interval() !== "timeshare" ? (
                  <Text class="shrink-0 text-xs text-[#c8c8c8]" onPress={() => void act("older", { symbol: selected(), interval: interval() })}>加载更早K线</Text>
                ) : null}
                <Text class={`shrink-0 px-1 text-xs ${data()?.live ? "text-muted-foreground" : "text-[#e8b04a]"}`}>{connection()}</Text>
              </View>
            </If>
            <If when={lowerTab() !== "逐笔成交"}>
              <View class="h-6 shrink-0 flex-row items-center gap-3 border-b border-[#402020] px-2">
                <Text raw class="text-xs text-[#d8d800]">{`${selectedMarket() === "spot" ? `${q().displaySymbol ?? selected()} [${selected()}]` : selected()}(Hyperliquid)`}</Text>
                <Text class="text-xs text-[#f0f0f0]">{selectedMarket() === "spot" && lowerTab() === "合约资料" ? "现货资料" : lowerTab()}</Text>
              </View>
              <Scroll class="min-h-0 flex-1">
                {              lowerTab() === "资金费率" ? (
                <View class="gap-1 p-2">
                  <Text class="text-xs text-muted-foreground">资金费率按 API 返回值换算为百分比。不同平台的结算周期可能不同。</Text>
                  {(detail()?.predictedFundings ?? []).map((p: HL) => (
                    <Metric label={`预测 ${p.venue}`} value={`${fmt(p.fundingPct, 4, "%")}　下次时间 ${utc(p.nextFundingTime, true)} UTC`} />
                  ))}
                  {(detail()?.funding ?? []).slice().reverse().map((f: HL) => (
                    <View class="flex-row gap-4">
                      <Text raw class="w-44 text-xs text-sidebar-foreground">{`${utc(f.time, true)} UTC`}</Text>
                      <Metric label="资金费率" value={fmt(f.fundingPct, 4, "%")} color={tone(f.fundingPct)} />
                      <Metric label="溢价原值" value={f.premium ?? "--"} />
                    </View>
                  ))}
                </View>
              ) : lowerTab() === "持仓量" ? (
                <View class="gap-1 p-2">
                  <Text class="text-xs text-muted-foreground">
                    {`本地每 ${Math.round((data()?.config?.oiIntervalMs ?? 60000) / 1000)} 秒采样一次。UTC 日初没有采样时，日增仓显示 --。`}
                  </Text>
                  {(detail()?.oiHistory ?? []).slice().reverse().slice(0, 120).map((o: HL) => (
                    <View class="flex-row gap-4">
                      <Text raw class="w-44 text-xs text-sidebar-foreground">{`${utc(o.time, true)} UTC`}</Text>
                      <Metric label="持仓量" value={fmt(o.openInterest, Number(q().szDecimals ?? 5))} />
                      <Metric label="标记价" value={price(o.markPx)} />
                    </View>
                  ))}
                </View>
              ) : lowerTab() === "合约资料" ? (
                <View class="gap-1 p-2">
                  <If when={selectedMarket() !== "perp"}>
                    <HyperMarketInfo detail={detail} />
                  </If>
                  <If when={selectedMarket() === "perp"}>
                  <Metric label="预言机价" value={price(q().oraclePx)} />
                  <Metric label="中间价" value={price(q().midPx)} />
                  <Metric label="溢价" value={fmt(q().premium, 4, "%")} />
                  <Metric label="持仓金额（按标记价估算）" value={fmt(q().oiNotional, 2)} />
                  <Metric label="保证金模式" value={detail()?.instrument?.marginMode ?? "--"} />
                  <Metric label="抵押币索引" value={detail()?.collateralToken == null ? "--" : String(detail()?.collateralToken)} />
                  <Metric label="保证金档位" value={detail()?.marginTable ? JSON.stringify(detail()?.marginTable) : "--"} />
                  </If>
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
              ) : (
                <View class="gap-2 p-2">
                  <View class="flex-row flex-wrap items-center gap-2">
                    <Button label={selectedMarket() === "spot" ? "现货参考价" : "标记价"} size="sm" selected={alertBasis() === "mark"} onPress={() => alertBasis.set("mark")} />
                    <Button label="最新成交价" size="sm" selected={alertBasis() === "last"} onPress={() => alertBasis.set("last")} />
                    <Button label="≥" size="sm" selected={alertCompare() === ">="} onPress={() => alertCompare.set(">=")} />
                    <Button label="≤" size="sm" selected={alertCompare() === "<="} onPress={() => alertCompare.set("<=")} />
                    <View class="w-40 flex-row"><Input value={alertPrice()} placeholder="触发价格" accessibilityLabel="Hyperliquid预警价格" onChange={(v) => alertPrice.set(v)} /></View>
                    <Button label="添加预警" size="sm" onPress={() => void act("addAlert", {
                      symbol: selected(), basis: alertBasis(), compare: alertCompare(), price: alertPrice().trim(),
                    })} />
                  </View>
                  <Each of={(data()?.alerts ?? []).filter((a: HL) => a.symbol === selected()) as HL[]} key={(a: HL) => a.id}>
                    {(a: () => HL) => (
                    <View class="flex-row items-center gap-2">
                      <Text raw class="text-xs text-foreground">{`${a().symbol} ${a().basis === "last" ? "最新成交价" : "标记价"} ${a().compare} ${a().price} · ${a().status === "active" ? "监控中" : "已触发"}`}</Text>
                      <Button label="删除" size="sm" onPress={() => void act("deleteAlert", { id: a().id })} />
                    </View>
                    )}
                  </Each>
                </View>
              )}
              </Scroll>
            </If>
          </View>

          <View class="w-80 shrink-0 flex-col border-l border-[#402020] bg-background" accessibilityLabel="Hyperliquid右侧行情"
            style={{ display: quotePanelOpen() ? "flex" : "none" }}>
            <View class="shrink-0 border border-[#c04040] px-1 pb-1">
              <View class="gap-1 py-1">
                <Text raw class="text-sm text-[#d8d800]" style={{ numberOfLines: 2 }}>{
                  selectedMarket() === "spot" ? `${q().displaySymbol ?? selected()} · Hyperliquid 现货`
                  : selectedMarket() === "hip3" ? `${selected()} · Hyperliquid HIP-3`
                  : `${selected()} · Hyperliquid 永续合约`
                }</Text>
                <View class="flex-row items-center justify-end gap-2">
                  <Text raw class="text-xs text-muted-foreground">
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
                  <Text raw class="text-xs text-muted-foreground">{`买一 ${price(q().bid)}　卖一 ${price(q().ask)}　价差 ${price(q().spread)}`}</Text>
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
                    <Text class="w-16 text-xs text-[#909090]">时间 UTC</Text>
                    <Text class="w-10 text-xs text-[#909090]">方向</Text>
                    <Text class="flex-1 text-right text-xs text-[#909090]">价格</Text>
                    <Text class="flex-1 text-right text-xs text-[#909090]">数量</Text>
                    <Text class="flex-1 text-right text-xs text-[#909090]">成交额</Text>
                  </View>
                  <Scroll class="min-h-0 flex-1">
                    {(detail()?.trades ?? []).map((tr: HL) => (
                      <View class="h-5 shrink-0 flex-row items-center">
                        <Text raw class="w-16 text-xs text-[#909090]">{utc(tr.time)}</Text>
                        <Text class={`w-10 text-xs ${tr.side === "B" ? "text-up" : tr.side === "A" ? "text-down" : "text-foreground"}`} style={{ fontSize: 10 }}>
                          {tr.side === "B" ? "主动买" : tr.side === "A" ? "主动卖" : "未知"}
                        </Text>
                        <Text raw class={`flex-1 text-right text-xs ${relativeTone(tr.price)}`}>{price(tr.price)}</Text>
                        <Text raw class={`flex-1 text-right text-xs ${tr.side === "B" ? "text-up" : tr.side === "A" ? "text-down" : "text-foreground"}`}>{fmt(tr.size, Number(q().szDecimals ?? 5))}</Text>
                        <Text raw class="flex-1 text-right text-xs text-[#d8d800]">{compact(tr.notional)}</Text>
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
          <View class="shrink-0 flex-row flex-wrap items-center gap-2 border-b border-border px-2 py-1">
            <View class="w-52 flex-row"><Input value={search()} placeholder="搜索合约" accessibilityLabel="搜索Hyperliquid合约" onChange={(v) => { search.set(v); resetScroll(); }} /></View>
            <Text class="text-xs text-muted-foreground">24h涨幅%</Text>
            <View class="w-20 flex-row"><Input value={minChange()} placeholder="最小值" accessibilityLabel="Hyperliquid最小涨幅" onChange={(v) => { minChange.set(v); resetScroll(); }} /></View>
            <Text class="text-xs text-muted-foreground">至</Text>
            <View class="w-20 flex-row"><Input value={maxChange()} placeholder="最大值" accessibilityLabel="Hyperliquid最大涨幅" onChange={(v) => { maxChange.set(v); resetScroll(); }} /></View>
            <Button label={data()?.showDelisted ? "隐藏已下架" : "显示已下架"} size="sm"
              onPress={() => void act("setting", { key: "showDelisted", value: !data()?.showDelisted })} />
            <Button label="回到首列" size="sm" onPress={() => horizontal?.scrollTo({ x: 0, animated: false })} />
            <Button label="列配置" size="sm" selected={showColumns()} onPress={() => showColumns.set(!showColumns())} />
            <Text raw class="text-xs text-muted-foreground">{`${rows().length} 个合约`}</Text>
          </View>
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
                  return d ? `${d.fullName ?? d.dex}　部署者 ${d.deployer ?? "—"}　共 ${d.count} 个合约` : "";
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
          {showColumns() ? (
            <Scroll class="h-44 shrink-0 border-b border-border">
              <View class="flex-row flex-wrap gap-1 p-2">
                {arranged().map((c) => (
                  <View class="w-64 flex-row items-center gap-1">
                    <View class="flex-1 flex-row">
                      <Button label={c.title} size="sm" selected={!currentLayout().hidden.includes(c.key)} disabled={c.key === "symbol"}
                        onPress={() => {
                          const hidden = currentLayout().hidden.includes(c.key)
                            ? currentLayout().hidden.filter((k) => k !== c.key)
                            : [...currentLayout().hidden, c.key];
                          saveLayout({ ...currentLayout(), hidden });
                        }} />
                    </View>
                    <Button label="←" accessibilityLabel={`左移 ${c.title}`} size="sm" onPress={() => move(c.key, -1)} />
                    <Button label="→" accessibilityLabel={`右移 ${c.title}`} size="sm" onPress={() => move(c.key, 1)} />
                  </View>
                ))}
                <Button label="恢复默认栏目" size="sm" onPress={() => {
                  const group = layoutGroup();
                  if (group === "perp") {
                    saveLayout({ order: defaultOrder(), hidden: ["markPx", "midPx", "oraclePx"] });
                  } else {
                    const defs = group === "hip3" ? hip3Columns : group === "spot" ? spotColumns : watchColumns;
                    saveLayout({
                      order: defs.map((c) => c.key),
                      hidden: group === "watch" ? [] : ["open", "high", "low", "previousClose", "weekChange", "monthChange"],
                    });
                  }
                }} />
              </View>
            </Scroll>
          ) : null}
          <View class="min-h-0 flex-1 flex-row">
            <Scroll horizontal scrollbar={false} class="min-h-0 min-w-0 flex-1" accessibilityLabel="Hyperliquid行情列表" ref={(r) => { horizontal = r; }}>
              <View class="min-h-0 flex-col" style={{ width: width(), minWidth: "100%", height: "100%" }}>
                <View class="shrink-0 flex-row border-b border-[#704819]" style={{ height: 28 }}>
                  {visibleColumns().map((c) => (
                    <View class="shrink-0 justify-center px-1 hover:bg-accent" style={{ width: c.width }}
                      accessibilityLabel={`Hyperliquid排序 ${c.title}`} onPress={() => sortBy(c.key)}>
                      <Text class="text-xs text-[#00c8c8]" style={{ numberOfLines: 1 }}>
                        {`${c.title}${sort() === c.key ? (descending() ? " ▼" : " ▲") : ""}`}
                      </Text>
                    </View>
                  ))}
                </View>
                <View class="min-h-0 flex-1" onLayout={(e) => {
                  if (height() !== e.bounds.size.height) height.set(e.bounds.size.height);
                }}>
                  <Scroll scrollbar={false} class="min-h-0 flex-1" accessibilityLabel="Hyperliquid合约行"
                    ref={(r) => { vertical = r; }}
                    onScroll={({ offset }) => { if (scrollY() !== offset.y) scrollY.set(offset.y); }}>
                    {first() > 0 ? <View style={{ height: first() * ROW }} /> : null}
                    <Each of={visibleRows()} key={(r) => r.symbol}>
                      {(r, i) => (
                      <View class={`shrink-0 flex-row items-center border-b border-[#181818] ${highlighted() === r().symbol ? "bg-[#173a5e] hover:bg-[#173a5e]" : "hover:bg-accent"}`}
                        style={{ height: ROW, cursor: "pointer" }} accessibilityLabel={`查看 Hyperliquid ${r().symbol}`}
                        accessibilityState={{ selected: highlighted() === r().symbol }}
                        onPress={(event) => pressRow(r().symbol, event?.clickCount)}
                        onContextMenu={(event) => {
                          const symbol = String(r().symbol);
                          const watched = !!r().watch;
                          highlighted.set(symbol);
                          void Menu.popup([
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
                            { label: "价格预警", onSelect: () => {
                              open(symbol);
                              highlighted.set(symbol);
                              lowerTab.set("价格预警");
                            } },
                            { label: "合约资料", onSelect: () => {
                              open(symbol);
                              highlighted.set(symbol);
                              lowerTab.set("合约资料");
                            } },
                            { type: "separator" },
                            { label: "刷新行情", onSelect: () => void act("refresh", { mode: mode() }) },
                          ], event.pagePosition);
                        }}>
                        <Each of={visibleColumns()} key={(c) => `${c.key}|${c.title}|${c.width}`}>
                          {(column) => {
                            const c = untracked(column);
                            return (
                          <View class="shrink-0 self-stretch justify-center px-1" style={{ width: c.width }}
                            onPress={c.key === "watch"
                              ? () => void act("watch", { symbol: r().symbol, enabled: !r().watch })
                              : c.key === "symbol" ? (event) => pressRow(r().symbol, event?.clickCount) : undefined}
                            accessibilityLabel={c.key === "watch" ? `Hyperliquid自选 ${r().symbol}`
                              : c.key === "symbol" ? `Hyperliquid代码 ${r().symbol}` : undefined}>
                            <Text raw
                              class={`text-xs ${c.kind === "text" ? "text-foreground" : ["last", "markPx", "change", "changePct"].includes(c.key) ? tone(r().change) : c.kind === "pct" || c.kind === "signed" ? tone(r()[c.key]) : "text-foreground"}`}
                              style={{ numberOfLines: 1, fontVariant: "tabular-nums" }}>
                              {cell(r(), c, first() + i())}
                            </Text>
                          </View>
                            );
                          }}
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
              : `列表涨跌以标记价和24小时参考价计算；周、月涨幅以 UTC 上一完整周期收盘价计算。资金费率为 API 原始费率。速涨 ${Math.round((data()?.config?.fastWindowMs ?? 60000) / 1000)} 秒，现涨 ${Math.round((data()?.config?.currentWindowMs ?? 300000) / 1000)} 秒，仅对已订阅逐笔的合约计算。`}
          </Text>
        </View>
      )}
    </View>
  );
}
