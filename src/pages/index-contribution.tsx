// SPDX-License-Identifier: GPL-3.0-only
import { computed, effect, Scroll, signal, untracked, View } from "nsh";
import { Text } from "../ui/localized";
import { Core, type IndexConstituentsDto, type ScreenRowDto } from "quantfalcon-native";
import {
  chartLiveSymbols,
  contractCatalogStatus,
  currentWorkspace,
  klineSymbol,
  setChartExtraSymbols,
  loadLocalHistory,
  pageQuoteLimit,
  rememberBrowse,
  setChartBoardSymbols,
  startLiveQuotes,
} from "../store";
import { cellNumber, cellTone, Chip, localizedWidth } from "./quote-screener";

const opened = signal(false);

const PAGE_SIZE = 30;
type SortKey = "contribution" | "changePct" | "weight" | "last" | "volume";

const num = (raw: string) => (raw === "" ? Number.NaN : Number(raw));

function IndexTable(props: { symbol: string }) {
  const symbol = props.symbol;
  const data = signal<IndexConstituentsDto | null>(null);
  const sort = signal<SortKey>("contribution");
  const descending = signal(true);
  const filter = signal<"全部" | "上涨" | "下跌">("全部");
  const page = signal(0);
  let disposed = false;
  let busy = false;
  let scanTimer: ReturnType<typeof setTimeout> | null = null;
  let scanning = false;

  const rows = computed(() => {
    const list = (data()?.rows ?? []).filter((row) => {
      if (filter() === "全部") return true;
      const change = num(row.changePct);
      return filter() === "上涨" ? change > 0 : change < 0;
    });
    const key = sort();
    const direction = descending() ? -1 : 1;
    const value = (row: ScreenRowDto) => {
      if (key === "contribution") {
        const points = num(row.contribution);
        return Number.isFinite(points) ? points : num(row.contributionPct);
      }
      return num(row[key]);
    };
    return [...list].sort((a, b) => {
      const x = value(a);
      const y = value(b);
      if (!Number.isFinite(x)) return Number.isFinite(y) ? 1 : 0;
      if (!Number.isFinite(y)) return -1;
      return (x - y) * direction;
    });
  });
  const visible = computed(() => rows().slice(page() * PAGE_SIZE, (page() + 1) * PAGE_SIZE));
  const breadth = computed(() => {
    let up = 0;
    let down = 0;
    let flat = 0;
    let sum = 0;
    let counted = 0;
    for (const row of data()?.rows ?? []) {
      const change = num(row.changePct);
      if (Number.isFinite(change)) {
        if (change > 0) up += 1;
        else if (change < 0) down += 1;
        else flat += 1;
      }
      const contribution = num(row.contribution);
      if (Number.isFinite(contribution)) {
        sum += contribution;
        counted += 1;
      }
    }
    return { up, down, flat, sum, counted };
  });

  const limit = () => Math.max(20, Math.min(160, pageQuoteLimit() - 10));
  const subscribe = (list: string[]) => {
    if (disposed || klineSymbol() !== symbol) return;
    setChartExtraSymbols({ symbol, list });
    startLiveQuotes(chartLiveSymbols(symbol));
  };
  const subscribeVisible = () => {
    const shown = visible().map((row) => row.symbol);
    const rest = (data()?.rows ?? []).map((row) => row.symbol).filter((item) => !shown.includes(item));
    subscribe([...shown, ...rest].slice(0, limit()));
  };

  const refresh = async () => {
    if (busy || disposed) return;
    busy = true;
    try {
      const next = await Core.indexConstituents(symbol);
      if (!disposed) data.set(next);
    } catch {
      // Keep the rows already shown.
    } finally {
      busy = false;
    }
  };

  const scan = () => {
    const all = (data()?.rows ?? []).map((row) => row.symbol);
    const size = limit();
    if (all.length <= size || !Core.quantfalconMarketAutostartAllowed()) {
      subscribeVisible();
      return;
    }
    scanning = true;
    let at = 0;
    const step = () => {
      if (disposed) return;
      if (at >= all.length) {
        scanning = false;
        void refresh().then(() => {
          if (!disposed && !scanning) subscribeVisible();
        });
        return;
      }
      subscribe(all.slice(at, at + size));
      at += size;
      scanTimer = setTimeout(() => {
        void refresh();
        step();
      }, 2500);
    };
    step();
  };

  effect(() => {
    void refresh().then(() => {
      if (!disposed) scan();
    });
    const timer = setInterval(() => void refresh(), 2000);
    return () => {
      disposed = true;
      clearInterval(timer);
      if (scanTimer) clearTimeout(scanTimer);
      setChartExtraSymbols(null, symbol);
      if (klineSymbol() === symbol && currentWorkspace() === "kline") startLiveQuotes(chartLiveSymbols(symbol));
    };
  });

  const columns: { key: SortKey | "code" | "name" | "contributionPct"; title: string; width: number }[] = [
    { key: "code", title: "代码", width: 84 },
    { key: "name", title: "名称", width: 130 },
    { key: "last", title: "最新", width: 84 },
    { key: "changePct", title: "涨幅%", width: 80 },
    { key: "weight", title: "权重%", width: 76 },
    { key: "contribution", title: "贡献点数", width: 84 },
    { key: "contributionPct", title: "贡献%", width: 80 },
    { key: "volume", title: "成交量", width: 100 },
  ];
  const text = (row: ScreenRowDto, key: (typeof columns)[number]["key"]) => {
    switch (key) {
      case "code":
      case "name":
        return row[key];
      case "last":
        return cellNumber(row.last, row.decimal);
      case "changePct":
        return cellNumber(row.changePct, 2, "%");
      case "weight":
        return cellNumber(row.weight, 2);
      case "contribution":
        return cellNumber(row.contribution, 2);
      case "contributionPct":
        return cellNumber(row.contributionPct, 3);
      case "volume":
        return cellNumber(row.volume, 0);
    }
  };
  const tone = (row: ScreenRowDto, key: (typeof columns)[number]["key"]) => {
    if (key === "code" || key === "name") return "text-[#d8d800]";
    if (key === "last") return row.last ? cellTone(row.change) : "text-[#777777]";
    if (key === "changePct" || key === "contribution" || key === "contributionPct") return cellTone(row[key]);
    return "text-foreground";
  };
  const turn = (next: number) => {
    page.set(next);
    if (!scanning) subscribeVisible();
  };
  const pageCount = () => Math.max(1, Math.ceil(rows().length / PAGE_SIZE));

  return (
    <View class="min-h-0 flex-1 flex-col">
      <View class="min-h-7 shrink-0 flex-row flex-wrap items-center px-2 py-0.5" style={{ gap: 8 }}>
        <Text class="shrink-0 text-xs text-[#00c8c8]">{`${data()?.name ?? ""} 成分贡献度`}</Text>
        <Text class="shrink-0 text-xs text-[#b8bcc4]">{`共 ${data()?.rows.length ?? 0}`}</Text>
        <Text class="shrink-0 text-xs text-up">{`上涨 ${breadth().up}`}</Text>
        <Text class="shrink-0 text-xs text-down">{`下跌 ${breadth().down}`}</Text>
        <Text class="shrink-0 text-xs text-[#b8bcc4]">{`平盘 ${breadth().flat}`}</Text>
        <Text class="shrink-0 text-xs text-[#b8bcc4]">{`合计贡献 ${breadth().counted ? breadth().sum.toFixed(2) : "----"} 点`}</Text>
        <Text class="min-w-0 flex-1 text-xs text-[#808080]" style={{ numberOfLines: 1 }}>{data()?.note ?? ""}</Text>
        {(["全部", "上涨", "下跌"] as const).map((item) => (
          <Chip label={item} name={`成分 ${item}`} selected={filter() === item} onPress={() => { filter.set(item); turn(0); }} />
        ))}
        <Chip label="上一页" name="成分上一页" disabled={page() === 0} onPress={() => turn(page() - 1)} />
        <Text class="text-xs text-[#b8bcc4]">{`${page() + 1}/${pageCount()}`}</Text>
        <Chip label="下一页" name="成分下一页" disabled={page() + 1 >= pageCount()} onPress={() => turn(page() + 1)} />
        <Chip label="收起" name="收起成分贡献度" onPress={() => opened.set(false)} />
      </View>
      <Scroll horizontal class="min-h-0 flex-1" scrollbar={false}>
        <View class="min-h-0 flex-col" style={{ minWidth: "100%", height: "100%" }}>
          <View class="h-5 shrink-0 flex-row border-b border-[#33373e]">
            {columns.map((column) => (
              <View
                class="shrink-0 justify-center px-1"
                style={{ width: localizedWidth(column.key, column.title, column.width) }}
                accessibilityLabel={`成分排序 ${column.title}`}
                onPress={() => {
                  if (column.key === "code" || column.key === "name") return;
                  const key: SortKey = column.key === "contributionPct" ? "contribution" : column.key;
                  if (sort() === key) descending.set(!descending());
                  else {
                    sort.set(key);
                    descending.set(true);
                  }
                  turn(0);
                }}
              >
                <Text class="text-xs text-[#00c8c8]">{`${column.title}${sort() === column.key ? (descending() ? " ↓" : " ↑") : ""}`}</Text>
              </View>
            ))}
          </View>
          <Scroll class="min-h-0 flex-1" accessibilityLabel="指数成分列表">
            {visible().map((row) => (
              <View
                class="h-5 shrink-0 flex-row items-center hover:bg-accent active:bg-[#3c4654]"
                accessibilityLabel={`成分 ${row.symbol}`}
                onPress={() => {
                  rememberBrowse(row.symbol);
                  setChartBoardSymbols(untracked(rows).map((item) => item.symbol));
                  void loadLocalHistory(row.symbol);
                }}
              >
                {columns.map((column) => (
                  <View class="shrink-0 px-1" style={{ width: localizedWidth(column.key, column.title, column.width) }}>
                    <Text class={`text-xs ${tone(row, column.key)}`} style={{ numberOfLines: 1 }}>{text(row, column.key)}</Text>
                  </View>
                ))}
              </View>
            ))}
          </Scroll>
        </View>
      </Scroll>
    </View>
  );
}

/** Below an index chart: a bar that opens the table of its constituents. */
export function IndexContribution() {
  const symbol = computed(() => {
    contractCatalogStatus();
    const current = klineSymbol();
    try {
      return current && Core.hasIndexConstituents(current) ? current : "";
    } catch {
      return "";
    }
  });
  // One table per index: switching indexes mounts a new one.
  return (
    <If when={symbol() !== ""}>
      <View class="shrink-0 flex-col border-t border-[#33373e] bg-background" style={{ height: opened() ? 230 : 22 }} accessibilityLabel="指数成分贡献度">
        <If when={opened()}>
          <Each of={[symbol()]} key={(item) => item}>{(item) => <IndexTable symbol={untracked(item)} />}</Each>
        </If>
        <If when={!opened()}>
          <View class="h-full flex-row items-center px-2 hover:bg-[#30343b] active:bg-[#454b55]" accessibilityLabel="展开成分贡献度" onPress={() => opened.set(true)}>
            <Text class="text-xs text-[#00c8c8]">成分贡献度 ▴</Text>
          </View>
        </If>
      </View>
    </If>
  );
}
