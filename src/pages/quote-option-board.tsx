// SPDX-License-Identifier: GPL-3.0-only
import { computed, List, Scroll, signal, View } from "nsh";
import { Text } from "../ui/localized";
import type { ListRef, ScrollRef } from "nsh";
import { Scrollbar } from "nsh/base";
import { Core, type ContractLookupDto, type OptionTotalsDto } from "quantfalcon-native";
import { Input } from "../ui/input";
import { OptionChain } from "./option-chain";
import { numeric, optionCell, optionValue, remainDays } from "./option-values";
import { quoteNumbers, quoteText, type QuoteCell } from "./quote-display";

export const OPTION_BOOKMARKS = [
  "我的关注",
  "上期所期权",
  "上期能源期权",
  "大商所期权",
  "郑商所期权",
  "广期所期权",
  "中金所期权",
  "上交所期权",
  "深交所期权",
  "期权主力合约",
  "平值期权",
  "期权条件筛选",
  "期权VIX指数",
  "标的排名",
];

export const OPTION_METRICS = [
  "全部",
  "涨幅",
  "成交量",
  "持仓量",
  "趋势度",
  "量比",
  "内在价值",
  "时间价值",
  "溢价率",
  "虚实度",
  "真实杠杆率",
  "隐含波动率",
  "剩余天数",
  "沉淀资金",
  "资金流向",
];

export const OPTION_SORT_FIELDS = [
  "全部",
  "合约名称",
  "涨跌",
  "涨幅%",
  "成交量",
  "持仓量",
  "内在价值",
  "时间价值",
  "溢价率",
  "虚实度%",
  "杠杆比率",
  "真实杠杆率",
  "隐含波动率",
  "历史波动率",
  "理论价",
  "Delta",
  "Gamma",
  "Theta",
  "Vega",
  "Rho",
  "剩余天数",
];

export const UNDERLYING_SORT_FIELDS = [
  "全部",
  "合约名称",
  "涨跌",
  "涨幅%",
  "看涨成交量",
  "看跌成交量",
  "看涨持仓量",
  "看跌持仓量",
  "看涨成交额",
  "看跌成交额",
  "平值IV",
  "平值IV涨跌",
  "剩余天数",
  "期权成交量",
  "成交量PCR",
  "期权持仓量",
  "持仓量PCR",
  "期权成交额",
  "成交额PCR",
  "标的月波幅",
  "月波幅/间隔",
];

export const OPTION_FILTER_FIELDS = [
  "涨幅%",
  "涨跌",
  "昨收",
  "成交量",
  "持仓量",
  "趋势度",
  "量比",
  "内在价值",
  "时间价值",
  "溢价率",
  "虚实度%",
  "真实杠杆率",
  "隐含波动率",
  "剩余天数",
  "沉淀资金",
  "每手权利金",
];

export const OPTION_FILTER_COMPARES = ["大于等于", "小于等于"];

export const OPTION_RANK_PANELS = [
  "涨幅",
  "成交量",
  "持仓量",
  "内在价值",
  "时间价值",
  "溢价率",
  "虚实度",
  "真实杠杆率",
  "隐含波动率",
];

const RANK_TAIL: { key: string; title: string; width: number }[] = [
  { key: "volume", title: "成交量", width: 72 },
  { key: "openInterest", title: "持仓量", width: 72 },
  { key: "bid", title: "买价", width: 68 },
  { key: "ask", title: "卖价", width: 68 },
  { key: "trend", title: "趋势度", width: 64 },
  { key: "volumeRatio", title: "量比", width: 56 },
  { key: "intrinsic", title: "内在价值", width: 76 },
  { key: "timeValue", title: "时间价值", width: 76 },
  { key: "premium", title: "溢价率", width: 68 },
  { key: "moneyness", title: "虚实度%", width: 72 },
  { key: "leverage", title: "杠杆比率", width: 72 },
  { key: "realLeverage", title: "真实杠杆率", width: 84 },
  { key: "iv", title: "隐含波动率", width: 84 },
  { key: "hv", title: "历史波动率", width: 84 },
  { key: "theory", title: "理论价", width: 68 },
  { key: "delta", title: "Delta", width: 64 },
  { key: "gamma", title: "Gamma", width: 68 },
  { key: "theta", title: "Theta", width: 64 },
  { key: "vega", title: "Vega", width: 60 },
  { key: "rho", title: "Rho", width: 56 },
  { key: "exerciseRatio", title: "行权比例", width: 72 },
  { key: "strike", title: "行权价", width: 72 },
  { key: "expiry", title: "到期日", width: 84 },
  { key: "remainDays", title: "期权剩余天数", width: 96 },
  { key: "optionType", title: "期权类型", width: 72 },
];

const RANK_COLUMNS: { key: string; title: string; width: number }[] = [
  { key: "direction", title: "", width: 22 },
  { key: "index", title: "序号", width: 44 },
  { key: "name", title: "合约名称", width: 196 },
  { key: "changePct", title: "涨幅%", width: 68 },
  { key: "last", title: "最新", width: 72 },
  { key: "change", title: "涨跌", width: 64 },
  ...RANK_TAIL,
];

const ATM_RANK_COLUMNS: { key: string; title: string; width: number }[] = [
  { key: "direction", title: "", width: 22 },
  { key: "index", title: "序号", width: 44 },
  { key: "name", title: "合约名称", width: 196 },
  { key: "last", title: "最新", width: 72 },
  { key: "change", title: "涨跌", width: 64 },
  { key: "changePct", title: "涨幅%", width: 68 },
  ...RANK_TAIL,
];

const CONDITION_COLUMNS: { key: string; title: string; width: number }[] = [
  { key: "index", title: "序号", width: 44 },
  { key: "name", title: "合约名称", width: 196 },
  { key: "last", title: "最新", width: 72 },
  { key: "change", title: "涨跌", width: 64 },
  { key: "changePct", title: "涨幅%", width: 68 },
  ...RANK_TAIL,
];

const VIX_COLUMNS: { key: string; title: string; width: number }[] = [
  { key: "direction", title: "", width: 22 },
  { key: "index", title: "序号", width: 44 },
  { key: "name", title: "合约名称", width: 128 },
  { key: "last", title: "最新", width: 72 },
  { key: "change", title: "涨跌", width: 64 },
  { key: "changePct", title: "涨幅%", width: 68 },
  { key: "volume", title: "成交量", width: 72 },
  { key: "currentVolume", title: "现手", width: 52 },
  { key: "openInterest", title: "持仓量", width: 72 },
  { key: "dailyInterest", title: "日增仓", width: 64 },
  { key: "speed", title: "涨速", width: 60 },
  { key: "weekChange", title: "当周涨幅%", width: 84 },
  { key: "monthChange", title: "当月涨幅%", width: 84 },
  { key: "open", title: "开盘", width: 68 },
  { key: "high", title: "最高", width: 68 },
  { key: "low", title: "最低", width: 68 },
  { key: "previousSettlement", title: "昨结算", width: 72 },
  { key: "previousClose", title: "昨收", width: 68 },
  { key: "settlement", title: "结算", width: 68 },
  { key: "speculation", title: "投机度", width: 64 },
  { key: "nameId", title: "合约代码", width: 60 },
];

const UNDERLYING_COLUMNS: { key: string; title: string; width: number }[] = [
  { key: "direction", title: "", width: 22 },
  { key: "index", title: "序号", width: 44 },
  { key: "name", title: "标的月份", width: 132 },
  { key: "last", title: "最新", width: 72 },
  { key: "change", title: "涨跌", width: 64 },
  { key: "changePct", title: "涨幅%", width: 68 },
  { key: "callVolume", title: "看涨成交量", width: 84 },
  { key: "putVolume", title: "看跌成交量", width: 84 },
  { key: "callInterest", title: "看涨持仓量", width: 84 },
  { key: "putInterest", title: "看跌持仓量", width: 84 },
  { key: "callTurnover", title: "看涨成交额", width: 84 },
  { key: "putTurnover", title: "看跌成交额", width: 84 },
  { key: "atmIv", title: "平值IV", width: 64 },
  { key: "atmIvChange", title: "平值IV涨跌", width: 84 },
  { key: "remainDays", title: "期权剩余天数", width: 96 },
  { key: "optionVolume", title: "期权成交量", width: 84 },
  { key: "volumePcr", title: "成交量PCR", width: 80 },
  { key: "optionInterest", title: "期权持仓量", width: 84 },
  { key: "interestPcr", title: "持仓量PCR", width: 80 },
  { key: "optionTurnover", title: "期权成交额", width: 84 },
  { key: "turnoverPcr", title: "成交额PCR", width: 80 },
  { key: "monthRange", title: "标的月波幅", width: 84 },
  { key: "rangeGap", title: "月波幅/间隔", width: 88 },
];

export function optionChainPage(page: string) {
  return page === "我的关注" || (page.endsWith("期权") && page !== "平值期权");
}

export function optionRankPage(page: string) {
  return page === "期权主力合约" || page === "平值期权";
}

function expiryDigits(date?: string): string {
  const raw = (date ?? "").replaceAll("-", "");
  return raw.length === 8 ? raw : "";
}

function underlyingIsMain(symbol: string): boolean {
  try {
    return Core.lookupContract(symbol).isMainContract;
  } catch {
    return false;
  }
}

const OPTION_SORTS: Record<string, string> = {
  "内在价值": "intrinsic",
  "时间价值": "timeValue",
  "溢价率": "premium",
  "虚实度": "moneyness",
  "虚实度%": "moneyness",
  "杠杆比率": "leverage",
  "真实杠杆率": "realLeverage",
  "隐含波动率": "iv",
  "历史波动率": "hv",
  "理论价": "theory",
  Delta: "delta",
  Gamma: "gamma",
  Theta: "theta",
  Vega: "vega",
  Rho: "rho",
};

function sortValue(row: UnderlyingRow, key: string): number | string | undefined {
  if (OPTION_SORTS[key]) return optionValue(row, OPTION_SORTS[key]);
  const quote = quoteNumbers(row);
  if (key === "合约名称" || key === "标的月份") return row.name || row.symbol;
  if (key === "涨幅" || key === "涨幅%") return numeric(quote.changePct.text);
  if (key === "涨跌") return numeric(quote.change.text);
  if (key === "成交量") return numeric(row.volume);
  if (key === "持仓量") return numeric(row.openInterest);
  if (key === "趋势度") return numeric(quote.trend.text);
  if (key === "沉淀资金") return numeric(row.deposited);
  if (key === "资金流向") return numeric(row.fundFlow);
  if (key === "剩余天数") return numeric(remainDays(row.totals?.expiry || row.lastTradeDate));
  if (key === "昨收") return numeric(row.previousClose);
  if (key === "最新") return numeric(quote.last.text);
  if (UNDERLYING_SORTS[key]) return totalsValue(row, UNDERLYING_SORTS[key]);
  return undefined;
}

export function sortOptionRows(rows: ContractLookupDto[], key: string): ContractLookupDto[] {
  if (!key || key === "全部") return rows;
  const keyed = rows.map((row) => ({ row, value: sortValue(row, key) }));
  keyed.sort((left, right) => {
    const a = left.value;
    const b = right.value;
    if (a === undefined && b === undefined) return 0;
    if (a === undefined) return 1;
    if (b === undefined) return -1;
    if (typeof a === "string" || typeof b === "string") return String(a).localeCompare(String(b), "zh");
    return b - a;
  });
  return keyed.map((item) => item.row);
}

export function filterOptionSide(rows: ContractLookupDto[], showCall: boolean, showPut: boolean) {
  return rows.filter((row) => {
    if (row.optionType === "看涨") return showCall;
    if (row.optionType === "看跌") return showPut;
    return showCall || showPut;
  });
}

export function applyOptionConditions(
  rows: ContractLookupDto[],
  conditions: { field: string; compare: string; value: string }[],
) {
  if (conditions.length === 0) return [];
  return rows.filter((row) =>
    conditions.every((condition) => {
      const actual = sortValue(row, condition.field);
      const expected = numeric(condition.value);
      if (typeof actual !== "number" || expected === undefined) return false;
      return condition.compare === "小于等于" ? actual <= expected : actual >= expected;
    }),
  );
}

/** A row of 标的排名 with what its options add up to. */
export type UnderlyingRow = ContractLookupDto & { totals?: OptionTotalsDto };

const TOTALS: Record<string, (totals: OptionTotalsDto) => number | undefined> = {
  callVolume: (row) => numeric(row.callVolume),
  putVolume: (row) => numeric(row.putVolume),
  callInterest: (row) => numeric(row.callInterest),
  putInterest: (row) => numeric(row.putInterest),
  callTurnover: (row) => numeric(row.callTurnover),
  putTurnover: (row) => numeric(row.putTurnover),
  atmIv: (row) => numeric(row.atmIv),
  atmIvChange: (row) => numeric(row.atmIvChange),
  ivRank: (row) => numeric(row.ivRank),
  optionVolume: (row) => numeric(row.volume),
  optionInterest: (row) => numeric(row.interest),
  optionTurnover: (row) => numeric(row.turnover),
  volumePcr: (row) => ratio(numeric(row.putVolume), numeric(row.callVolume)),
  interestPcr: (row) => ratio(numeric(row.putInterest), numeric(row.callInterest)),
  turnoverPcr: (row) => ratio(numeric(row.putTurnover), numeric(row.callTurnover)),
  monthRange: (row) => numeric(row.monthRange),
  rangeGap: (row) => ratio(numeric(row.monthRange), numeric(row.strikeGap)),
};
const UNDERLYING_SORTS: Record<string, string> = Object.fromEntries(
  UNDERLYING_COLUMNS.filter((column) => column.key in TOTALS).map((column) => [column.title, column.key]),
);

const TWO_DIGITS = ["atmIv", "atmIvChange", "ivRank", "volumePcr", "interestPcr", "turnoverPcr", "rangeGap"];

function ratio(over: number | undefined, under: number | undefined): number | undefined {
  return under ? (over ?? 0) / under : undefined;
}

export function totalsValue(row: UnderlyingRow, key: string): number | undefined {
  return row.totals ? TOTALS[key]?.(row.totals) : undefined;
}

function totalsCell(row: UnderlyingRow, key: string): QuoteCell {
  const value = totalsValue(row, key);
  if (value === undefined || !TOTALS[key]) return quoteText();
  if (value === 0 && key !== "atmIv" && key !== "atmIvChange" && !key.endsWith("Pcr")) return { text: "----", tone: "missing" };
  const digits = TWO_DIGITS.includes(key) ? 2 : key === "monthRange" ? Number(row.decimal) || 0 : 0;
  const tone = key === "atmIvChange" ? (value > 0 ? "up" : value < 0 ? "down" : "neutral")
    : key === "monthRange" || key === "rangeGap" ? "up" : "normal";
  return { text: value.toFixed(digits), tone };
}

function cellOf(
  row: UnderlyingRow,
  key: string,
  index: number,
  quote: ReturnType<typeof quoteNumbers>,
): QuoteCell {
  if (key === "direction") {
    const arrow = quote.direction;
    return arrow.tone === "missing" ? { text: "", tone: "missing" } : arrow;
  }
  if (key === "index") return quoteText(String(index + 1));
  if (key === "name") return quoteText((row.name || row.symbol).replace("合成期货", ""));
  if (key === "strike") return quoteText(row.strike);
  if (key === "expiry") return quoteText(expiryDigits(row.lastTradeDate) || undefined);
  if (key === "remainDays") {
    const days = remainDays(row.totals?.expiry || row.lastTradeDate);
    return quoteText(days === "—" ? undefined : days);
  }
  if (key === "optionType") return quoteText();
  if (key === "nameId") return quoteText(row.nameId);
  const option = optionCell(row, key);
  if (option) return option;
  if (key in quote) return quote[key as keyof typeof quote];
  return totalsCell(row, key);
}

function toneClass(tone: QuoteCell["tone"]) {
  if (tone === "up") return "text-up";
  if (tone === "down") return "text-down";
  if (tone === "missing") return "text-[#777777]";
  if (tone === "neutral") return "text-white";
  return "text-foreground";
}

function BoardTab(props: { label: string; selected: boolean; onPress: () => void }) {
  return (
    <View
      class={`shrink-0 px-2 ${props.selected ? "border-b border-[#d4923a]" : ""}`}
      accessibilityLabel={props.label}
      onPress={props.onPress}
    >
      <Text style={{ fontSize: 12 }} class={props.selected ? "text-[#e0a24a]" : "text-[#b0b0b0]"}>
        {props.label}
      </Text>
    </View>
  );
}

function HeaderRow(props: {
  columns: { key: string; title: string; width: number }[];
  onRefresh?: () => void;
}) {
  return (
    <View class="h-[26px] shrink-0 flex-row border-b border-[#704819]">
      {props.onRefresh ? (
        <View
          class="w-6 shrink-0 items-center justify-center"
          accessibilityLabel="刷新"
          onPress={props.onRefresh}
        >
          <Text class="text-[#3ec8c8]" style={{ fontSize: 13 }}>↻</Text>
        </View>
      ) : null}
      {props.columns.map((column) => (
        <View class="shrink-0 justify-center px-1" style={{ width: column.width }}>
          <Text class="text-right text-[#3ec8c8]" style={{ fontSize: 12, numberOfLines: 1 }}>
            {column.title}
          </Text>
        </View>
      ))}
    </View>
  );
}

function DataRow(props: {
  columns: { key: string; title: string; width: number }[];
  row: ContractLookupDto;
  index: number;
  markMain?: boolean;
  markUnderlyingMain?: boolean;
  refreshPad?: boolean;
  selected?: boolean;
  onPress: (clickCount?: number) => void;
}) {
  // A row has some 35 cells and is refreshed every second: its numbers are worked out once.
  const quote = computed(() => quoteNumbers(props.row));
  return (
    <View
      class={`h-6 flex-row border-b border-[#242424] ${props.selected ? "bg-[#173a5e] hover:bg-[#173a5e]" : "hover:bg-accent active:opacity-70"}`}
      accessibilityLabel={`查看 ${props.row.symbol}`}
      accessibilityState={{ selected: !!props.selected }}
      onPress={(event) => props.onPress(event?.clickCount)}
    >
      {props.refreshPad ? <View class="h-6 w-6 shrink-0" /> : null}
      {props.columns.map((column) => {
        const cell = () => cellOf(props.row, column.key, props.index, quote());
        const mainMark = () => column.key === "name" && (
          (props.markMain && props.row.isMainContract)
          || (props.markUnderlyingMain && !!props.row.underlying && underlyingIsMain(props.row.underlying))
        );
        return (
          <View class="shrink-0 flex-row items-center justify-end px-1" style={{ width: column.width }}>
            <Text class={toneClass(cell().tone)} style={{ fontSize: 13, numberOfLines: 1 }}>
              {cell().text === "—" ? "----" : cell().text}
            </Text>
            {mainMark() ? <Text class="text-up" style={{ fontSize: 11 }}> M</Text> : null}
          </View>
        );
      })}
    </View>
  );
}

function QuoteTable(props: {
  columns: { key: string; title: string; width: number }[];
  rows: ContractLookupDto[];
  empty: string;
  markMain?: boolean;
  markUnderlyingMain?: boolean;
  onRefresh?: () => void;
  /** The first row on screen and how many are. */
  onVisible: (first: number, count: number) => void;
  highlighted: () => string;
  onPress: (symbol: string, clickCount?: number) => void;
}) {
  let across: ScrollRef | undefined;
  let down: ListRef | undefined;
  const width = props.columns.reduce((sum, column) => sum + column.width, 0) + (props.onRefresh ? 24 : 0);
  return (
    <View class="min-h-0 flex-1">
    <View class="min-h-0 flex-1 flex-row">
    <Scroll horizontal class="min-h-0 min-w-0 flex-1" accessibilityLabel="行情列表" scrollbar={false} ref={(ref) => { across = ref; }}>
      <View class="min-h-0 flex-col" style={{ minWidth: "100%", width, height: "100%" }}>
        <HeaderRow columns={props.columns} onRefresh={props.onRefresh} />
        <If when={props.rows.length === 0 && props.empty !== ""}>
          <View class="px-3 py-6">
            <Text class="text-xs text-muted-foreground">{props.empty}</Text>
          </View>
        </If>
        <If when={props.rows.length > 0}>
          <List
            class="min-h-0 flex-1"
            accessibilityLabel="合约行"
            scrollbar={false}
            each={props.rows}
            keyExtractor={(row) => row.symbol}
            estimatedItemSize={24}
            ref={(ref) => { down = ref; }}
            onViewableItemsChange={({ viewableItems }) => {
              if (viewableItems.length > 0) props.onVisible(Math.min(...viewableItems.map((item) => item.index)), viewableItems.length);
            }}
          >
            {(row, index) => (
              <DataRow
                columns={props.columns}
                row={row()}
                index={index()}
                markMain={props.markMain}
                markUnderlyingMain={props.markUnderlyingMain}
                refreshPad={!!props.onRefresh}
                selected={props.highlighted() === row().symbol}
                onPress={(clickCount) => props.onPress(row().symbol, clickCount)}
              />
            )}
          </List>
        </If>
      </View>
    </Scroll>
    <If when={props.rows.length > 0}>
      <Scrollbar
        scroll={down}
        mode="always"
        class="w-3.5 shrink-0 bg-[#2a2a2a] px-0.5 py-1"
        thumbClass="w-full rounded-full bg-[#c8c8c8]"
        accessibilityLabel="行情纵向滚动条"
      />
    </If>
    </View>
    <Scrollbar
      axis="horizontal"
      scroll={across}
      mode="always"
      class="h-3 shrink-0 bg-[#2a2a2a] px-1 py-0.5"
      thumbClass="h-full rounded-full bg-[#c8c8c8]"
      accessibilityLabel="行情横向滚动条"
    />
    </View>
  );
}

function MenuList(props: { items: string[]; selected: string; onPick: (label: string) => void }) {
  return (
    <View class="absolute left-2 top-7 z-20 w-44 border border-[#5a4030] bg-[#1a1a1a]">
      <Scroll class="h-64" scrollbar={false}>
        {props.items.map((field) => (
          <View
            class="px-2 py-1 hover:bg-accent"
            accessibilityLabel={field}
            onPress={() => props.onPick(field)}
          >
            <Text style={{ fontSize: 12 }} class={props.selected === field ? "text-[#e0a24a]" : "text-foreground"}>
              {field}
            </Text>
          </View>
        ))}
      </Scroll>
    </View>
  );
}

const UNDERLYING_RANK_PANELS: { title: string; sort: string; columns: string[] }[] = [
  { title: "期权成交量", sort: "optionVolume", columns: ["标的月份", "最新", "看涨成交量", "看跌成交量", "期权成交量"] },
  { title: "期权持仓量", sort: "optionInterest", columns: ["标的月份", "最新", "看涨持仓量", "看跌持仓量", "期权持仓量"] },
  { title: "期权成交额", sort: "optionTurnover", columns: ["标的月份", "最新", "看涨成交额", "看跌成交额", "期权成交额"] },
  { title: "期权成交量比", sort: "", columns: ["标的月份", "最新", "看涨成交量", "10日均成交量", "成交量比"] },
  { title: "成交量PCR", sort: "volumePcr", columns: ["标的月份", "最新", "看涨成交量", "看跌成交量", "成交量PCR"] },
  { title: "持仓量PCR", sort: "interestPcr", columns: ["标的月份", "最新", "看涨持仓量", "看跌持仓量", "持仓量PCR"] },
  { title: "标的月波幅/行权价间隔", sort: "rangeGap", columns: ["标的月份", "最新", "期权成交量", "标的月波幅", "月波幅/间隔"] },
  { title: "平值隐含波动率", sort: "atmIv", columns: ["标的月份", "最新", "平值IV", "平值IV涨跌", "IV历史百分位"] },
  { title: "距离期权到期日天数", sort: "remainDays", columns: ["标的月份", "最新", "涨幅%", "振幅%", "期权剩余天数"] },
];

function underlyingPanelValue(row: UnderlyingRow, column: string): QuoteCell {
  const quote = quoteNumbers(row);
  if (column === "标的月份") return quoteText((row.name || row.symbol).replace("合成期货", ""));
  if (column === "最新") return quote.last;
  if (column === "涨幅%") return quote.changePct;
  if (column === "IV历史百分位") return totalsCell(row, "ivRank");
  if (UNDERLYING_SORTS[column]) return totalsCell(row, UNDERLYING_SORTS[column]);
  if (column === "期权剩余天数") {
    const days = remainDays(row.totals?.expiry || row.lastTradeDate);
    return quoteText(days === "—" ? undefined : days);
  }
  return quoteText();
}

function underlyingPanelSort(row: UnderlyingRow, key: string): number | undefined {
  if (key === "remainDays") return numeric(remainDays(row.totals?.expiry || row.lastTradeDate));
  return totalsValue(row, key);
}

function UnderlyingRankPanels(props: { rows: ContractLookupDto[]; highlighted: () => string; onPress: (symbol: string, clickCount?: number) => void }) {
  return (
    <Scroll class="min-h-0 flex-1" accessibilityLabel="标的综合排名" scrollbar={false}>
      <View class="flex-row flex-wrap">
        {UNDERLYING_RANK_PANELS.map((panel) => {
          const ranked = panel.sort
            ? props.rows
              .filter((row) => underlyingPanelSort(row, panel.sort) !== undefined)
              .slice()
              .sort((left, right) => (underlyingPanelSort(right, panel.sort) ?? 0) - (underlyingPanelSort(left, panel.sort) ?? 0))
            : [];
          const shown = (ranked.length > 0 ? ranked : props.rows).slice(0, 16);
          return (
            <View class="w-1/3 border-b border-r border-[#242424] px-1 py-1">
              <View class="h-6 flex-row items-center justify-center">
                <Text class="text-center text-[#3ec8c8]" style={{ fontSize: 12 }}>{panel.title} ...</Text>
                <Text class="ml-1 text-[#3ec8c8]" style={{ fontSize: 12 }}>⌕</Text>
              </View>
              <View class="h-5 flex-row items-center">
                {panel.columns.map((column) => (
                  <Text class="min-w-0 flex-1 text-[#3ec8c8]" style={{ fontSize: 11, numberOfLines: 1 }}>{column}</Text>
                ))}
              </View>
              {shown.map((row) => (
                <View class={`h-5 flex-row items-center ${props.highlighted() === row.symbol ? "bg-[#173a5e]" : ""}`} accessibilityLabel={`查看 ${row.symbol}`} accessibilityState={{ selected: props.highlighted() === row.symbol }} onPress={(event) => props.onPress(row.symbol, event?.clickCount)}>
                  {panel.columns.map((column) => {
                    const cell = underlyingPanelValue(row, column);
                    return (
                      <Text class={`min-w-0 flex-1 ${column === "标的月份" ? "text-[#e6c15a]" : toneClass(cell.tone)}`} style={{ fontSize: 12, numberOfLines: 1 }}>
                        {cell.text}
                      </Text>
                    );
                  })}
                </View>
              ))}
            </View>
          );
        })}
      </View>
    </Scroll>
  );
}

export function OptionBoard(props: {
  page: string;
  product: string;
  products: string[];
  rows: ContractLookupDto[];
  series: string;
  seriesList: string[];
  width: number;
  metric: string;
  sortKey: string;
  sortMenu: boolean;
  showCall: boolean;
  showPut: boolean;
  rankMode: boolean;
  filterField: string;
  filterCompare: string;
  filterValue: string;
  filterFieldMenu: boolean;
  filterCompareMenu: boolean;
  followHint: boolean;
  conditions: { field: string; compare: string; value: string }[];
  onProduct: (label: string) => void;
  onSeries: (series: string) => void;
  onMetric: (label: string) => void;
  onSortKey: (label: string) => void;
  onSortMenu: (open: boolean) => void;
  onShowCall: (value: boolean) => void;
  onShowPut: (value: boolean) => void;
  onRankMode: (value: boolean) => void;
  onFilterField: (value: string) => void;
  onFilterCompare: (value: string) => void;
  onFilterValue: (value: string) => void;
  onFilterFieldMenu: (open: boolean) => void;
  onFilterCompareMenu: (open: boolean) => void;
  onAddCondition: () => void;
  onBatchWatch: () => void;
  onDismissFollowHint: () => void;
  onRefresh: () => void;
  onVisible: (first: number, count: number) => void;
  onOpen: (symbol: string) => void;
}) {
  const chain = () => optionChainPage(props.page);
  const rank = () => optionRankPage(props.page);
  const underlyingRank = () => props.page === "标的排名";
  const rankChrome = () => rank() || underlyingRank();
  const highlighted = signal("");
  const pressRow = (symbol: string, clickCount?: number) => {
    if (clickCount === 2 && highlighted() === symbol) {
      props.onOpen(symbol);
      return;
    }
    highlighted.set(symbol);
  };

  return (
    <View class="relative min-h-0 flex-1 flex-col bg-background">
      {rankChrome() ? (
        <View class="h-7 shrink-0 flex-row items-center px-2">
          {props.rankMode ? null : (
            <View
              class="h-6 w-44 flex-row items-center justify-between border border-[#5a4030] px-2"
              accessibilityLabel="全部"
              onPress={() => props.onSortMenu(!props.sortMenu)}
            >
              <Text style={{ fontSize: 12 }} class="text-foreground">{props.sortKey}</Text>
              <Text style={{ fontSize: 10 }} class="text-muted-foreground">▼</Text>
            </View>
          )}
          <View class="flex-1" />
          {rank() && !props.rankMode ? (
            <>
              <Text
                class="px-2 text-foreground"
                style={{ fontSize: 12 }}
                accessibilityLabel="看涨"
                onPress={() => props.onShowCall(!props.showCall)}
              >
                {props.showCall ? "☑ 看涨" : "☐ 看涨"}
              </Text>
              <Text
                class="px-2 text-foreground"
                style={{ fontSize: 12 }}
                accessibilityLabel="看跌"
                onPress={() => props.onShowPut(!props.showPut)}
              >
                {props.showPut ? "☑ 看跌" : "☐ 看跌"}
              </Text>
            </>
          ) : null}
          <Text
            class={`px-2 ${props.rankMode ? "text-[#b0b0b0]" : "text-[#e0a24a]"}`}
            style={{ fontSize: 12 }}
            accessibilityLabel="行情列表"
            onPress={() => props.onRankMode(false)}
          >
            {props.rankMode ? "○ 行情列表" : "◉ 行情列表"}
          </Text>
          <Text
            class={`px-2 ${props.rankMode ? "text-[#e0a24a]" : "text-[#b0b0b0]"}`}
            style={{ fontSize: 12 }}
            accessibilityLabel="综合排名"
            onPress={() => props.onRankMode(true)}
          >
            {props.rankMode ? "◉ 综合排名" : "○ 综合排名"}
          </Text>
        </View>
      ) : null}
      {props.sortMenu && rankChrome() && !props.rankMode ? (
        <MenuList
          items={underlyingRank() ? UNDERLYING_SORT_FIELDS : OPTION_SORT_FIELDS}
          selected={props.sortKey}
          onPick={(field) => {
            props.onSortKey(field);
            props.onSortMenu(false);
          }}
        />
      ) : null}
      {props.page === "期权条件筛选" ? (
        <View class="h-16 shrink-0 flex-row items-start gap-2 px-2 pt-2">
          <View
            class="h-8 w-40 flex-row items-center justify-between border border-[#5a4030] px-2"
            accessibilityLabel={props.filterField}
            onPress={() => props.onFilterFieldMenu(!props.filterFieldMenu)}
          >
            <Text style={{ fontSize: 12 }} class="text-foreground">{props.filterField}</Text>
            <Text style={{ fontSize: 10 }} class="text-muted-foreground">▼</Text>
          </View>
          <View
            class="h-8 w-32 flex-row items-center justify-between border border-[#5a4030] px-2"
            accessibilityLabel={props.filterCompare}
            onPress={() => props.onFilterCompareMenu(!props.filterCompareMenu)}
          >
            <Text style={{ fontSize: 12 }} class="text-foreground">{props.filterCompare}</Text>
            <Text style={{ fontSize: 10 }} class="text-muted-foreground">▼</Text>
          </View>
          <View class="h-8 w-28 flex-row items-center border border-[#5a4030] px-1">
            <Input
              value={props.filterValue}
              placeholder=""
              accessibilityLabel="筛选数值"
              onChange={props.onFilterValue}
            />
            {props.filterField.includes("%") ? (
              <Text style={{ fontSize: 12 }} class="text-muted-foreground">%</Text>
            ) : null}
          </View>
          <View
            class="h-8 justify-center border border-[#5a4030] px-3"
            accessibilityLabel="加入条件"
            onPress={props.onAddCondition}
          >
            <Text style={{ fontSize: 12 }} class="text-foreground">加入条件</Text>
          </View>
          <View class="flex-1" />
          <View class="items-end">
            <View
              class="h-8 justify-center border border-[#5a4030] px-3"
              accessibilityLabel="批量加入自选"
              onPress={props.onBatchWatch}
            >
              <Text style={{ fontSize: 12 }} class="text-foreground">+ 批量加入自选</Text>
            </View>
            <View class="mt-1 flex-row">
              <Text class="px-2 text-foreground" style={{ fontSize: 12 }} accessibilityLabel="看涨" onPress={() => props.onShowCall(!props.showCall)}>
                {props.showCall ? "☑ 看涨" : "☐ 看涨"}
              </Text>
              <Text class="px-2 text-foreground" style={{ fontSize: 12 }} accessibilityLabel="看跌" onPress={() => props.onShowPut(!props.showPut)}>
                {props.showPut ? "☑ 看跌" : "☐ 看跌"}
              </Text>
            </View>
          </View>
        </View>
      ) : null}
      {props.filterFieldMenu && props.page === "期权条件筛选" ? (
        <MenuList
          items={OPTION_FILTER_FIELDS}
          selected={props.filterField}
          onPick={(field) => {
            props.onFilterField(field);
            props.onFilterFieldMenu(false);
          }}
        />
      ) : null}
      {props.filterCompareMenu && props.page === "期权条件筛选" ? (
        <View class="absolute left-44 top-10 z-20 w-32 border border-[#5a4030] bg-[#1a1a1a]">
          {OPTION_FILTER_COMPARES.map((field) => (
            <View
              class="px-2 py-1 hover:bg-accent"
              accessibilityLabel={field}
              onPress={() => {
                props.onFilterCompare(field);
                props.onFilterCompareMenu(false);
              }}
            >
              <Text style={{ fontSize: 12 }} class={props.filterCompare === field ? "text-[#e0a24a]" : "text-foreground"}>
                {field}
              </Text>
            </View>
          ))}
        </View>
      ) : null}
      {chain() ? (
        <OptionChain
          page={props.page}
          product={props.product}
          rows={props.rows}
          series={props.series}
          seriesList={props.seriesList}
          width={props.width}
          followHint={props.followHint}
          onSeries={props.onSeries}
          onDismissFollowHint={props.onDismissFollowHint}
          highlighted={highlighted}
          onPress={pressRow}
        />
      ) : null}
      {rank() && props.rankMode ? (
        <Scroll class="min-h-0 flex-1" accessibilityLabel="综合排名" scrollbar={false}>
          <View class="flex-row flex-wrap">
            {OPTION_RANK_PANELS.map((panel) => {
              const ranked = sortOptionRows(props.rows, panel).filter((row) => sortValue(row, panel) !== undefined).slice(0, 16);
              const shown = ranked.length > 0 ? ranked : props.rows.slice(0, 16);
              return (
                <View class="w-1/3 border-b border-r border-[#242424] px-2 py-1">
                  <View class="h-6 flex-row items-center justify-center">
                    <Text class="text-center text-[#3ec8c8]" style={{ fontSize: 12 }}>{panel} ...</Text>
                    <Text class="ml-1 text-[#3ec8c8]" style={{ fontSize: 12 }}>⌕</Text>
                  </View>
                  {shown.map((row) => {
                    const value = sortValue(row, panel);
                    const last = quoteNumbers(row).last;
                    return (
                      <View class={`h-5 flex-row items-center ${highlighted() === row.symbol ? "bg-[#173a5e]" : ""}`} accessibilityLabel={`查看 ${row.symbol}`} accessibilityState={{ selected: highlighted() === row.symbol }} onPress={(event) => pressRow(row.symbol, event?.clickCount)}>
                        <Text class="min-w-0 flex-1 text-[#e6c15a]" style={{ fontSize: 12, numberOfLines: 1 }}>{row.name || row.symbol}</Text>
                        <Text class={`w-16 text-right ${toneClass(last.tone)}`} style={{ fontSize: 12 }}>{last.text}</Text>
                        <Text class="w-16 text-right text-foreground" style={{ fontSize: 12 }}>{value === undefined ? "—" : String(value)}</Text>
                      </View>
                    );
                  })}
                </View>
              );
            })}
          </View>
        </Scroll>
      ) : null}
      {rank() && !props.rankMode ? (
        <QuoteTable
          onVisible={props.onVisible}
          columns={props.page === "平值期权" ? ATM_RANK_COLUMNS : RANK_COLUMNS}
          rows={props.rows}
          empty="本地合约表没有这一分类的合约"
          markUnderlyingMain
          onRefresh={props.onRefresh}
          highlighted={highlighted}
          onPress={pressRow}
        />
      ) : null}
      {props.page === "期权条件筛选" ? (
        <QuoteTable
          onVisible={props.onVisible}
          columns={CONDITION_COLUMNS}
          rows={props.rows}
          empty={props.conditions.length === 0 ? "" : "没有符合条件的期权"}
          markUnderlyingMain
          highlighted={highlighted}
          onPress={pressRow}
        />
      ) : null}
      {props.page === "期权VIX指数" ? (
        <QuoteTable onVisible={props.onVisible} columns={VIX_COLUMNS} rows={props.rows} empty="本地没有期权VIX合约" highlighted={highlighted} onPress={pressRow} />
      ) : null}
      {underlyingRank() && !props.rankMode ? (
        <QuoteTable
          onVisible={props.onVisible}
          columns={UNDERLYING_COLUMNS}
          rows={props.rows}
          empty="本地没有期权标的"
          markMain
          onRefresh={props.onRefresh}
          highlighted={highlighted}
          onPress={pressRow}
        />
      ) : null}
      {underlyingRank() && props.rankMode ? (
        <UnderlyingRankPanels rows={props.rows} highlighted={highlighted} onPress={pressRow} />
      ) : null}
      {rank() && !props.rankMode ? (
        <Scroll horizontal class="h-6 shrink-0 border-t border-[#2a2a2a] bg-[#161616]" scrollbar={false}>
          <View class="flex-row items-center px-1">
            {OPTION_METRICS.map((label) => (
              <BoardTab label={label} selected={props.metric === label} onPress={() => props.onMetric(label)} />
            ))}
          </View>
        </Scroll>
      ) : null}
      {chain() && props.products.length > 0 ? (
        <Scroll horizontal class="h-6 shrink-0 border-t border-[#2a2a2a] bg-[#161616]" scrollbar={false}>
          <View class="flex-row items-center px-1">
            {props.products.map((label) => (
              <BoardTab label={label} selected={props.product === label} onPress={() => props.onProduct(label)} />
            ))}
          </View>
        </Scroll>
      ) : null}
    </View>
  );
}
