// SPDX-License-Identifier: GPL-3.0-only
import { batch, computed, effect, Scroll, signal, untracked, View } from "nsh";
import { Text } from "../ui/localized";
import { Core, type ScreenConditionDto, type ScreenResultDto, type ScreenRowDto } from "quantfalcon-native";
import {
  addSymbolsToWatchlist,
  contractCatalogStatus,
  loadLocalHistory,
  pageQuoteLimit,
  quoteRows,
  rememberBrowse,
  setChartBoardSymbols,
  setHistoryPeriod,
  setWorkspace,
  startLiveQuotes,
} from "../store";
import { Input } from "../ui/input";
import { language, tr } from "../i18n";

export type ScreenKind = "股票" | "期货";
export const STOCK_SCREEN = "股票条件筛选";
export const FUTURES_SCREEN = "期货条件筛选";

type Field = { name: string; unit: string };
const field = (name: string, unit = ""): Field => ({ name, unit });
const COMMON: Field[] = [
  field("涨幅", "%"), field("最新价"), field("涨跌"), field("振幅", "%"), field("开盘涨幅", "%"),
  field("成交量"), field("盘中速涨", "%"), field("周涨幅", "%"), field("月涨幅", "%"), field("委比", "%"),
  field("资金流向", "万"), field("五日涨幅", "%"), field("二十日涨幅", "%"), field("量比", "倍"),
  field("偏离MA5", "%"), field("偏离MA10", "%"), field("偏离MA20", "%"), field("偏离MA60", "%"),
];
const FIELDS: Record<ScreenKind, Field[]> = {
  股票: [...COMMON, field("成交额", "万"), field("涨停", "1 是 / 0 否"), field("跌停", "1 是 / 0 否")],
  期货: [
    ...COMMON, field("持仓量", "手"), field("日增仓", "手"), field("日增仓%", "%"), field("沉淀资金", "万"),
    field("投机度"), field("趋势度"), field("涨停", "1 是 / 0 否"), field("跌停", "1 是 / 0 否"),
  ],
};
const COMPARES: { value: string; label: string }[] = [
  { value: ">=", label: "≥" }, { value: ">", label: ">" }, { value: "<=", label: "≤" },
  { value: "<", label: "<" }, { value: "=", label: "=" }, { value: "区间", label: "区间" },
];

type SavedScreen = {
  scope: string;
  conditions: ScreenConditionDto[];
  any: boolean;
  keyword: string;
  excludeSt: boolean;
  formula: string;
};

const initial = (kind: ScreenKind): SavedScreen => ({
  scope: kind === "股票" ? "沪深京" : "主力合约",
  conditions: [],
  any: false,
  keyword: "",
  excludeSt: false,
  formula: "",
});
const memory: Partial<Record<ScreenKind, SavedScreen>> = {};

export function Chip(props: { label: string; name?: string; selected?: boolean; disabled?: boolean; onPress: () => void }) {
  return (
    <View
      class={`h-6 shrink-0 justify-center border px-2 ${props.selected ? "border-[#e8772e] bg-[#3a2c22]" : "border-[#3a3e46] bg-[#23262d] hover:bg-[#30343b] active:bg-[#454b55]"} ${props.disabled ? "opacity-40" : ""}`}
      accessibilityLabel={props.name ?? props.label}
      onPress={() => {
        if (!props.disabled) props.onPress();
      }}
    >
      <Text class={`text-xs ${props.selected ? "text-[#e8772e]" : "text-[#d0d0d0]"}`} style={{ numberOfLines: 1 }}>{props.label}</Text>
    </View>
  );
}

export function localizedWidth(key: string, title: string, width: number): number {
  if (language() === "zh-CN") return width;
  const needed = key === "name" ? 200 : Math.ceil(tr(title).length * 6.6) + 22;
  return Math.max(width, needed);
}

export function cellNumber(raw: string, digits = 2, suffix = ""): string {
  if (raw === "" || raw == null) return "----";
  const value = Number(raw);
  return Number.isFinite(value) ? `${value.toFixed(digits)}${suffix}` : "----";
}

export function cellTone(raw: string): string {
  if (raw === "" || raw == null) return "text-[#777777]";
  const value = Number(raw);
  return value > 0 ? "text-up" : value < 0 ? "text-down" : "text-foreground";
}

function describe(condition: ScreenConditionDto): string {
  if (condition.compare === "区间") return `${condition.field} ${condition.value} ~ ${condition.upper}`;
  const compare = COMPARES.find((item) => item.value === condition.compare)?.label ?? condition.compare;
  return `${condition.field} ${compare} ${condition.value}`;
}

const PAGE_SIZE = 40;
const BATCH_MS = 2500;

/** Conditional screening of 国内股票 or 期货. */
export function QuoteScreener(props: { kind: ScreenKind }) {
  const kind = props.kind;
  const start = memory[kind] ?? initial(kind);
  const scopes = signal<string[]>([start.scope]);
  const scope = signal(start.scope);
  const scopeOpen = signal(false);
  const conditions = signal<ScreenConditionDto[]>(start.conditions);
  const any = signal(start.any);
  const keyword = signal(start.keyword);
  const excludeSt = signal(start.excludeSt);
  const formula = signal(start.formula);
  const draftField = signal("涨幅");
  const draftCompare = signal(">=");
  const draftValue = signal("");
  const draftUpper = signal("");
  const fieldOpen = signal(false);
  const result = signal<ScreenResultDto | null>(null);
  const message = signal("");
  const page = signal(0);
  const sort = signal("涨幅");
  const descending = signal(true);
  const symbols = signal<string[]>([]);
  const scanning = signal(false);
  const scanAt = signal(0);
  let disposed = false;
  let sequence = 0;
  let scopeSequence = 0;
  let busy = false;
  let again = false;
  let scanTimer: ReturnType<typeof setTimeout> | null = null;
  let touched = false;

  const current = (): SavedScreen => ({
    scope: scope(),
    conditions: conditions(),
    any: any(),
    keyword: keyword(),
    excludeSt: excludeSt(),
    formula: formula(),
  });
  const watch = () => (scope() === "自选" ? quoteRows().map((row) => row.symbol) : []);
  const batchSize = () => Math.max(20, Math.min(180, pageQuoteLimit()));

  const run = async () => {
    if (disposed) return;
    if (busy) {
      again = true;
      return;
    }
    busy = true;
    again = false;
    const id = ++sequence;
    const state = untracked(current);
    try {
      const next = await Core.screenContracts(
        kind,
        state.scope,
        untracked(watch),
        state.conditions,
        state.any,
        state.keyword,
        state.excludeSt,
        state.formula,
        untracked(sort),
        untracked(descending),
      );
      if (!disposed && id === sequence) {
        batch(() => {
          result.set(next);
          message.set("");
          const last = Math.max(0, Math.ceil(next.rows.length / PAGE_SIZE) - 1);
          if (page() > last) page.set(last);
        });
      }
    } catch (error) {
      if (!disposed) message.set(String(error));
    } finally {
      busy = false;
      if (again && !disposed) void run();
    }
  };

  const visible = computed(() => (result()?.rows ?? []).slice(page() * PAGE_SIZE, (page() + 1) * PAGE_SIZE));
  const subscribeVisible = () => {
    const shown = visible().map((row) => row.symbol);
    const rest = symbols().filter((symbol) => !shown.includes(symbol));
    startLiveQuotes([...shown, ...rest].slice(0, batchSize()));
  };
  const stopScan = () => {
    if (scanTimer) clearTimeout(scanTimer);
    scanTimer = null;
    scanning.set(false);
  };
  const finishScan = () => {
    stopScan();
    void run().then(() => {
      if (!disposed && !scanning()) subscribeVisible();
    });
  };
  const scan = () => {
    stopScan();
    const list = symbols();
    if (list.length === 0) return;
    const size = batchSize();
    if (list.length <= size || !Core.quantfalconMarketAutostartAllowed()) {
      startLiveQuotes(list.slice(0, size));
      void run();
      return;
    }
    scanning.set(true);
    scanAt.set(0);
    const step = (at: number) => {
      if (disposed || !scanning()) return;
      if (at >= list.length) {
        finishScan();
        return;
      }
      scanAt.set(at);
      startLiveQuotes(list.slice(at, at + size));
      scanTimer = setTimeout(() => {
        void run();
        step(at + size);
      }, BATCH_MS);
    };
    step(0);
  };

  const loadScope = async () => {
    const id = ++scopeSequence;
    stopScan();
    page.set(0);
    try {
      const list = await Core.screenSymbols(kind, untracked(scope), untracked(watch));
      if (disposed || id !== scopeSequence) return;
      symbols.set(list);
      scan();
      void run();
    } catch (error) {
      if (!disposed) message.set(String(error));
    }
  };

  const apply = (next: Partial<SavedScreen>) => {
    touched = true;
    batch(() => {
      if (next.scope !== undefined) scope.set(next.scope);
      if (next.conditions !== undefined) conditions.set(next.conditions);
      if (next.any !== undefined) any.set(next.any);
      if (next.keyword !== undefined) keyword.set(next.keyword);
      if (next.excludeSt !== undefined) excludeSt.set(next.excludeSt);
      if (next.formula !== undefined) formula.set(next.formula);
      page.set(0);
    });
    memory[kind] = untracked(current);
    if (next.scope !== undefined) void loadScope();
    else void run();
  };

  const addCondition = () => {
    const raw = draftValue().trim();
    const upperRaw = draftUpper().trim();
    const value = Number(raw);
    const upper = draftCompare() === "区间" ? Number(upperRaw) : 0;
    if (!raw || !Number.isFinite(value)) {
      message.set("请输入筛选数值");
      return;
    }
    if (draftCompare() === "区间" && (!upperRaw || !Number.isFinite(upper) || upper < value)) {
      message.set("请输入不小于下限的区间上限");
      return;
    }
    const condition = { field: draftField(), compare: draftCompare(), value, upper };
    batch(() => {
      draftValue.set("");
      draftUpper.set("");
    });
    apply({ conditions: [...conditions(), condition] });
  };

  const presets: { label: string; conditions: [string, string, number][] }[] =
    kind === "股票"
      ? [
          { label: "涨幅超过3%", conditions: [["涨幅", ">=", 3]] },
          { label: "跌幅超过3%", conditions: [["涨幅", "<=", -3]] },
          { label: "涨停股", conditions: [["涨停", "=", 1]] },
          { label: "放量上涨", conditions: [["涨幅", ">", 0], ["量比", ">=", 2]] },
          { label: "站上20日线", conditions: [["偏离MA20", ">", 0]] },
        ]
      : [
          { label: "增仓上涨", conditions: [["涨幅", ">", 0], ["日增仓", ">", 0]] },
          { label: "增仓下跌", conditions: [["涨幅", "<", 0], ["日增仓", ">", 0]] },
          { label: "活跃合约", conditions: [["成交量", ">=", 100000]] },
          { label: "大幅波动", conditions: [["振幅", ">=", 3]] },
          { label: "涨停合约", conditions: [["涨停", "=", 1]] },
        ];

  const settingKey = `screener_${kind === "股票" ? "stock" : "futures"}`;
  const save = () => {
    void Core.saveSetting(settingKey, JSON.stringify(current()))
      .then(() => message.set("已保存筛选条件"))
      .catch((error) => message.set(String(error)));
  };
  const restore = async (quiet: boolean) => {
    try {
      const text = await Core.loadSetting(settingKey);
      if (disposed) return;
      if (!text) {
        if (!quiet) message.set("还没有保存的筛选条件");
        return;
      }
      const saved = { ...initial(kind), ...(JSON.parse(text) as Partial<SavedScreen>) };
      if (quiet && touched) return;
      const changed = saved.scope !== scope();
      batch(() => {
        scope.set(saved.scope);
        conditions.set(Array.isArray(saved.conditions) ? saved.conditions : []);
        any.set(Boolean(saved.any));
        keyword.set(saved.keyword ?? "");
        excludeSt.set(Boolean(saved.excludeSt));
        formula.set(saved.formula ?? "");
        page.set(0);
      });
      memory[kind] = untracked(current);
      if (changed) void loadScope();
      else void run();
    } catch (error) {
      if (!quiet && !disposed) message.set(String(error));
    }
  };

  effect(() => {
    contractCatalogStatus();
    untracked(() => {
      void Core.screenScopes(kind)
        .then((list) => {
          if (!disposed && list.length > 0) scopes.set(list);
        })
        .catch(() => {});
      void loadScope();
    });
  });
  if (!memory[kind]) void restore(true);

  effect(() => {
    let ticks = 0;
    const timer = setInterval(() => {
      ticks += 1;
      // Historical and formula screens read every contract's daily bars; refresh those less often.
      const state = untracked(current);
      const heavy = state.formula.trim() !== "" || state.conditions.some((condition) => ["五日涨幅", "二十日涨幅", "量比"].includes(condition.field) || condition.field.startsWith("偏离"));
      if (!heavy || ticks % 5 === 0) {
        if (!untracked(scanning)) void run();
      }
    }, 3000);
    return () => {
      clearInterval(timer);
      disposed = true;
      if (scanTimer) clearTimeout(scanTimer);
      scanTimer = null;
    };
  });

  const columns: { key: keyof ScreenRowDto; title: string; width: number; sort?: string }[] = [
    { key: "code", title: "代码", width: 88 },
    { key: "name", title: kind === "股票" ? "名称" : "合约名称", width: 140 },
    { key: "last", title: "最新", width: 84, sort: "最新价" },
    { key: "change", title: "涨跌", width: 80, sort: "涨跌" },
    { key: "changePct", title: "涨幅%", width: 84, sort: "涨幅" },
    { key: "amplitude", title: "振幅%", width: 80, sort: "振幅" },
    { key: "volume", title: "成交量", width: 100, sort: "成交量" },
    ...(kind === "期货"
      ? [
          { key: "openInterest" as const, title: "持仓量", width: 100, sort: "持仓量" },
          { key: "dailyInterest" as const, title: "日增仓", width: 90, sort: "日增仓" },
        ]
      : []),
    { key: "market", title: "市场", width: 80 },
  ];
  const cell = (row: ScreenRowDto, key: keyof ScreenRowDto): string => {
    switch (key) {
      case "last":
      case "change":
        return cellNumber(row[key], row.decimal);
      case "changePct":
      case "amplitude":
        return cellNumber(row[key], 2, "%");
      case "volume":
      case "openInterest":
      case "dailyInterest":
        return cellNumber(row[key], 0);
      default:
        return String(row[key] ?? "");
    }
  };
  const tone = (row: ScreenRowDto, key: keyof ScreenRowDto) => {
    if (key === "last") return row.last ? cellTone(row.change) : "text-[#777777]";
    if (key === "change" || key === "changePct" || key === "dailyInterest") return cellTone(row[key]);
    if (key === "name" || key === "code") return "text-[#d8d800]";
    return "text-foreground";
  };
  const open = (symbol: string) => {
    rememberBrowse(symbol);
    setChartBoardSymbols((result()?.rows ?? []).map((row) => row.symbol));
    setWorkspace("kline");
    setHistoryPeriod("日线");
    void loadLocalHistory(symbol);
  };
  const turn = (next: number) => {
    page.set(next);
    if (!scanning()) subscribeVisible();
  };
  const pageCount = () => Math.max(1, Math.ceil((result()?.rows.length ?? 0) / PAGE_SIZE));

  return (
    <View class="min-h-0 flex-1 flex-col bg-background" accessibilityLabel={kind === "股票" ? STOCK_SCREEN : FUTURES_SCREEN}>
      <View class="shrink-0 flex-col gap-1.5 border-b border-[#33373e] bg-[#1b1d22] p-2">
        <View class="flex-row flex-wrap items-center gap-1.5">
          <Text class="text-xs text-[#00c8c8]">{kind === "股票" ? STOCK_SCREEN : FUTURES_SCREEN}</Text>
          <Text class="text-xs text-[#b8bcc4]">范围</Text>
          <Chip label={`${scope()} ▾`} name="筛选范围" selected={scopeOpen()} onPress={() => scopeOpen.set(!scopeOpen())} />
          <View style={{ width: 170 }} class="flex-row">
            <Input plain value={keyword()} placeholder="代码或名称" accessibilityLabel="筛选代码或名称" onChange={(value) => apply({ keyword: value })} />
          </View>
          {kind === "股票" ? <Chip label={`${excludeSt() ? "☑" : "☐"} 排除ST`} name="排除ST" selected={excludeSt()} onPress={() => apply({ excludeSt: !excludeSt() })} /> : null}
          <Chip label={any() ? "满足任一条件" : "满足全部条件"} name="条件组合方式" onPress={() => apply({ any: !any() })} />
          <Chip label="保存条件" onPress={save} />
          <Chip label="读取条件" onPress={() => void restore(false)} />
          <Chip
            label="重置"
            name="重置筛选"
              onPress={() => apply(initial(kind))}
          />
        </View>
        <If when={scopeOpen()}>
          <Scroll class="border border-[#3a3e46] bg-[#202329] p-1" style={{ height: 150 }}>
            <View class="flex-row flex-wrap gap-1">
              {scopes().map((item) => (
                <Chip
                  label={item}
                  name={`筛选范围 ${item}`}
                  selected={scope() === item}
                  onPress={() => {
                    scopeOpen.set(false);
                    apply({ scope: item });
                  }}
                />
              ))}
            </View>
          </Scroll>
        </If>
        <View class="flex-row flex-wrap items-center gap-1.5">
          <Chip label={`${draftField()} ▾`} name="筛选字段" selected={fieldOpen()} onPress={() => fieldOpen.set(!fieldOpen())} />
          {COMPARES.map((item) => (
            <Chip label={item.label} name={`比较 ${item.label}`} selected={draftCompare() === item.value} onPress={() => draftCompare.set(item.value)} />
          ))}
          <View style={{ width: 90 }} class="flex-row">
            <Input plain value={draftValue()} placeholder={draftCompare() === "区间" ? "下限" : "数值"} accessibilityLabel="条件数值" onChange={draftValue.set} />
          </View>
          <If when={draftCompare() === "区间"}>
            <View style={{ width: 90 }} class="flex-row">
              <Input plain value={draftUpper()} placeholder="上限" accessibilityLabel="条件上限" onChange={draftUpper.set} />
            </View>
          </If>
          <Text class="text-xs text-[#b8bcc4]">{FIELDS[kind].find((item) => item.name === draftField())?.unit ?? ""}</Text>
          <Chip label="添加条件" onPress={addCondition} />
        </View>
        <If when={fieldOpen()}>
          <View class="flex-row flex-wrap gap-1 border border-[#3a3e46] bg-[#202329] p-1">
            {FIELDS[kind].map((item) => (
              <Chip
                label={item.name}
                name={`字段 ${item.name}`}
                selected={draftField() === item.name}
                onPress={() => {
                  draftField.set(item.name);
                  fieldOpen.set(false);
                }}
              />
            ))}
          </View>
        </If>
        <View class="flex-row flex-wrap items-center gap-1.5">
          <Text class="text-xs text-[#b8bcc4]">常用</Text>
          {presets.map((preset) => (
            <Chip
              label={preset.label}
              name={`常用 ${preset.label}`}
              onPress={() =>
                apply({
                  any: false,
                  conditions: preset.conditions.map(([name, compare, value]) => ({ field: name, compare, value, upper: 0 })),
                })
              }
            />
          ))}
          <View style={{ width: 300 }} class="flex-row">
            <Input plain value={formula()} placeholder="可选：日线公式，如 CLOSE>MA(CLOSE,20)" accessibilityLabel="筛选公式" onChange={formula.set} />
          </View>
          <Chip label="执行筛选" onPress={() => { page.set(0); void run(); }} />
        </View>
        <If when={conditions().length > 0}>
          <View class="flex-row flex-wrap items-center gap-1.5">
            <Text class="text-xs text-[#b8bcc4]">已选条件</Text>
            {conditions().map((condition, index) => (
              <Chip
                label={`${describe(condition)} ×`}
                name={`删除条件 ${index + 1}`}
                selected
                onPress={() => apply({ conditions: conditions().filter((_, at) => at !== index) })}
              />
            ))}
            <Chip label="清除条件" onPress={() => apply({ conditions: [] })} />
          </View>
        </If>
      </View>

      <View class="h-7 shrink-0 flex-row items-center gap-2 border-b border-[#33373e] px-2">
        <Text class="min-w-0 flex-1 text-xs text-[#b8bcc4]" style={{ numberOfLines: 1 }}>
          {message() ||
            (result()
              ? `共 ${result()!.total} 个，已有行情 ${result()!.quoted} 个，符合 ${result()!.matched} 个${result()!.matched > result()!.rows.length ? `（显示前 ${result()!.rows.length} 个）` : ""}${result()!.missing > 0 ? `，${result()!.missing} 个缺少条件所需数据` : ""}`
              : "加载中…")}
        </Text>
        <If when={scanning()}>
          <Text class="text-xs text-[#e8772e]">{`正在获取行情 ${Math.min(symbols().length, scanAt() + batchSize())}/${symbols().length}`}</Text>
        </If>
        <Chip label={scanning() ? "停止获取" : "获取全部行情"} onPress={() => (scanning() ? finishScan() : scan())} />
        <Chip
          label="结果加入自选"
          disabled={(result()?.rows.length ?? 0) === 0}
          onPress={() => void addSymbolsToWatchlist((result()?.rows ?? []).map((row) => row.symbol))}
        />
        <Chip label="上一页" name="筛选上一页" disabled={page() === 0} onPress={() => turn(page() - 1)} />
        <Text class="text-xs text-[#b8bcc4]">{`${page() + 1}/${pageCount()}`}</Text>
        <Chip label="下一页" name="筛选下一页" disabled={page() + 1 >= pageCount()} onPress={() => turn(page() + 1)} />
      </View>

      <Scroll horizontal class="min-h-0 flex-1" scrollbar={false}>
        <View class="min-h-0 flex-col" style={{ minWidth: "100%", height: "100%" }}>
          <View class="h-6 shrink-0 flex-row border-b border-[#704819]">
            {columns.map((column) => (
              <View
                class="h-6 shrink-0 justify-center px-1"
                style={{ width: localizedWidth(column.key, column.title, column.width) }}
                accessibilityLabel={`排序 ${column.title}`}
                onPress={() => {
                  if (!column.sort) return;
                  if (sort() === column.sort) descending.set(!descending());
                  else {
                    sort.set(column.sort);
                    descending.set(true);
                  }
                  page.set(0);
                  void run();
                }}
              >
                <Text class="text-xs text-[#00c8c8]">{`${column.title}${column.sort && sort() === column.sort ? (descending() ? " ↓" : " ↑") : ""}`}</Text>
              </View>
            ))}
          </View>
          <Scroll class="min-h-0 flex-1" accessibilityLabel="筛选结果">
            <If when={result() !== null && visible().length === 0}>
              <Text class="px-3 py-6 text-xs text-muted-foreground">没有符合条件的合约</Text>
            </If>
            {visible().map((row) => (
              <View class="h-6 shrink-0 flex-row items-center border-b border-[#24262b] hover:bg-accent active:bg-[#3c4654]" accessibilityLabel={`筛选结果 ${row.symbol}`} onPress={() => open(row.symbol)}>
                {columns.map((column) => (
                  <View class="shrink-0 px-1" style={{ width: localizedWidth(column.key, column.title, column.width) }}>
                    <Text class={`text-xs ${tone(row, column.key)}`} style={{ numberOfLines: 1 }}>{cell(row, column.key)}</Text>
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
