// SPDX-License-Identifier: GPL-3.0-only
import { computed, List, Scroll, signal, View } from "nsh";
import { Text } from "../ui/localized";
import { Core, type ContractLookupDto, type OptionTotalsDto } from "quantfalcon-native";
import { liveQuoteTick } from "../store";
import { optionCell, remainDays } from "./option-values";
import { quoteNumbers, quoteText, type QuoteCell } from "./quote-display";

type Column = { key: string; title: string; width: number };

const ROW = 26;
const CENTER = 144;
const ARROWS = 32;

/** From the strike outwards, the same on both sides. */
const COLUMNS: Column[] = [
  { key: "last", title: "最新", width: 62 },
  { key: "change", title: "涨跌", width: 60 },
  { key: "changePct", title: "涨幅%", width: 76 },
  { key: "volume", title: "成交量", width: 62 },
  { key: "openInterest", title: "持仓量", width: 62 },
  { key: "bid", title: "买价", width: 64 },
  { key: "ask", title: "卖价", width: 64 },
  { key: "intrinsic", title: "内在价值", width: 68 },
  { key: "timeValue", title: "时间价值", width: 68 },
  { key: "premium", title: "溢价率", width: 60 },
  { key: "moneyness", title: "虚实度%", width: 66 },
  { key: "leverage", title: "杠杆比率", width: 70 },
  { key: "realLeverage", title: "真实杠杆率", width: 80 },
  { key: "iv", title: "隐含波动率", width: 80 },
  { key: "hv", title: "历史波动率", width: 80 },
  { key: "theory", title: "理论价", width: 64 },
  { key: "delta", title: "Delta", width: 64 },
  { key: "gamma", title: "Gamma", width: 64 },
  { key: "theta", title: "Theta", width: 64 },
  { key: "vega", title: "Vega", width: 64 },
  { key: "rho", title: "Rho", width: 64 },
  { key: "exerciseRatio", title: "行权比例", width: 68 },
  { key: "strike", title: "行权价", width: 64 },
  { key: "expiry", title: "到期日", width: 80 },
  { key: "remainDays", title: "期权剩余天数", width: 92 },
  { key: "optionType", title: "期权类型", width: 68 },
];

const SUMMARY: Column[] = [
  { key: "name", title: "合约名称", width: 116 },
  { key: "last", title: "最新", width: 78 },
  { key: "change", title: "涨跌", width: 66 },
  { key: "changePct", title: "涨幅%", width: 66 },
  { key: "volume", title: "期权成交量", width: 86 },
  { key: "interest", title: "期权持仓量", width: 86 },
  { key: "callVolume", title: "看涨成交量", width: 86 },
  { key: "putVolume", title: "看跌成交量", width: 86 },
  { key: "callInterest", title: "看涨持仓量", width: 86 },
  { key: "putInterest", title: "看跌持仓量", width: 86 },
];

const CASH_PAGES = ["中金所期权", "上交所期权", "深交所期权"];
const INDEX_VIX: Record<string, string> = { "沪深300": "300股指", "上证50": "50股指", "中证1000": "1000股指" };

type Strike = { symbol: string; strike: string; call?: ContractLookupDto; put?: ContractLookupDto };

/** The product as the volatility and synthetic contracts write it: 深证300ETF is SZ300ETF. */
function shortProduct(product: string): string {
  return product.replace("上证50ETF", "50ETF").replace("深证", "SZ").replace("上证", "SH");
}

let vixSymbols: Map<string, string> | undefined;

/** The VIX contract of a product tab, such as 铁矿石VIX or SZ300VIX. */
export function optionVixSymbol(product: string): string {
  if (!product) return "";
  try {
    if (!vixSymbols?.size) vixSymbols = new Map(Core.optionVixContracts(0).map((row) => [row.name, row.symbol]));
  } catch {
    return "";
  }
  const name = INDEX_VIX[product] ?? shortProduct(product);
  return vixSymbols.get(`${name}VIX`) ?? vixSymbols.get(`${name.replace("ETF", "")}VIX`) ?? "";
}

/** The synthetic future of a month of index and ETF options. */
export function syntheticSymbol(page: string, product: string, series: string): string {
  if (!CASH_PAGES.includes(page) || !series) return "";
  const month = /\d{4}A?$/.exec(series)?.[0] ?? "";
  return page === "中金所期权" ? `${series}合成期货` : `${shortProduct(product)}${month}合成期货`;
}

/** The months of a product, the nearest first; 序列期权 (MS) and adjusted contracts (A) follow their month. */
export function optionSeries(rows: ContractLookupDto[]): string[] {
  const order = new Map<string, string>();
  for (const row of rows) {
    if (!row.monthCode || order.has(row.monthCode)) continue;
    const month = /(\d{3,4})(\D*)$/.exec(row.monthCode);
    order.set(row.monthCode, `${(month?.[1] ?? "").padStart(4, "2")}${month?.[2] ?? ""}`);
  }
  return [...order.keys()].sort((left, right) => (order.get(left)! < order.get(right)! ? -1 : 1));
}

/** The chosen month, the one of the contract last used in QuantFalcon, or the nearest that is still traded. */
export function preferredSeries(rows: ContractLookupDto[], series: string[], selected: string, remembered: string): string {
  if (selected && series.includes(selected)) return selected;
  const open = new Set(rows.filter((row) => Number(remainDays(row.lastTradeDate)) >= 0).map((row) => row.monthCode));
  const regular = series.filter((name) => open.has(name) && /\d$/.test(name));
  const used = remembered && rows.find((row) => row.underlying === remembered && regular.includes(row.monthCode));
  return (used ? used.monthCode : regular[0]) ?? series[0] ?? "";
}

function lookup(symbol: string): ContractLookupDto | null {
  if (!symbol) return null;
  try {
    const row = Core.lookupContract(symbol);
    return row.resolved ? row : null;
  } catch {
    return null;
  }
}

function toneClass(tone: QuoteCell["tone"]) {
  return tone === "up" ? "text-up" : tone === "down" ? "text-down" : tone === "normal" ? "text-foreground" : "text-white";
}

function chainCell(row: ContractLookupDto, key: string, quote: ReturnType<typeof quoteNumbers>, european: boolean): QuoteCell {
  if (key === "strike") return quoteText(row.strike);
  if (key === "expiry") return quoteText((row.lastTradeDate || "").replaceAll("-", ""));
  if (key === "remainDays") return quoteText(remainDays(row.lastTradeDate));
  if (key === "optionType") return quoteText(european ? "欧式" : "美式");
  if (key === "exerciseRatio") return quoteText("1.0000");
  if (key === "openInterest" && Number(row.openInterest) === 0) return { text: "----", tone: "normal" };
  const known = optionCell(row, key) ?? quote[key as keyof typeof quote] ?? quoteText();
  if (known.tone !== "missing") return known;
  const base = quote.previousSettlement.tone !== "missing";
  if (key === "change" && base) return { text: (0).toFixed(Number(row.decimal) || 0), tone: "neutral" };
  if (key === "changePct" && base) return { text: "0.00%", tone: "neutral" };
  if (key === "volume" && base) return { text: "0", tone: "normal" };
  return { text: "----", tone: "missing" };
}

function Side(props: { row?: ContractLookupDto; columns: Column[]; call: boolean; inMoney: boolean; european: boolean; selected?: boolean; onPress: (symbol: string, clickCount?: number) => void }) {
  const quote = computed(() => (props.row ? quoteNumbers(props.row) : undefined));
  return (
    <View
      class={`h-full min-w-0 flex-1 flex-row items-center ${props.call ? "justify-end" : ""} ${props.selected ? "bg-[#173a5e] hover:bg-[#173a5e]" : props.inMoney ? "bg-[#27120f] hover:bg-accent active:opacity-70" : "bg-[#141f14] hover:bg-accent active:opacity-70"}`}
      accessibilityLabel={props.row ? `查看 ${props.row.symbol}` : ""}
      accessibilityState={{ selected: !!props.selected }}
      onPress={(event) => { if (props.row) props.onPress(props.row.symbol, event?.clickCount); }}
    >
      {props.columns.map((column) => {
        const cell = () => {
          const numbers = quote();
          return props.row && numbers ? chainCell(props.row, column.key, numbers, props.european) : { text: "", tone: "missing" as const };
        };
        return (
          <View class="shrink-0 px-1" style={{ width: column.width }}>
            <Text class={`text-right ${toneClass(cell().tone)}`} style={{ fontSize: 13, numberOfLines: 1 }}>{cell().text}</Text>
          </View>
        );
      })}
    </View>
  );
}

function SummaryRow(props: { quote: ContractLookupDto | null; name: string; totals?: Partial<OptionTotalsDto>; cash: boolean }) {
  const numbers = computed(() => (props.quote ? quoteNumbers({ ...props.quote, basis: props.cash ? "close" : "settlement" }) : undefined));
  const cell = (key: string): QuoteCell => {
    if (key === "name") return { text: props.name, tone: "normal" };
    if (key === "last" || key === "change" || key === "changePct") {
      const known = numbers()?.[key];
      return known && known.tone !== "missing" ? known : { text: "----", tone: "missing" };
    }
    const value = Number(props.totals?.[key as keyof OptionTotalsDto] || "");
    return value > 0 ? { text: value.toFixed(0), tone: "normal" } : { text: "----", tone: "missing" };
  };
  return (
    <View class="h-[22px] flex-row items-center" accessibilityLabel={props.name}>
      {SUMMARY.map((column) => (
        <View class="shrink-0 px-1" style={{ width: column.width }}>
          <Text class={`text-right ${toneClass(cell(column.key).tone)}`} style={{ fontSize: 13, numberOfLines: 1 }}>{cell(column.key).text}</Text>
        </View>
      ))}
    </View>
  );
}

function sum(rows: ContractLookupDto[], side: string, field: "volume" | "openInterest"): string {
  return String(rows.reduce((total, row) => total + (side && row.optionType !== side ? 0 : Number(row[field]) || 0), 0));
}

const columnPage = signal(0);

export function OptionChain(props: {
  page: string;
  product: string;
  rows: ContractLookupDto[];
  series: string;
  seriesList: string[];
  width: number;
  followHint: boolean;
  onSeries: (series: string) => void;
  onDismissFollowHint: () => void;
  highlighted: () => string;
  onPress: (symbol: string, clickCount?: number) => void;
}) {
  const menu = signal(false);
  const cash = () => CASH_PAGES.includes(props.page);
  const underlying = computed(() => {
    liveQuoteTick();
    return lookup(props.rows[0]?.underlying ?? "");
  });
  const vix = computed(() => {
    liveQuoteTick();
    return lookup(optionVixSymbol(props.product));
  });
  const synthetic = computed(() => {
    liveQuoteTick();
    return lookup(syntheticSymbol(props.page, props.product, props.series));
  });
  const totals = computed(() => {
    liveQuoteTick();
    try {
      return Core.optionTotals([underlying()?.symbol ?? "", vix()?.symbol ?? ""]);
    } catch {
      return [];
    }
  });
  /** The month on screen, added up. */
  const monthTotals = computed((): Partial<OptionTotalsDto> => ({
    volume: sum(props.rows, "", "volume"),
    interest: sum(props.rows, "", "openInterest"),
    callVolume: sum(props.rows, "看涨", "volume"),
    putVolume: sum(props.rows, "看跌", "volume"),
    callInterest: sum(props.rows, "看涨", "openInterest"),
    putInterest: sum(props.rows, "看跌", "openInterest"),
  }));
  let shown: Strike[] = [];
  const strikes = computed(() => {
    const before = new Map(shown.map((item) => [item.symbol, item]));
    const found = new Map<string, Strike>();
    for (const row of props.rows) {
      const key = `${row.monthCode}|${row.strike}`;
      const item = found.get(key) ?? { symbol: key, strike: row.strike };
      if (row.optionType === "看跌") item.put = row;
      else item.call = row;
      found.set(key, item);
    }
    // A row whose two options did not change stays the same object and is not drawn again.
    return (shown = [...found.values()]
      .sort((left, right) => Number(right.strike) - Number(left.strike))
      .map((item) => {
        const old = before.get(item.symbol);
        return old && old.call === item.call && old.put === item.put ? old : item;
      }));
  });
  const price = computed(() => {
    const quote = underlying();
    return Number(quote?.last) || Number(cash() ? quote?.previousClose : quote?.previousSettlement) || 0;
  });
  const atTheMoney = computed(() => {
    const at = price();
    if (!at) return "";
    let best = "";
    for (const item of strikes()) {
      if (!best || Math.abs(Number(item.strike) - at) < Math.abs(Number(best) - at)) best = item.strike;
    }
    return best;
  });
  const digits = computed(() => Math.max(0, ...strikes().map((item) => (item.strike.split(".")[1] ?? "").length)));
  const strikeText = (strike: string) => Number(strike).toFixed(digits() ? Math.max(digits(), cash() ? 3 : 0) : 0);
  /** The columns that fit beside the strikes, a screen at a time. */
  const pages = computed(() => {
    const room = Math.max(200, (props.width - CENTER) / 2 - ARROWS);
    const out: Column[][] = [[]];
    let used = 0;
    for (const column of COLUMNS) {
      if (used + column.width > room && out[out.length - 1].length > 0) {
        out.push([]);
        used = 0;
      }
      out[out.length - 1].push(column);
      used += column.width;
    }
    return out;
  });
  const shownPage = () => Math.min(columnPage(), pages().length - 1);
  const puts = computed(() => pages()[shownPage()]);
  const calls = computed(() => puts().slice().reverse());
  const seriesName = () => {
    const name = props.rows[0]?.name ?? "";
    const at = name.indexOf(props.series.replace(/A$/, ""));
    return at > 0 ? name.slice(0, at) : props.product;
  };
  const expiry = () => (props.rows[0]?.lastTradeDate ?? "").replaceAll("-", "");
  const header = (column: Column) => (
    <View class="shrink-0 px-1" style={{ width: column.width }}>
      <Text class="text-right text-[#3ec8c8]" style={{ fontSize: 12, numberOfLines: 1 }}>{column.title}</Text>
    </View>
  );
  const arrow = (label: string, text: string, step: number) => (
    <Text
      class={`px-1 active:opacity-50 ${pages()[shownPage() + step] ? "text-[#c8c8c8]" : "text-[#606060]"}`}
      style={{ fontSize: 11 }}
      accessibilityLabel={label}
      onPress={() => { if (pages()[shownPage() + step]) columnPage.set(shownPage() + step); }}
    >
      {text}
    </Text>
  );
  return (
    <View class="relative min-h-0 flex-1 flex-col bg-background">
      <View class="shrink-0 flex-row border-b border-[#8a1f1f] pb-1 pt-1">
        <View class="w-[208px] shrink-0 pl-3">
          <View class="h-[20px] justify-center"><Text class="text-[#3ec8c8]" style={{ fontSize: 12 }}>期权标的</Text></View>
          <View class="h-[22px] flex-row items-center">
            <Text class="mr-1 text-white" style={{ fontSize: 13 }}>{seriesName()}</Text>
            <View
              class="h-[20px] min-w-0 flex-1 flex-row items-center justify-between border border-[#606060] px-1 active:bg-accent"
              accessibilityLabel="期权标的月份"
              onPress={() => menu.set(!menu())}
            >
              <Text class="text-white" style={{ fontSize: 13, numberOfLines: 1 }}>{props.series}</Text>
              <Text class="text-[#b0b0b0]" style={{ fontSize: 9 }}>▼</Text>
            </View>
          </View>
          <View class="h-[22px] justify-center">
            <Text class="text-center text-[#b8b8b8]" style={{ fontSize: 12, numberOfLines: 1 }} accessibilityLabel="到期日">
              {expiry() ? `到期日${expiry()}（剩余${remainDays(expiry())}天）` : ""}
            </Text>
          </View>
        </View>
        <View class="min-w-0 flex-1 flex-col overflow-hidden">
          <View class="h-[20px] flex-row items-center">{SUMMARY.map(header)}</View>
          <If when={props.rows.length > 0}>
            <SummaryRow quote={underlying()} name={underlying()?.name ?? ""} totals={totals()[0]} cash={cash()} />
          </If>
          <If when={props.rows.length > 0 && !!vix()}>
            <SummaryRow quote={vix()} name={vix()?.name ?? ""} totals={cash() ? totals()[0] : totals()[1]} cash={false} />
          </If>
          <If when={props.rows.length > 0 && !!synthetic()}>
            <SummaryRow quote={synthetic()} name="合成期货" totals={monthTotals()} cash={false} />
          </If>
        </View>
      </View>
      <View class="h-[24px] shrink-0 flex-row items-center border-b border-[#8a1f1f]">
        <View class="min-w-0 flex-1 flex-row justify-end">{calls().map(header)}</View>
        <View class="shrink-0 flex-row" style={{ width: CENTER }}>
          <Text class="w-9 text-center text-[#3ec8c8]" style={{ fontSize: 12 }}>看涨</Text>
          <Text class="min-w-0 flex-1 text-center text-[#3ec8c8]" style={{ fontSize: 12 }}>〈行权价〉</Text>
          <Text class="w-9 text-center text-[#3ec8c8]" style={{ fontSize: 12 }}>看跌</Text>
        </View>
        <View class="min-w-0 flex-1 flex-row">
          {puts().map(header)}
          <View class="flex-1" />
          {arrow("前面的列", "◀", -1)}
          {arrow("后面的列", "▶", 1)}
        </View>
      </View>
      <List
        class="min-h-0 flex-1"
        accessibilityLabel="合约行"
        each={strikes()}
        keyExtractor={(item) => item.symbol}
        estimatedItemSize={ROW}
      >
        {(item) => (
          <View class="flex-row items-center" style={{ height: ROW }}>
            <Side row={item().call} columns={calls()} call inMoney={price() > 0 && Number(item().strike) < price()} european={cash()} selected={!!item().call && props.highlighted() === item().call?.symbol} onPress={props.onPress} />
            <View class="h-full shrink-0 flex-row items-center" style={{ width: CENTER }}>
              <Text class="w-9 text-center text-[#3ec8c8]" style={{ fontSize: 13 }}>{item().call ? "C" : ""}</Text>
              <Text class={`min-w-0 flex-1 text-center text-[#3ec8c8] ${item().strike === atTheMoney() ? "underline" : ""}`} style={{ fontSize: 13 }}>
                {strikeText(item().strike)}
              </Text>
              <Text class="w-9 text-center text-[#3ec8c8]" style={{ fontSize: 13 }}>{item().put ? "P" : ""}</Text>
            </View>
            <Side row={item().put} columns={puts()} call={false} inMoney={price() > 0 && Number(item().strike) > price()} european={cash()} selected={!!item().put && props.highlighted() === item().put?.symbol} onPress={props.onPress} />
          </View>
        )}
      </List>
      {props.page === "我的关注" && props.rows.length === 0 && props.followHint ? (
        <View class="absolute bottom-2 left-2 w-64 bg-[#fdfbd8] px-3 py-2">
          <Text style={{ fontSize: 12 }} class="text-[#303030]">可以在 QuantFalcon 里管理关注的期权品种</Text>
          <Text class="mt-1 text-right text-[#2f7fd6] active:opacity-60" style={{ fontSize: 12 }} accessibilityLabel="不需提醒" onPress={props.onDismissFollowHint}>
            不需提醒
          </Text>
        </View>
      ) : null}
      {menu() && props.seriesList.length > 0 ? (
        <View class="absolute left-2 top-[46px] z-20 w-[196px] border border-[#606060] bg-[#1c1e22]" accessibilityLabel="期权月份">
          <Scroll style={{ height: Math.min(320, props.seriesList.length * 24) }}>
            {props.seriesList.map((series) => (
              <View
                class={`h-6 justify-center px-2 hover:bg-accent active:opacity-70 ${series === props.series ? "bg-[#33373e]" : ""}`}
                accessibilityLabel={series}
                onPress={() => {
                  menu.set(false);
                  props.onSeries(series);
                }}
              >
                <Text style={{ fontSize: 13 }} class="text-white">{series}</Text>
              </View>
            ))}
          </Scroll>
        </View>
      ) : null}
    </View>
  );
}
