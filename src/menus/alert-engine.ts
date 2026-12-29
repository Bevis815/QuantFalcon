// SPDX-License-Identifier: GPL-3.0-only
/** Conditions shared by 批量预警 and 市场雷达. Pure: no quotes are read here. */

export interface MarketSample {
  last: number;
  high: number;
  low: number;
  /** Yesterday's settlement, or the previous close where there is none. */
  base: number;
  riseLimit: number;
  fallLimit: number;
  bidVolume: number;
  askVolume: number;
  /** Volume of the latest trade. */
  trade: number;
  /** Total volume; a changed total is a new trade. */
  volume: number;
  openInterest: number;
  /** 速涨 in percent, as the quote board shows it. */
  speed: number;
}

export type RuleKind =
  | "upper" | "lower" | "touchRise" | "touchFall" | "newHigh" | "newLow"
  | "rise" | "fall" | "fastUp" | "fastDown"
  | "bigBid" | "bigAsk" | "bigTrade" | "sealRise" | "sealFall" | "openRise" | "openFall";

export interface Rule {
  kind: RuleKind;
  /** A price, a percentage or a number of lots. 0 for a big order means the default threshold. */
  value?: number;
}

export const RULE_LABEL: Record<RuleKind, string> = {
  upper: "价格上限", lower: "价格下限", touchRise: "触及涨板", touchFall: "触及跌板",
  newHigh: "创今日新高", newLow: "创今日新低", rise: "涨幅", fall: "跌幅",
  fastUp: "快速上涨", fastDown: "快速下跌", bigBid: "申买大单", bigAsk: "申卖大单",
  bigTrade: "大单成交", sealRise: "封涨停板", sealFall: "封跌停板", openRise: "打开涨停", openFall: "打开跌停",
};

const PERCENT: RuleKind[] = ["rise", "fall", "fastUp", "fastDown"];
/** Events that compare two samples: they never hold on the first one. */
const CHANGES: RuleKind[] = ["newHigh", "newLow", "bigTrade", "openRise", "openFall"];

export function ruleText(rule: Rule): string {
  const label = RULE_LABEL[rule.kind];
  if (rule.kind === "upper") return `${label} ≥ ${rule.value}`;
  if (rule.kind === "lower") return `${label} ≤ ${rule.value}`;
  if (PERCENT.includes(rule.kind)) return `${label} ${rule.value}%`;
  if (rule.kind === "bigBid" || rule.kind === "bigAsk" || rule.kind === "bigTrade") {
    return rule.value ? `${label} ${rule.value}手` : label;
  }
  return label;
}

/** 大单的默认阈值：持仓量的 1/1000。 */
export function bigOrder(rule: Rule, sample: MarketSample): number {
  if (rule.value && rule.value > 0) return rule.value;
  return sample.openInterest > 0 ? sample.openInterest / 1000 : Infinity;
}

export function changePercent(sample: MarketSample): number {
  return sample.base > 0 ? ((sample.last - sample.base) / sample.base) * 100 : 0;
}

export function holds(rule: Rule, now: MarketSample, before?: MarketSample): boolean {
  if (!(now.last > 0)) return false;
  const value = rule.value ?? 0;
  const atRise = (s: MarketSample) => s.riseLimit > 0 && s.last >= s.riseLimit;
  const atFall = (s: MarketSample) => s.fallLimit > 0 && s.last <= s.fallLimit;
  switch (rule.kind) {
    case "upper": return value > 0 && now.last >= value;
    case "lower": return value > 0 && now.last <= value;
    case "touchRise": return atRise(now);
    case "touchFall": return atFall(now);
    case "newHigh": return !!before && before.high > 0 && now.high > before.high;
    case "newLow": return !!before && before.low > 0 && now.low > 0 && now.low < before.low;
    case "rise": return value > 0 && now.base > 0 && changePercent(now) >= value;
    case "fall": return value > 0 && now.base > 0 && changePercent(now) <= -value;
    case "fastUp": return value > 0 && now.speed >= value;
    case "fastDown": return value > 0 && now.speed <= -value;
    case "bigBid": return now.bidVolume >= bigOrder(rule, now);
    case "bigAsk": return now.askVolume >= bigOrder(rule, now);
    case "bigTrade": return !!before && now.volume > before.volume && now.trade >= bigOrder(rule, now);
    // At the limit with nobody on the other side of the book.
    case "sealRise": return atRise(now) && now.bidVolume > 0 && !(now.askVolume > 0);
    case "sealFall": return atFall(now) && now.askVolume > 0 && !(now.bidVolume > 0);
    case "openRise": return !!before && atRise(before) && !atRise(now);
    case "openFall": return !!before && atFall(before) && !atFall(now);
  }
}

export type Trigger = "once" | "repeat";

/**
 * Rules that go off with this sample. `once` keeps a rule silent after its first
 * hit; `repeat` lets it go off again after the condition stopped holding.
 */
export function fire(
  rules: Rule[],
  now: MarketSample,
  before: MarketSample | undefined,
  fired: ReadonlySet<string>,
  trigger: Trigger,
): Rule[] {
  return rules.filter((rule) => {
    if (!holds(rule, now, before)) return false;
    if (trigger === "once") return !fired.has(rule.kind);
    return CHANGES.includes(rule.kind) || !before || !holds(rule, before);
  });
}

/** Contracts the 8206 channel is asked for: the given groups in order, without repeats, up to the limit. */
export function mergeBoard(groups: string[][], limit: number): string[] {
  const seen = new Set<string>();
  for (const group of groups) {
    for (const symbol of group) {
      if (seen.size >= limit) return [...seen];
      const code = symbol.trim().toUpperCase();
      if (code) seen.add(code);
    }
  }
  return [...seen];
}

/** One day of the 网络状况 and CPU状态 reports. */
export interface RunDay {
  day: string;
  minutes: number;
  drops: number;
  cpuMinutes: number;
}

/** Adds to today's record and keeps the latest seven days. */
export function addRunDay(days: RunDay[], day: string, change: Partial<Omit<RunDay, "day">>): RunDay[] {
  const old = days.find((row) => row.day === day) ?? { day, minutes: 0, drops: 0, cpuMinutes: 0 };
  const next = {
    day,
    minutes: old.minutes + (change.minutes ?? 0),
    drops: old.drops + (change.drops ?? 0),
    cpuMinutes: old.cpuMinutes + (change.cpuMinutes ?? 0),
  };
  return [...days.filter((row) => row.day !== day), next].sort((a, b) => a.day.localeCompare(b.day)).slice(-7);
}

export function sumRunDays(days: RunDay[]) {
  return days.reduce(
    (sum, row) => ({
      minutes: sum.minutes + row.minutes,
      drops: sum.drops + row.drops,
      cpuMinutes: sum.cpuMinutes + row.cpuMinutes,
    }),
    { minutes: 0, drops: 0, cpuMinutes: 0 },
  );
}
