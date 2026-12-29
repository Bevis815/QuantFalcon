// SPDX-License-Identifier: GPL-3.0-only
import type { HistoricalTimesharePointDto } from "quantfalcon-native";

export const TIMESHARE_DAYS_MAX = 11;
export const TIMESHARE_DAYS_DEFAULT = 5;

export const PRICE_ROWS = 10;
export const VOLUME_ROWS = 5;

const DAY_MINUTES = 24 * 60;
const EVENING = 18 * 60;
const MORNING = 6 * 60;

export interface DaySource {
  tradeDate: string;
  previousSettlement: number;
  points: HistoricalTimesharePointDto[];
  /** False when the day follows a holiday, so that no night session led to it. */
  nightBefore: boolean;
}

export interface MinutePoint {
  price: number;
  average: number;
  volume: number;
  interest: number;
}

/** One trading day: a cell for every minute of its sessions. */
export interface TimeshareDay {
  date: string;
  settlement: number;
  /** Minute of the day of each cell, in trading order. */
  minutes: number[];
  /** Null before the first trade and after the latest minute. */
  points: (MinutePoint | null)[];
}

export interface TimeshareScale {
  center: number;
  /** Price distance from the centre line to the top and bottom borders. */
  span: number;
  volumeTop: number;
  interestLow: number;
  interestHigh: number;
}

const FUTURES_MARKETS = ["SHFE", "INE", "DCE", "CZCE", "GFEX"];

/** Evening minutes come first: they open the next trading day. */
function order(minute: number): number {
  return minute >= EVENING ? minute - DAY_MINUTES : minute;
}

function isNight(minute: number): boolean {
  return minute >= EVENING || minute < MORNING;
}

export function beijingMinute(unix: number): number {
  return Math.floor((((unix + 8 * 3600) % 86400) + 86400) % 86400 / 60);
}

function span(from: number, to: number): number[] {
  return Array.from({ length: to - from }, (_, index) => (from + index) % DAY_MINUTES);
}

const at = (hour: number, minute: number) => hour * 60 + minute;

export function sessionMinutes(market: string, seen: number[], night: boolean): number[] | null {
  if (market === "CFFEX") {
    const end = seen.some((minute) => minute > at(15, 0) && minute < EVENING) ? at(15, 15) : at(15, 0);
    return [...span(at(9, 29), at(11, 30)), ...span(at(13, 0), end)];
  }
  if (!FUTURES_MARKETS.includes(market)) return null;
  const day = [...span(at(8, 59), at(10, 15)), ...span(at(10, 30), at(11, 30)), ...span(at(13, 30), at(15, 0))];
  const latest = Math.max(...seen.filter(isNight).map(order), Number.NEGATIVE_INFINITY);
  if (!night || !Number.isFinite(latest)) return day;
  const end = latest <= order(at(23, 0)) ? at(23, 0) : latest <= at(1, 0) ? at(25, 0) : at(26, 30);
  return [...span(at(20, 59), end), ...day];
}

/** Trading day that a moment belongs to; evenings open the next weekday. */
export function tradingDateOf(unix: number): string {
  let days = Math.floor((unix + 8 * 3600) / 86400);
  if (beijingMinute(unix) >= EVENING) days += 1;
  const weekday = (((days + 4) % 7) + 7) % 7;
  if (weekday === 6) days += 2;
  if (weekday === 0) days += 1;
  return new Date(days * 86400000).toISOString().slice(0, 10);
}

/** Whether `unix` lies in a session of the day's timetable, weekends left out. */
export function inSession(day: TimeshareDay, unix: number): boolean {
  const minute = beijingMinute(unix);
  const weekday = new Date((unix + 8 * 3600) * 1000).getUTCDay();
  const open = minute < MORNING ? weekday >= 2 : weekday >= 1 && weekday <= 5;
  return open && day.minutes.includes(minute);
}

export function layoutDays(sources: DaySource[], market: string, now: number): TimeshareDay[] {
  const seen = sources.flatMap((source) => source.points.map((point) => beijingMinute(point.timeUnix)));
  return sources.map((source, index) => {
    const own = source.points.map((point) => beijingMinute(point.timeUnix));
    const minutes =
      sessionMinutes(market, seen, own.some(isNight) || source.nightBefore) ??
      [...new Set(own)].sort((a, b) => order(a) - order(b));
    const orders = minutes.map(order);
    const points: (MinutePoint | null)[] = minutes.map(() => null);
    source.points.forEach((point, record) => {
      const key = order(own[record]);
      let cell = 0;
      while (cell + 1 < orders.length && orders[cell + 1] <= key) cell += 1;
      const before = points[cell];
      points[cell] = {
        price: point.price,
        average: point.average,
        volume: (before?.volume ?? 0) + point.volume,
        interest: point.openInterest,
      };
    });
    // A minute without a trade repeats the one before it, with no volume.
    const live = index === sources.length - 1 && tradingDateOf(now) === source.tradeDate;
    const until = live ? order(beijingMinute(now)) : Number.POSITIVE_INFINITY;
    let last: MinutePoint | null = null;
    points.forEach((point, cell) => {
      if (point) last = point;
      else if (last && orders[cell] <= until) points[cell] = { ...last, volume: 0 };
    });
    return { date: source.tradeDate, settlement: source.previousSettlement, minutes, points };
  });
}

export function timeshareScale(days: TimeshareDay[]): TimeshareScale {
  const points = days.flatMap((day) => day.points.filter((point) => point != null));
  const latest = days[days.length - 1];
  const center = latest?.settlement || latest?.points.find((point) => point != null)?.price || 1;
  let range = 0;
  let volumeTop = 0;
  let low = Number.POSITIVE_INFINITY;
  let high = Number.NEGATIVE_INFINITY;
  for (const point of points) {
    range = Math.max(range, Math.abs(point.price - center));
    if (point.average > 0) range = Math.max(range, Math.abs(point.average - center));
    volumeTop = Math.max(volumeTop, point.volume);
    if (point.interest > 0) {
      low = Math.min(low, point.interest);
      high = Math.max(high, point.interest);
    }
  }
  if (range === 0) range = Math.max(Math.abs(center) * 0.01, 1);
  if (!Number.isFinite(low)) low = high = 0;
  return { center, span: range, volumeTop: volumeTop || 1, interestLow: 2 * low - high, interestHigh: high };
}

export function volumeStep(top: number): number {
  const step = top / VOLUME_ROWS;
  if (step < 10) return step;
  const lead = step / 10 ** Math.floor(Math.log10(step));
  return Number(step.toPrecision(lead >= 5 ? 1 : 2));
}

/** Cell to x, from the left border: every day is equally wide. */
export function cellX(days: TimeshareDay[], day: number, cell: number, width: number): number {
  const share = width / days.length;
  const count = days[day].minutes.length;
  // The latest day reaches the right border; earlier ones stop a cell before
  // the next day.
  const cells = day === days.length - 1 ? Math.max(1, count - 1) : Math.max(1, count);
  return day * share + (cell * share) / cells;
}

export function cellAt(days: TimeshareDay[], x: number, width: number): { day: number; cell: number } | null {
  if (days.length === 0 || width <= 0 || x < 0 || x > width) return null;
  const share = width / days.length;
  const day = Math.min(days.length - 1, Math.floor(x / share));
  const count = days[day].minutes.length;
  if (count === 0) return null;
  const cells = day === days.length - 1 ? Math.max(1, count - 1) : count;
  return { day, cell: Math.min(count - 1, Math.max(0, Math.round(((x - day * share) / share) * cells))) };
}

export function clockText(minute: number): string {
  return `${String(Math.floor(minute / 60)).padStart(2, "0")}:${String(minute % 60).padStart(2, "0")}`;
}

/** `%m/%d` per day; a single day gets its opening time and the full hours. */
export function timeMarks(days: TimeshareDay[], width: number): { x: number; text: string }[] {
  if (days.length !== 1) {
    return days.map((day, index) => ({ x: (index * width) / days.length, text: day.date.slice(5).replace("-", "/") }));
  }
  const marks: { x: number; text: string }[] = [];
  days[0].minutes.forEach((minute, cell) => {
    if (cell !== 0 && minute % 60 !== 0) return;
    const x = cellX(days, 0, cell, width);
    const last = marks[marks.length - 1];
    if (last && x - last.x < 40) return;
    marks.push({ x, text: clockText(cell === 0 ? minute + 1 : minute) });
  });
  return marks;
}
