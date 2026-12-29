// SPDX-License-Identifier: GPL-3.0-only
export const quoteBlank = "—";

type QuoteTone = "normal" | "neutral" | "missing" | "up" | "down";
export type QuoteCell = { text: string; tone: QuoteTone; /** The price sits on its limit. */ limit?: "up" | "down" };

type QuoteInput = {
  last?: string;
  bid?: string;
  ask?: string;
  open?: string;
  high?: string;
  low?: string;
  settlement?: string;
  previousSettlement?: string;
  previousClose?: string;
  change?: string;
  decimal?: string;
  volume?: string;
  openInterest?: string;
  bidVolume?: string;
  askVolume?: string;
  deltaVolume?: string;
  deltaOpi?: string;
  todayDeltaOpi?: string;
  weekBase?: string;
  monthBase?: string;
  speed?: string;
  deltaLast?: string;
  deposited?: string;
  fundFlow?: string;
  optionVolume?: string;
  optionInterest?: string;
  /// Stocks, FX, and London gold change against yesterday's close. Shanghai gold uses settlement.
  basis?: "close" | "settlement";
};

function value(raw?: string): number | undefined {
  if (!raw?.trim()) return undefined;
  const parsed = Number(raw);
  return Number.isFinite(parsed) ? parsed : undefined;
}

function digits(raw?: string): number | undefined {
  const parsed = value(raw);
  return parsed !== undefined && Number.isInteger(parsed) && parsed >= 0 && parsed <= 12 ? parsed : undefined;
}

function fixed(n: number, precision: number): string {
  const text = n.toFixed(precision);
  return Number(text) === 0 ? (0).toFixed(precision) : text;
}

function tone(n?: number): QuoteTone {
  return n === undefined || n === 0 ? "neutral" : n > 0 ? "up" : "down";
}

export function quoteText(text?: string): QuoteCell {
  return text && text !== quoteBlank ? { text, tone: "normal" } : { text: quoteBlank, tone: "missing" };
}

export function quoteDate(text?: string, symbol = "", market = ""): QuoteCell {
  const raw = text?.trim() ?? "";
  const date = raw.length === 10 && raw[4] === "-" && raw[7] === "-"
    ? `${raw.slice(0, 4)}${raw.slice(5, 7)}${raw.slice(8, 10)}`
    : raw;
  if (date.length !== 8 || date.split("").some((ch) => ch < "0" || ch > "9")) return quoteText();
  // The local lastdate files can still refer to the prior contract on a reused NameID.
  if (["CFFEX", "SHFE", "DCE", "CZCE", "GFEX", "INE"].includes(market)) {
    const delivery = /^[A-Z]+(\d{1,2})(0[1-9]|1[0-2])$/i.exec(symbol);
    if (delivery && (delivery[1].length === 2 || market === "CZCE")) {
      const years = delivery[1].length === 2 ? 100 : 10;
      const releaseMonth = Number(delivery[1]) * 12 + Number(delivery[2]);
      const expiryMonth = Number(date.slice(0, 4)) % years * 12 + Number(date.slice(4, 6));
      const gap = Math.abs(releaseMonth - expiryMonth);
      if (Math.min(gap, years * 12 - gap) >= 12) return quoteText();
    }
  }
  return quoteText(date);
}

export function quoteTradeUnit(unit?: string, label?: string): QuoteCell {
  return quoteText(unit && label ? `${unit}${label}` : "");
}

/** What a change is measured against: 昨结算, or 昨收 for contracts without a settlement. */
export function changeBase(row?: { previousSettlement?: string; previousClose?: string } | null): string {
  if (!row) return "";
  return (Number(row.previousSettlement) > 0 ? row.previousSettlement : row.previousClose) ?? "";
}

export function quoteNumbers(row: QuoteInput) {
  const precision = digits(row.decimal);
  const quotePrice = (raw?: string) => {
    const n = value(raw);
    // QuantFalcon sends 0 in unfilled price slots. A 0 quantity is valid.
    if (n === undefined || n === 0) return undefined;
    return precision === undefined ? n : Number(fixed(n, precision));
  };
  const compareDigits = precision ?? 8;
  const baseText = row.basis === "close" ? row.previousClose : changeBase(row);
  const base = quotePrice(baseText);
  const exact = (raw?: string) => value(raw) ?? 0;
  const last = quotePrice(row.last);
  const change = last === undefined
    ? undefined
    : base === undefined ? value(row.change) : Number(fixed(exact(row.last) - exact(baseText), compareDigits));
  const move = tone(change);
  const price = (raw?: string, reference?: number): QuoteCell => {
    const n = quotePrice(raw);
    if (n === undefined) return quoteText();
    return {
      text: precision === undefined ? String(n) : fixed(n, precision),
      tone: tone(reference === undefined ? undefined : Number(fixed(n - reference, compareDigits))),
    };
  };
  const formatted = (n: number | undefined, decimals: number, color: QuoteTone, suffix = ""): QuoteCell =>
    n === undefined ? quoteText() : { text: `${fixed(n, decimals)}${suffix}`, tone: color };
  const quantity = (raw?: string, allowNegative = false) => {
    const n = value(raw);
    return formatted(n !== undefined && (n >= 0 || allowNegative) ? n : undefined, 0, "normal");
  };
  const volume = value(row.volume);
  const interest = value(row.openInterest);
  const open = quotePrice(row.open);
  const high = quotePrice(row.high);
  const low = quotePrice(row.low);
  const span = high !== undefined && low !== undefined ? high - low : undefined;
  const trend = last !== undefined && open !== undefined && span !== undefined && Math.abs(span) > 1e-6
    ? (last - open) / span
    : undefined;
  const period = (baseRaw?: string) => {
    const basePrice = value(baseRaw);
    if (last === undefined || basePrice === undefined || Math.abs(basePrice) <= 1e-6) return undefined;
    return (last - basePrice) * 100 / Math.abs(basePrice);
  };
  const week = period(row.weekBase);
  const month = period(row.monthBase);
  const speed = value(row.speed);
  const capital = (raw: string | undefined, signed: boolean): QuoteCell => {
    const n = value(raw);
    if (n === undefined) return quoteText();
    const abs = Math.abs(n);
    const text = signed
      ? abs > 1e8 ? `${fixed(n / 1e8, 2)}亿` : abs > 1e5 ? `${(n / 1e4).toFixed(0)}万` : n.toFixed(0)
      : n > 1e8 ? `${fixed(n / 1e8, 2)}亿` : n > 1e5 ? `${(n / 1e4).toFixed(0)}万` : n.toFixed(0);
    return { text, tone: signed ? tone(n) : "normal" };
  };
  const current = value(row.deltaVolume);
  const optionQuantity = (raw?: string): QuoteCell => {
    const n = value(raw);
    if (n === undefined) return quoteText();
    if (Math.abs(n) < 1.1920929e-7) return { text: "----", tone: "missing" };
    return formatted(n, 0, "normal");
  };
  return {
    direction: change ? { text: change > 0 ? "↑" : "↓", tone: move } : quoteText(),
    last: { ...price(row.last, base), tone: last === undefined ? "missing" as const : move },
    change: change === undefined ? quoteText() : {
      text: precision === undefined ? String(change) : fixed(change, precision), tone: move,
    },
    changePct: change === undefined || !base ? quoteText() : { text: `${(change / Math.abs(base) * 100).toFixed(2)}%`, tone: move },
    bid: price(row.bid, base),
    ask: price(row.ask, base),
    open: price(row.open, base),
    high: price(row.high, base),
    low: price(row.low, base),
    settlement: price(row.settlement, base),
    previousSettlement: price(row.previousSettlement),
    previousClose: price(row.previousClose),
    volume: quantity(row.volume),
    openInterest: quantity(row.openInterest),
    bidVolume: quantity(row.bidVolume),
    askVolume: quantity(row.askVolume),
    currentVolume: formatted(current !== undefined && current > 0 ? current : undefined, 0, "normal"),
    dailyInterest: quantity(row.todayDeltaOpi, true),
    currentChange: formatted(value(row.deltaLast) ?? (base === undefined ? undefined : 0), precision ?? 0, tone(value(row.deltaLast))),
    currentInterest: formatted(value(row.deltaOpi), 0, tone(value(row.deltaOpi))),
    speculation: formatted(volume !== undefined && volume >= 0 && interest !== undefined && interest > 0
      ? volume / interest : undefined, 2, "normal"),
    weekChange: formatted(week, 2, tone(week), "%"),
    monthChange: formatted(month, 2, tone(month), "%"),
    trend: formatted(trend !== undefined && Math.abs(trend) >= 1e-6 ? trend : undefined, 2, "normal"),
    speed: formatted(speed === undefined ? undefined : speed * 100, 2, tone(speed), "%"),
    deposited: capital(row.deposited, false),
    fundFlow: capital(row.fundFlow, true),
    pitVolume: optionQuantity(row.optionVolume),
    pitInterest: optionQuantity(row.optionInterest),
  };
}
