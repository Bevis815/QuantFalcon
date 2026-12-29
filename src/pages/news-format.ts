// SPDX-License-Identifier: GPL-3.0-only
import type { InfoSeatDto } from "quantfalcon-native";
import { brandText } from "../i18n/brand";

export function newsDate(unix: string): string {
  const seconds = Number(unix);
  if (!Number.isFinite(seconds) || seconds <= 0) return "----";
  return new Date((seconds + 8 * 3600) * 1000).toISOString().slice(0, 10);
}

export function volumeText(value: number): string {
  return value >= 10_000 ? `${(value / 10_000).toFixed(2)}万` : String(value);
}

export function symbolCode(symbol: string, market: string): string {
  return ["SHFE", "DCE", "INE", "GFEX"].includes(market) ? symbol.toLowerCase() : symbol;
}

export interface SeatSplit {
  long: number;
  short: number;
  shortShare: number;
}

export function seatSplit(seats: InfoSeatDto[], top: number): SeatSplit | null {
  const row = seats.find((seat) => seat.top === top);
  if (!row || row.long < 0 || row.short < 0 || row.long + row.short <= 0) return null;
  return { long: row.long, short: row.short, shortShare: row.short / (row.long + row.short) };
}

/** The short part runs clockwise from twelve o'clock, the long part fills the rest. */
export function ringHit(
  at: { x: number; y: number },
  ring: { x: number; y: number; outer: number; inner: number },
  shortShare: number,
): "long" | "short" | null {
  const dx = at.x - ring.x;
  const dy = at.y - ring.y;
  const distance = Math.hypot(dx, dy);
  if (distance < ring.inner || distance > ring.outer) return null;
  const turn = (Math.atan2(dx, -dy) / (Math.PI * 2) + 1) % 1;
  return turn < shortShare ? "short" : "long";
}

const CONSENSUS_STOPS: [number, number[]][] = [
  [0, [0x4c, 0x99, 0x49]],
  [0.1, [0x50, 0x98, 0x49]],
  [0.2, [0x5b, 0x93, 0x48]],
  [0.3, [0x6c, 0x8c, 0x48]],
  [0.42, [0x86, 0x81, 0x47]],
  [0.5, [0x99, 0x7a, 0x46]],
  [0.6, [0xb0, 0x70, 0x45]],
  [0.7, [0xc5, 0x67, 0x45]],
  [0.8, [0xd5, 0x60, 0x44]],
  [0.9, [0xe1, 0x5b, 0x43]],
  [1, [0xe4, 0x5a, 0x43]],
];

export function consensusColor(t: number): string {
  const at = Math.min(1, Math.max(0, t));
  const next = Math.max(1, CONSENSUS_STOPS.findIndex(([stop]) => stop >= at));
  const [from, a] = CONSENSUS_STOPS[next - 1];
  const [to, b] = CONSENSUS_STOPS[next];
  const mix = (at - from) / (to - from);
  return `#${a.map((value, i) => Math.round(value + (b[i] - value) * mix).toString(16).padStart(2, "0")).join("")}`;
}

function decodeEntities(text: string): string {
  return text
    .replace(/&nbsp;/gi, " ")
    .replace(/&lt;/gi, "<")
    .replace(/&gt;/gi, ">")
    .replace(/&quot;/gi, "\"")
    .replace(/&#(\d+);/g, (_, code: string) => String.fromCodePoint(Math.min(Number(code), 0x10ffff)))
    .replace(/&amp;/gi, "&");
}

export function htmlToText(html: string): string {
  const text = html
    .replace(/<(script|style)[^>]*>[\s\S]*?<\/\1>/gi, "")
    .replace(/<br\s*\/?>/gi, "\n")
    .replace(/<\/(td|th)>/gi, "  ")
    .replace(/<\/(p|div|tr|li|h[1-6])>/gi, "\n")
    .replace(/<[^>]+>/g, "");
  return decodeEntities(text).replace(/[ \t]+\n/g, "\n").replace(/\n{3,}/g, "\n\n").trim();
}

function escapeHtml(text: string): string {
  return text.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
}

/** Page for the article window. Scripts and everything but styles and images are blocked. */
export function articleDocument(title: string, time: string, body: string): string {
  return `<!doctype html><html><head><meta charset="utf-8">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'; img-src http: https: data:">
<style>body{margin:24px;background:#fff;color:#222;font:15px/1.8 "Microsoft YaHei",sans-serif}h1{font-size:20px;text-align:center;margin:0 0 8px}.t{text-align:center;color:#888;font-size:13px;margin-bottom:16px}table{border-collapse:collapse}img{max-width:100%}</style>
</head><body><h1>${escapeHtml(brandText(title))}</h1><div class="t">${newsDate(time)}</div>${body.split(/(<[^>]*>)/g).map((part) => part.startsWith("<") ? part : brandText(part)).join("")}</body></html>`;
}
