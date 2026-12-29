// SPDX-License-Identifier: GPL-3.0-only
import { signal } from "nsh";

/** Time of the status bar; the shell sets it with every quote refresh. */
export const clockText = signal("");

export function tickClock() {
  const now = new Date();
  const pad = (value: number) => String(value).padStart(2, "0");
  clockText.set(`${pad(now.getHours())}:${pad(now.getMinutes())}:${pad(now.getSeconds())}`);
}

/** Seconds until the bar in progress closes, or null while the market rests. */
export function barSecondsLeft(period: string, lastBarUnix: number, nowUnix: number, delayed = false): number | null {
  const minutes = /^(\d+)分钟$/.exec(period);
  const hours = /^(\d+)小时$/.exec(period);
  const span = minutes ? Number(minutes[1]) * 60 : hours ? Number(hours[1]) * 3600 : 0;
  if (span === 0 || !Number.isFinite(lastBarUnix)) return null;
  const age = nowUnix - lastBarUnix;
  // Late quotes trail by up to half an hour.
  if (age < -span || age >= span + (delayed ? 1800 : 0)) return null;
  // Longer bars start with the session, not on a multiple of their length.
  return span > 3600 ? Math.max(0, span - age) : span - (nowUnix % span);
}

/** `3分31秒`, `41秒` */
export function secondsText(seconds: number): string {
  const minutes = Math.floor(seconds / 60);
  return minutes > 0 ? `${minutes}分${seconds % 60}秒` : `${seconds}秒`;
}
