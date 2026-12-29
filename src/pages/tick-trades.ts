// SPDX-License-Identifier: GPL-3.0-only
import type { LiveTickDto } from "quantfalcon-native";

export type SessionTrade = {
  timeUnix: number;
  price: number;
  volume: number;
  /** 0 is an active buy, 1 an active sell. */
  flag: number;
  openInterestDelta: number;
  /** Empty when the previous open interest is unknown. */
  kind: string;
};

export const SLICE_KINDS = ["多开", "空平", "空开", "多平", "双开", "双平", "多换", "空换"] as const;

export type CountedVolume = { volume: number; count: number };

export type TradeSlice = {
  /** Beijing clock of the slice end, or 总计. */
  label: string;
  average: number;
  volume: number;
  count: number;
  openInterestDelta: number;
  buy: CountedVolume;
  sell: CountedVolume;
  kinds: Record<string, CountedVolume>;
};

export type TradeFilter = {
  from: string;
  to: string;
  measure: "现手" | "增减仓";
  threshold: number;
  side: "综合" | "主动买" | "主动卖";
  kind: string;
};

const DAY = 86400;

export function clockSeconds(timeUnix: number): number {
  return (((timeUnix + 8 * 3600) % DAY) + DAY) % DAY;
}

export function clockText(timeUnix: number): string {
  if (!Number.isFinite(timeUnix) || timeUnix <= 0) return "--:--:--";
  const seconds = clockSeconds(timeUnix);
  const pad = (value: number) => String(value).padStart(2, "0");
  return `${pad(Math.floor(seconds / 3600))}:${pad(Math.floor((seconds % 3600) / 60))}:${pad(seconds % 60)}`;
}

/** Seconds of `HH:MM:SS`, or null when the text is not a clock. */
export function parseClock(text: string): number | null {
  const match = /^(\d{1,2}):(\d{1,2}):(\d{1,2})$/.exec(text.trim());
  if (!match) return null;
  const [hour, minute, second] = [Number(match[1]), Number(match[2]), Number(match[3])];
  if (hour > 23 || minute > 59 || second > 59) return null;
  return hour * 3600 + minute * 60 + second;
}

export function openCloseKind(flag: number, openInterestDelta: number, volume: number): string {
  if (flag !== 0 && flag !== 1) return "";
  if (openInterestDelta === 0) return flag === 0 ? "多换" : "空换";
  const paired = Math.abs(Math.abs(openInterestDelta) - volume) < 1e-6;
  if (openInterestDelta > 0) return paired ? "双开" : flag === 0 ? "多开" : "空开";
  return paired ? "双平" : flag === 0 ? "空平" : "多平";
}

/** The opening trade compares against the previous session's open interest. */
export function sessionTrades(ticks: LiveTickDto[], previousInterest: number | null): SessionTrade[] {
  const trades: SessionTrade[] = [];
  let volumeBefore = 0;
  let interestBefore = previousInterest;
  for (const tick of ticks) {
    const cumulative = Number(tick.volume);
    const interest = Number(tick.openInterest);
    const volume = cumulative - volumeBefore;
    if (!(volume > 0)) continue;
    const known = interestBefore != null && interest > 0;
    const openInterestDelta = known ? interest - (interestBefore ?? 0) : 0;
    const price = Number(tick.price);
    if (Number.isFinite(price)) {
      trades.push({
        timeUnix: Number(tick.timeUnix),
        price,
        volume,
        flag: Number(tick.flag),
        openInterestDelta,
        kind: known ? openCloseKind(Number(tick.flag), openInterestDelta, volume) : "",
      });
    }
    volumeBefore = cumulative;
    interestBefore = interest;
  }
  return trades;
}

export function mergeSessionTicks(current: LiveTickDto[], incoming: LiveTickDto[]): LiveTickDto[] {
  const first = incoming[0];
  const last = incoming[incoming.length - 1];
  if (!first || !last) return current;
  const currentLast = current[current.length - 1];
  if (!currentLast || Number(last.volume) < Number(currentLast.volume)) return incoming;
  const kept = current.filter(
    (tick) =>
      Number(tick.timeUnix) < Number(first.timeUnix) ||
      (Number(tick.timeUnix) === Number(first.timeUnix) && Number(tick.volume) < Number(first.volume)),
  );
  return [...kept, ...incoming];
}

export function filterTrades(trades: SessionTrade[], filter: TradeFilter): SessionTrade[] {
  const first = trades[0];
  if (!first) return [];
  // Night sessions cross midnight, so clocks count from just before the first trade.
  const base = clockSeconds(first.timeUnix) - 60;
  const offset = (clock: number) => (((clock - base) % DAY) + DAY) % DAY;
  const from = parseClock(filter.from);
  const to = parseClock(filter.to);
  return trades.filter((trade) => {
    const at = offset(clockSeconds(trade.timeUnix));
    if (from != null && at < offset(from)) return false;
    if (to != null && at > offset(to)) return false;
    const size = filter.measure === "现手" ? trade.volume : Math.abs(trade.openInterestDelta);
    if (size < filter.threshold) return false;
    if (filter.side === "主动买" && trade.flag !== 0) return false;
    if (filter.side === "主动卖" && trade.flag !== 1) return false;
    return filter.kind === "全部" || trade.kind === filter.kind;
  });
}

export type PriceLevel = { price: number; volume: number; buy: CountedVolume; sell: CountedVolume };

/** Traded volume by price, highest price first. */
export function priceLevels(trades: SessionTrade[]): PriceLevel[] {
  const levels = new Map<number, PriceLevel>();
  for (const trade of trades) {
    let level = levels.get(trade.price);
    if (!level) {
      level = { price: trade.price, volume: 0, buy: { volume: 0, count: 0 }, sell: { volume: 0, count: 0 } };
      levels.set(trade.price, level);
    }
    level.volume += trade.volume;
    const side = trade.flag === 0 ? level.buy : trade.flag === 1 ? level.sell : null;
    if (side) {
      side.volume += trade.volume;
      side.count += 1;
    }
  }
  return [...levels.values()].sort((left, right) => right.price - left.price);
}

export function priceLabelStep(rows: number): number {
  return Math.max(1, Math.ceil(rows / 9));
}

function summarize(label: string, trades: SessionTrade[]): TradeSlice {
  const slice: TradeSlice = {
    label,
    average: Number.NaN,
    volume: 0,
    count: trades.length,
    openInterestDelta: 0,
    buy: { volume: 0, count: 0 },
    sell: { volume: 0, count: 0 },
    kinds: Object.fromEntries(SLICE_KINDS.map((kind) => [kind, { volume: 0, count: 0 }])),
  };
  let amount = 0;
  const add = (target: CountedVolume | undefined, volume: number) => {
    if (!target) return;
    target.volume += volume;
    target.count += 1;
  };
  for (const trade of trades) {
    slice.volume += trade.volume;
    slice.openInterestDelta += trade.openInterestDelta;
    amount += trade.volume * trade.price;
    add(trade.flag === 0 ? slice.buy : trade.flag === 1 ? slice.sell : undefined, trade.volume);
    add(slice.kinds[trade.kind], trade.volume);
  }
  if (slice.volume > 0) slice.average = amount / slice.volume;
  return slice;
}

/** Slices are labelled by their end; the total's average is the mean of the slice averages. */
export function sliceTrades(trades: SessionTrade[], minutes: number): TradeSlice[] {
  if (trades.length === 0) return [];
  const span = Math.max(1, Math.floor(minutes) || 1) * 60;
  const groups = new Map<number, SessionTrade[]>();
  for (const trade of trades) {
    const end = (Math.floor(trade.timeUnix / span) + 1) * span;
    const group = groups.get(end);
    if (group) group.push(trade);
    else groups.set(end, [trade]);
  }
  const slices = [...groups.entries()]
    .sort((left, right) => left[0] - right[0])
    .map(([end, group]) => summarize(clockText(end), group));
  const total = summarize("总计", trades);
  total.average = slices.reduce((sum, slice) => sum + slice.average, 0) / slices.length;
  return [...slices, total];
}
