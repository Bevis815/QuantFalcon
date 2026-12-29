// SPDX-License-Identifier: GPL-3.0-only
import { List, Scroll, signal, View, type ListRef } from "nsh";
import { Text } from "../ui/localized";
import { Input } from "../ui/input";
import {
  clockText,
  filterTrades,
  parseClock,
  SLICE_KINDS,
  sliceTrades,
  type CountedVolume,
  type SessionTrade,
  type TradeFilter,
  type TradeSlice,
} from "./tick-trades";

const RECENT_TRADES = 1200;
const MEASURES = ["现手", "增减仓"];
const SIDES = ["综合", "主动买", "主动卖"];
const KINDS = ["全部", "多开", "空开", "双开", "多平", "空平", "双平", "多换", "空换"];
const PAGES = ["大单筛选", "切片分析"] as const;
const SLICE_COLUMN = 82;

type Source = { name: string; decimals: number; settlement: number; trades: SessionTrade[] };

const open = signal(false);
const source = signal<Source>({ name: "", decimals: 0, settlement: 0, trades: [] });
const wholeDay = signal(false);
const page = signal<(typeof PAGES)[number]>("大单筛选");
const menu = signal("");
const fromDraft = signal("");
const toDraft = signal("");
const measure = signal("现手");
const threshold = signal("1");
const side = signal("综合");
const kind = signal("全部");
const interval = signal("1");
const shown = signal<SessionTrade[]>([]);
const slices = signal<TradeSlice[]>([]);
let table: ListRef | null = null;

function candidates(): SessionTrade[] {
  const trades = source().trades;
  return wholeDay() ? trades : trades.slice(-RECENT_TRADES);
}

function resetRange() {
  const trades = candidates();
  fromDraft.set(trades.length > 0 ? clockText(trades[0]!.timeUnix) : "");
  toDraft.set(trades.length > 0 ? clockText(trades[trades.length - 1]!.timeUnix) : "");
}

function runStatistics() {
  menu.set("");
  setTimeout(() => table?.scrollToEnd(), 0);
  // An unreadable clock falls back to the loaded range.
  const trades = candidates();
  if (trades.length > 0 && parseClock(fromDraft()) == null) fromDraft.set(clockText(trades[0]!.timeUnix));
  if (trades.length > 0 && parseClock(toDraft()) == null) toDraft.set(clockText(trades[trades.length - 1]!.timeUnix));
  const base: TradeFilter = {
    from: fromDraft(),
    to: toDraft(),
    measure: measure() === "增减仓" ? "增减仓" : "现手",
    threshold: Number(threshold()) || 0,
    side: "综合",
    kind: "全部",
  };
  if (page() === "切片分析") {
    const rows = filterTrades(trades, base);
    shown.set(rows);
    slices.set(sliceTrades(rows, Number(interval())));
    return;
  }
  shown.set(filterTrades(trades, { ...base, side: side() as TradeFilter["side"], kind: kind() }));
}

export function openTickAnalysis(next: Source) {
  source.set(next);
  wholeDay.set(false);
  page.set("大单筛选");
  measure.set("现手");
  threshold.set("1");
  side.set("综合");
  kind.set("全部");
  interval.set("1");
  resetRange();
  runStatistics();
  open.set(true);
}

/** Fills a dialog that was opened before the session's trades arrived. */
export function fillTickAnalysis(next: Source) {
  if (!open() || source().trades.length > 0) return;
  source.set(next);
  resetRange();
  runStatistics();
}

function Dropdown(props: { name: string; value: string; options: string[]; onSelect: (value: string) => void }) {
  return (
    <View class="relative h-6 w-20 border border-[#a0a0a0] bg-white">
      <View
        class="h-full flex-row items-center justify-between px-1"
        accessibilityLabel={props.name}
        onPress={() => menu.set(menu() === props.name ? "" : props.name)}
      >
        <Text class="text-xs text-black">{props.value}</Text>
        <Text class="text-xs text-[#606060]">▾</Text>
      </View>
      {menu() === props.name ? (
        <View class="absolute left-0 z-50 w-20 border border-[#808080] bg-white" style={{ top: 23 }}>
          {props.options.map((option) => (
            <View
              class={`px-1 ${option === props.value ? "bg-[#0078d7]" : "bg-white"}`}
              accessibilityLabel={`${props.name} ${option}`}
              onPress={() => {
                props.onSelect(option);
                menu.set("");
              }}
            >
              <Text class={`text-xs ${option === props.value ? "text-white" : "text-black"}`}>{option}</Text>
            </View>
          ))}
        </View>
      ) : null}
    </View>
  );
}

function Field(props: { name: string; width: number; value: string; onChange: (value: string) => void }) {
  return (
    <View class="h-6 flex-row" style={{ width: props.width }}>
      <Input plain value={props.value} accessibilityLabel={props.name} onChange={props.onChange} />
    </View>
  );
}

function priceColor(price: number): string {
  const base = source().settlement;
  if (!(base > 0) || price === base) return "text-[#f0f0f0]";
  return price > base ? "text-up" : "text-down";
}

function TradeTable() {
  const columns = ["时间", "价位", "现手", "增仓", "开平仓", "主动买/卖"];
  return (
    <View class="min-h-0 flex-1 bg-black">
      <View class="h-5 flex-row items-center bg-[#f0f0f0]">
        {columns.map((title) => (
          <Text class="flex-1 px-2 text-xs text-black">{title}</Text>
        ))}
      </View>
      {shown().length === 0 ? (
        <Text class="px-2 py-1 text-xs text-[#808080]">{source().trades.length === 0 ? "正在读取全天成交明细" : "没有符合条件的成交"}</Text>
      ) : (
        <List class="min-h-0 flex-1" accessibilityLabel="逐笔成交" each={shown()} estimatedItemSize={20} initialScrollAtEnd ref={(ref) => { table = ref; }}>
          {(trade) => {
            const sideColor = () => (trade().flag === 0 ? "text-up" : "text-down");
            return (
              <View class="h-5 w-full flex-row items-center">
                <Text class="flex-1 px-2 text-xs text-[#909090]">{clockText(trade().timeUnix)}</Text>
                <Text class={`flex-1 px-2 text-xs ${priceColor(trade().price)}`}>{trade().price.toFixed(source().decimals)}</Text>
                <Text class={`flex-1 px-2 text-xs ${sideColor()}`}>{String(trade().volume)}</Text>
                <Text class="flex-1 px-2 text-xs text-[#d8d800]">{trade().kind ? String(trade().openInterestDelta) : "----"}</Text>
                <Text class="flex-1 px-2 text-xs text-[#d8d800]">{trade().kind || "----"}</Text>
                <Text class={`flex-1 px-2 text-xs ${sideColor()}`}>{trade().flag === 0 ? "主动买" : "主动卖"}</Text>
              </View>
            );
          }}
        </List>
      )}
    </View>
  );
}

function SliceTable() {
  const columns = ["时间", "均价", "总量", "总笔", "增仓", "主动买/笔", "主动卖/笔", ...SLICE_KINDS.map((name) => `${name}/笔`)];
  const counted = (item: CountedVolume | undefined) => `${item?.volume ?? 0}/${item?.count ?? 0}`;
  const cells = (slice: TradeSlice) => [
    slice.label,
    Number.isFinite(slice.average) ? slice.average.toFixed(source().decimals) : "----",
    String(slice.volume),
    String(slice.count),
    String(slice.openInterestDelta),
    counted(slice.buy),
    counted(slice.sell),
    ...SLICE_KINDS.map((name) => counted(slice.kinds[name])),
  ];
  return (
    <Scroll horizontal class="min-h-0 flex-1 bg-black" accessibilityLabel="切片横向滚动">
      <View class="h-full" style={{ width: columns.length * SLICE_COLUMN }}>
        <View class="h-5 flex-row items-center bg-[#f0f0f0]">
          {columns.map((title) => (
            <Text class="px-1 text-xs text-black" style={{ width: SLICE_COLUMN }}>{title}</Text>
          ))}
        </View>
        <List class="min-h-0 flex-1" accessibilityLabel="切片统计" each={slices()} estimatedItemSize={20} initialScrollAtEnd ref={(ref) => { table = ref; }}>
          {(slice) => (
            <View class={`h-5 flex-row items-center ${slice().label === "总计" ? "bg-[#303030]" : ""}`}>
              {cells(slice()).map((text, index) => (
                <Text class={`px-1 text-xs ${index === 0 ? "text-[#909090]" : "text-[#f0f0f0]"}`} style={{ width: SLICE_COLUMN }}>{text}</Text>
              ))}
            </View>
          )}
        </List>
      </View>
    </Scroll>
  );
}

function summaryText(): string {
  const rows = shown();
  const total = rows.reduce((sum, trade) => sum + trade.volume, 0);
  const day = source().trades.reduce((sum, trade) => sum + trade.volume, 0);
  const average = rows.length > 0 ? Math.round(total / rows.length) : 0;
  const share = day > 0 ? ((total / day) * 100).toFixed(2) : "0.00";
  return `${fromDraft()} - ${toDraft()}   总笔:${rows.length}   总计:${total}   均量:${average}   占今天总成交量:${share}%`;
}

export function TickAnalysisDialog() {
  return <>{open() ? <TickAnalysisBody /> : null}</>;
}

function TickAnalysisBody() {
  const button = (label: string, onPress: () => void, name = label) => (
    <View class="h-6 items-center justify-center border border-[#0078d7] bg-white px-3" accessibilityLabel={name} onPress={onPress}>
      <Text class="text-xs text-black">{label}</Text>
    </View>
  );
  return (
    <View class="absolute inset-0 z-50 items-center justify-center">
      <View class="border border-[#808080] bg-[#f0f0f0]" style={{ width: 720, height: 540 }} accessibilityLabel="当日逐笔数据统计分析">
        <View class="h-7 flex-row items-center justify-between bg-[#e8eef8] px-2">
          <Text class="text-sm text-black">{`当日逐笔数据统计分析 - ${source().name}`}</Text>
          <Text class="px-2 text-sm text-black" accessibilityLabel="关闭逐笔分析" onPress={() => open.set(false)}>×</Text>
        </View>
        <View class="h-7 flex-row items-end px-3">
          {PAGES.map((name) => (
            <View
              class={`px-2 py-1 ${page() === name ? "bg-white" : ""}`}
              accessibilityLabel={name}
              onPress={() => {
                page.set(name);
                runStatistics();
              }}
            >
              <Text class="text-xs text-black">{name}</Text>
            </View>
          ))}
        </View>
        <View class="z-10 h-9 flex-row items-center gap-1 px-3">
          <Text class="text-xs text-black">开始时间</Text>
          <Field name="逐笔开始时间" width={68} value={fromDraft()} onChange={fromDraft.set} />
          <Text class="text-xs text-black">结束时间</Text>
          <Field name="逐笔结束时间" width={68} value={toDraft()} onChange={toDraft.set} />
          {page() === "切片分析" ? (
            <View class="flex-row items-center gap-1">
              <Text class="text-xs text-black">切片间隔</Text>
              <Field name="切片间隔" width={36} value={interval()} onChange={interval.set} />
              <Text class="text-xs text-black">分钟</Text>
            </View>
          ) : null}
          <Text class="text-xs text-black">阈值</Text>
          <Dropdown name="阈值类型" value={measure()} options={MEASURES} onSelect={measure.set} />
          <Field name="阈值" width={48} value={threshold()} onChange={threshold.set} />
          {page() === "大单筛选" ? (
            <View class="flex-row items-center gap-1">
              <Dropdown name="买卖方向" value={side()} options={SIDES} onSelect={side.set} />
              <Text class="text-xs text-black">开平</Text>
              <Dropdown name="开平类型" value={kind()} options={KINDS} onSelect={kind.set} />
            </View>
          ) : null}
          <View class="flex-1" />
          {button("统计", runStatistics, "统计成交")}
        </View>
        <View class="mx-3 min-h-0 flex-1 border border-[#a0a0a0]">
          {page() === "大单筛选" ? <TradeTable /> : <SliceTable />}
        </View>
        <View class="h-7 justify-center px-3">
          <Text class="text-xs text-black">{summaryText()}</Text>
        </View>
        <View class="h-9 flex-row items-center px-3">
          {button("申请全天明细数据", () => {
            wholeDay.set(true);
            resetRange();
            runStatistics();
          })}
        </View>
      </View>
    </View>
  );
}
