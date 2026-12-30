// SPDX-License-Identifier: GPL-3.0-only
// Shared parts of the Hyperliquid funding, open-interest and contract-info pages.
import { computed, effect, Scroll, signal, untracked, View, type JSX, type ScrollRef } from "nsh";
import { Core } from "quantfalcon-native";
import { tr } from "../i18n";
import { Text } from "../ui/localized";
import { utc, type HL } from "./hyperliquid-chart";
import { HISTORY_RANGES, type HistoryRange } from "./hyperliquid-info-format";

const LINE = "border-[#402020]";
const ROW = 22;

export type Detail = () => HL | null;

export function contractTitle(symbol: string): string {
  return symbol.includes(":")
    ? `${symbol} · Hyperliquid HIP-3`
    : tr("{0} · Hyperliquid 永续合约").replace("{0}", symbol);
}

export const collateralName = (detail: HL | null): string => String(detail?.collateralName ?? "--");

export const leverage = (value: unknown): string => value === null || value === undefined || value === "" ? "--" : `${value}x`;

/** Title bar with the time of the last market update. */
export function PageHeader(props: { symbol: string; page: string; detail: Detail }) {
  const quality = () => props.detail()?.infoQuality ?? {};
  const updated = () => props.detail()?.infoUpdatedAtMs;
  const stale = () => !!props.detail() && quality().isStale === true;
  return (
    <View class={`h-6 shrink-0 flex-row items-center gap-3 overflow-hidden border-b ${LINE} px-2`}>
      <Text raw class="shrink-0 text-xs text-[#d8d800]" style={{ numberOfLines: 1 }}>{contractTitle(props.symbol)}</Text>
      <Text class="shrink-0 text-xs text-[#f0f0f0]" style={{ numberOfLines: 1 }}>{props.page}</Text>
      <View class="flex-1" />
      <Text class="shrink-0 text-xs text-[#909090]" style={{ numberOfLines: 1 }}>数据更新时间</Text>
      <Text raw class={`shrink-0 text-xs ${stale() ? "text-[#e8b04a]" : "text-[#c8c8c8]"}`}
        style={{ numberOfLines: 1, fontVariant: "tabular-nums" }}>
        {`${utc(updated(), true)} UTC${stale() ? `  ${tr("数据已过期")}` : ""}`}
      </Text>
    </View>
  );
}

/** Contract summary shared by the funding and open-interest pages. */
export function ContractSummary(props: { symbol: string; detail: Detail }) {
  const dex = () => {
    const d = props.detail();
    if (!d) return "--";
    return d.dexInfo?.dex || d.instrument?.key?.dex || "主市场";
  };
  const items: { label: string; value: () => string }[] = [
    { label: "合约代码", value: () => props.symbol },
    { label: "市场类型", value: () => props.symbol.includes(":") ? "HIP-3 合约" : "永续合约" },
    { label: "DEX", value: dex },
    { label: "保证金币种", value: () => collateralName(props.detail()) },
    { label: "最大杠杆", value: () => leverage(props.detail()?.instrument?.maxLeverage) },
  ];
  return (
    <View class={`shrink-0 flex-row flex-wrap items-center gap-x-5 border-b ${LINE} px-2 py-1`}>
      {items.map((item) => (
        <View class="flex-row items-center gap-1.5">
          <Text class="text-xs text-[#909090]">{item.label}</Text>
          <Text raw class="text-xs text-[#00c8c8]">{tr(item.value())}</Text>
        </View>
      ))}
    </View>
  );
}

export interface MetricItem {
  label: () => string;
  value: () => string;
  tone?: () => string;
}

export function MetricStrip(props: { items: MetricItem[] }) {
  return (
    <View class={`shrink-0 flex-row flex-wrap border-b ${LINE}`}>
      {props.items.map((item) => (
        <View class="flex-1 gap-0.5 border-r border-[#262626] px-2 py-1" style={{ minWidth: 150 }}>
          <Text class="text-xs text-[#909090]" style={{ numberOfLines: 1 }}>{item.label()}</Text>
          <Text raw class={`text-sm ${item.tone?.() ?? "text-[#f0f0f0]"}`}
            style={{ numberOfLines: 1, fontVariant: "tabular-nums" }}>{tr(item.value())}</Text>
        </View>
      ))}
    </View>
  );
}

export function SectionTitle(props: { title: string; note?: string; children?: JSX.Element }) {
  return (
    <View class={`h-6 shrink-0 flex-row items-center gap-3 overflow-hidden border-b ${LINE} px-2`}>
      <Text class="shrink-0 text-xs text-[#d8d800]" style={{ numberOfLines: 1 }}>{props.title}</Text>
      <Text raw class="min-w-0 flex-1 text-xs text-[#909090]" style={{ numberOfLines: 1 }}>{props.note ?? ""}</Text>
      {props.children}
    </View>
  );
}

export function RangeTabs(props: { value: HistoryRange; onChange: (range: HistoryRange) => void }) {
  return (
    <View class="shrink-0 flex-row items-center">
      {HISTORY_RANGES.map((range) => (
        <View class={`h-5 items-center justify-center px-2 ${props.value === range.id ? "bg-accent" : "hover:bg-accent"}`}
          accessibilityLabel={`Hyperliquid历史范围 ${range.label}`}
          accessibilityState={{ selected: props.value === range.id }}
          onPress={() => props.onChange(range.id)}>
          <Text class={`text-xs ${props.value === range.id ? "text-[#d8d800]" : "text-[#c8c8c8]"}`}>{range.label}</Text>
        </View>
      ))}
    </View>
  );
}

export interface HistoryColumn {
  title: () => string;
  value: (row: HL) => string;
  tone?: (row: HL) => string;
}

/** Fixed-height rows, newest first. Only the visible part is mounted. */
export function HistoryTable(props: {
  label: string;
  columns: HistoryColumn[];
  rows: () => HL[];
  empty: string;
  /** Changing it scrolls back to the newest row. */
  resetKey: string;
  onEnd?: () => void;
}) {
  const top = signal(0);
  const height = signal(400);
  let scroll: ScrollRef | undefined;
  const first = computed(() => Math.max(0, Math.min(Math.floor(top() / ROW), props.rows().length - 1)));
  const visible = computed(() => props.rows().slice(first(), first() + Math.ceil(height() / ROW) + 1));
  effect(() => {
    void props.resetKey;
    untracked(() => {
      top.set(0);
      scroll?.scrollTo({ y: 0, animated: false });
    });
  });
  const cellClass = (index: number) => `min-w-0 flex-1 text-xs ${index === 0 ? "" : "text-right"}`;
  return (
    <View class="min-h-0 flex-1" accessibilityLabel={props.label}>
      <View class="shrink-0 flex-row items-center gap-3 border-b border-[#704819] pl-2 pr-4" style={{ height: ROW }}>
        {props.columns.map((column, index) => (
          <Text class={`${cellClass(index)} text-[#00c8c8]`} style={{ numberOfLines: 1 }}>{column.title()}</Text>
        ))}
      </View>
      <View class="min-h-0 flex-1" onLayout={(e) => {
        if (height() !== e.bounds.size.height) height.set(e.bounds.size.height);
      }}>
        <Scroll class="min-h-0 flex-1" ref={(r) => { scroll = r; }}
          onScroll={({ offset }) => {
            if (top() !== offset.y) top.set(offset.y);
            if (offset.y > 0 && offset.y + height() >= (props.rows().length - 5) * ROW) props.onEnd?.();
          }}>
          <If when={first() > 0}><View class="shrink-0" style={{ height: first() * ROW }} /></If>
          <Each of={visible()} key={(row) => row.time}>
            {(row) => (
              <View class="shrink-0 flex-row items-center gap-3 border-b border-[#181818] pl-2 pr-4 hover:bg-accent" style={{ height: ROW }}>
                {props.columns.map((column, index) => (
                  <Text raw class={`${cellClass(index)} ${column.tone?.(row()) ?? "text-foreground"}`}
                    style={{ numberOfLines: 1, fontVariant: "tabular-nums" }}>{tr(column.value(row()))}</Text>
                ))}
              </View>
            )}
          </Each>
          <If when={first() + visible().length < props.rows().length}>
            <View class="shrink-0" style={{ height: (props.rows().length - first() - visible().length) * ROW }} />
          </If>
          <If when={props.rows().length === 0}>
            <Text raw class="px-2 py-3 text-xs text-[#909090]">{props.empty}</Text>
          </If>
        </Scroll>
      </View>
    </View>
  );
}

/** Poll one history action for the selected contract and range. */
export function createHistory(
  action: "fundingHistory" | "oiHistory",
  symbol: () => string,
  range: () => HistoryRange,
  everyMs: number,
) {
  const info = signal<HL | null>(null);
  const rows = signal<HL[]>([]);
  const error = signal("");
  const loadingOlder = signal(false);
  let request = 0;
  let pending = false;
  let last = 0;
  let disposed = false;

  const load = async (older = false) => {
    const coin = symbol();
    if (disposed || pending || !coin) return;
    const id = request;
    pending = true;
    last = Date.now();
    if (older) loadingOlder.set(true);
    try {
      const raw = await Core.hyperliquid(action, JSON.stringify({
        symbol: coin, range: range(), older, revision: info()?.revision ?? "",
      }));
      if (disposed || id !== request) return;
      const next = JSON.parse(raw);
      if (Array.isArray(next.rows)) rows.set(next.rows);
      info.set({ ...next, rows: null });
      error.set(next.error ? String(next.error) : "");
      if (!next.loading) loadingOlder.set(false);
    } catch (e) {
      if (disposed || id !== request) return;
      error.set(String(e));
      loadingOlder.set(false);
    } finally {
      if (id === request) pending = false;
    }
  };

  effect(() => {
    symbol(); range();
    untracked(() => {
      // Answers for the previous contract or range are dropped.
      request++;
      pending = false;
      info.set(null);
      rows.set([]);
      error.set("");
      loadingOlder.set(false);
      void load();
    });
  });
  effect(() => {
    const timer = setInterval(() => {
      if (untracked(info)?.loading || Date.now() - last >= everyMs) untracked(() => void load());
    }, 1000);
    return () => {
      disposed = true;
      clearInterval(timer);
    };
  });

  return {
    info: () => info(),
    rows: () => rows(),
    error: () => error(),
    loading: () => loadingOlder() || info() === null && !error() || info()?.loading === true,
    loadOlder: () => {
      if (range() === "all" && !info()?.complete && !info()?.loading && !loadingOlder()) void load(true);
    },
  };
}
