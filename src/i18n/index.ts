// SPDX-License-Identifier: GPL-3.0-only
import { signal } from "nsh";
import { EN } from "./en";
import { EN_MARKET } from "./en-market";
import { ZH_TW } from "./zh-TW";
import { ZH_TW_MARKET } from "./zh-TW-market";
import { JA } from "./ja";
import { JA_MARKET } from "./ja-market";
import { KO } from "./ko";
import { KO_MARKET } from "./ko-market";
import { FR } from "./fr";
import { FR_MARKET } from "./fr-market";
import { DE } from "./de";
import { DE_MARKET } from "./de-market";
import { ES } from "./es";
import { ES_MARKET } from "./es-market";
import { PT } from "./pt";
import { PT_MARKET } from "./pt-market";
import { RU } from "./ru";
import { RU_MARKET } from "./ru-market";
import { brandText } from "./brand";
import { keepContractName } from "./contract-names";

/** Add a language here and provide its dictionary to make it available in the menu. */
export const LANGUAGES = [
  { id: "zh-CN", label: "简体中文" },
  { id: "zh-TW", label: "繁體中文" },
  { id: "en", label: "English" },
  { id: "ja", label: "日本語" },
  { id: "ko", label: "한국어" },
  { id: "fr", label: "Français" },
  { id: "de", label: "Deutsch" },
  { id: "es", label: "Español" },
  { id: "pt", label: "Português" },
  { id: "ru", label: "Русский" },
] as const;

export type Language = (typeof LANGUAGES)[number]["id"];

export const language = signal<Language>("zh-CN");

export function acceptLanguage(value: unknown): Language | null {
  return LANGUAGES.some((item) => item.id === value) ? (value as Language) : null;
}

/** Simplified and Traditional Chinese keep the compact source layout. */
export function compactChinese(): boolean {
  const id = language();
  return id === "zh-CN" || id === "zh-TW";
}

const CJK = /[\u3400-\u9fff]/;
const KEEP_CJK_PUNCT = new Set<Language>(["zh-TW", "ja"]);

function pack(ui: Record<string, string>, market: Record<string, string>): Map<string, string> {
  return new Map([...Object.entries(market), ...Object.entries(ui)]);
}

const dictionaries: Record<string, Map<string, string>> = {
  en: pack(EN, EN_MARKET),
  "zh-TW": pack(ZH_TW, ZH_TW_MARKET),
  ja: pack(JA, JA_MARKET),
  ko: pack(KO, KO_MARKET),
  fr: pack(FR, FR_MARKET),
  de: pack(DE, DE_MARKET),
  es: pack(ES, ES_MARKET),
  pt: pack(PT, PT_MARKET),
  ru: pack(RU, RU_MARKET),
};

type Pattern = { regex: RegExp; target: string; weight: number; anchor: string };

function compile(dict: Map<string, string>): Pattern[] {
  const patterns: Pattern[] = [];
  for (const [source, target] of dict) {
    if (!/\{\d+\}/.test(source)) continue;
    const parts = source.split(/(\{\d+\})/);
    let regex = "^";
    for (const part of parts) {
      if (/^\{\d+\}$/.test(part)) regex += "([\\s\\S]*?)";
      else regex += part.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
    }
    regex += "$";
    const literals = parts.filter((part) => !/^\{\d+\}$/.test(part));
    const anchor = [...literals].sort((a, b) => b.length - a.length)[0] ?? "";
    patterns.push({
      regex: new RegExp(regex),
      target,
      weight: literals.reduce((sum, part) => sum + part.trim().length, 0),
      anchor,
    });
  }
  return patterns.sort((a, b) => b.weight - a.weight);
}

const patterns: Record<string, Pattern[]> = Object.fromEntries(
  Object.entries(dictionaries).map(([lang, dict]) => [lang, compile(dict)]),
);
const caches: Record<string, Map<string, string>> = Object.fromEntries(
  Object.keys(dictionaries).map((lang) => [lang, new Map<string, string>()]),
);

function translate(text: string, lang: string, depth: number): string {
  if (!CJK.test(text)) return text;
  const dict = dictionaries[lang];
  if (!dict) return text;
  const kept = keepContractName(text, lang, (key) => dict.get(key));
  if (kept !== null) return kept;
  const exact = dict.get(text);
  if (exact !== undefined) return exact;

  const trimmed = text.trim();
  if (trimmed !== text) {
    const inner = translate(trimmed, lang, depth);
    if (inner !== trimmed) return text.replace(trimmed, () => inner);
    return text;
  }
  if (depth > 4) return text;

  if (/^[+-]?\d+(?:\.\d+)?(万亿|万|亿)$/.test(text)) return translateToken(text, lang, depth + 1);

  for (const pattern of patterns[lang] ?? []) {
    if (pattern.anchor && !text.includes(pattern.anchor)) continue;
    const match = pattern.regex.exec(text);
    if (!match) continue;
    return pattern.target.replace(/\{(\d+)\}/g, (_, index: string) => {
      const value = match[Number(index) + 1] ?? "";
      return translate(value, lang, depth + 1);
    });
  }

  // Decorations such as sort arrows, check boxes and trailing colons.
  const decorated = /^([☑☐✓▶►●○\s+\-•·]*)([\s\S]*?)([\s▾▼▴▲↓↑▶×:：…]*)$/.exec(text);
  if (decorated && decorated[2] && (decorated[1] || decorated[3])) {
    const inner = translate(decorated[2], lang, depth + 1);
    if (inner !== decorated[2]) {
      const suffix = KEEP_CJK_PUNCT.has(lang as Language) ? decorated[3] : decorated[3].replace("：", ":");
      return `${decorated[1]}${inner}${suffix}`;
    }
  }

  // Composite labels and messages joined from independently translated parts.
  const separators = /(。|；|，|\s+·\s+|：|\n|\s{2,})/;
  const pieces = text.split(separators);
  if (pieces.length > 1) {
    const converted = pieces.map((piece, index) => (index % 2 === 0 ? translate(piece, lang, depth + 1) : piece));
    if (converted.some((piece, index) => piece !== pieces[index])) {
      const keepPunct = KEEP_CJK_PUNCT.has(lang as Language);
      // Prefer translating a sentence together with its final full stop.
      return converted
        .map((piece, index) => {
          if (index % 2 === 0) return piece;
          if (keepPunct) return piece;
          const next = index + 1 < pieces.length && pieces[index + 1] !== "";
          if (piece === "。") return next ? ". " : ".";
          if (piece === "；") return next ? "; " : ";";
          if (piece === "，") return next ? ", " : ",";
          if (piece === "：") return next ? ": " : ":";
          return piece;
        })
        .join("");
    }
  }

  const words = text.split(/( +)/);
  if (words.length > 1 && depth < 3) {
    // Greedy longest sequence of words, so multiword labels stay together.
    const tokens = text.split(" ");
    const out: string[] = [];
    let changed = false;
    for (let i = 0; i < tokens.length; ) {
      let found = false;
      for (let j = tokens.length; j > i; j--) {
        if (i === 0 && j === tokens.length) continue;
        const candidate = tokens.slice(i, j).join(" ");
        if (!candidate || !CJK.test(candidate)) continue;
        const hit = dict.get(candidate);
        if (hit !== undefined) {
          out.push(hit);
          i = j;
          found = true;
          changed = true;
          break;
        }
      }
      if (!found) {
        const token = tokens[i];
        let value = token;
        if (token && CJK.test(token)) value = translateToken(token, lang, depth + 1);
        if (value !== token) changed = true;
        out.push(value);
        i++;
      }
    }
    if (changed) return out.join(" ");
  }
  return translateToken(text, lang, depth + 1);
}

function formatScale(n: string, unit: string, lang: string): string {
  if (lang === "zh-TW") {
    const mapped = unit === "万" ? "萬" : unit === "亿" ? "億" : "萬億";
    return `${n}${mapped}`;
  }
  if (lang === "ja") {
    const mapped = unit === "万" ? "万" : unit === "亿" ? "億" : "兆";
    return `${n}${mapped}`;
  }
  if (lang === "ko") {
    const mapped = unit === "万" ? "만" : unit === "亿" ? "억" : "조";
    return `${n}${mapped}`;
  }
  const scale = unit === "万" ? 1e4 : unit === "亿" ? 1e8 : 1e12;
  const value = Number(n) * scale;
  const abs = Math.abs(value);
  const [divisor, suffix] = abs >= 1e12 ? [1e12, "T"] : abs >= 1e9 ? [1e9, "B"] : abs >= 1e6 ? [1e6, "M"] : abs >= 1e3 ? [1e3, "K"] : [1, ""];
  return `${Number((value / divisor).toFixed(2))}${suffix}`;
}

function formatUnit(n: string, unit: string, lang: string): string {
  if (lang === "zh-TW") {
    const mapped: Record<string, string> = { 手: "手", 股: "股", 张: "張", 根: "根", 条: "條", 个: "個", 天: "天", 日: "日", 秒: "秒", 分钟: "分鐘", 小时: "小時", 点: "點", 元: "元" };
    return `${n}${mapped[unit] ?? unit}`;
  }
  const table: Record<string, Record<string, string>> = {
    en: { 手: " lots", 股: " shares", 张: " contracts", 根: " bars", 条: " items", 个: "", 天: " days", 日: " days", 秒: "s", 分钟: " min", 小时: "h", 点: " pts", 元: "" },
    ja: { 手: "枚", 股: "株", 张: "枚", 根: "本", 条: "件", 个: "", 天: "日", 日: "日", 秒: "秒", 分钟: "分", 小时: "時間", 点: "ポイント", 元: "元" },
    ko: { 手: "계약", 股: "주", 张: "계약", 根: "봉", 条: "건", 个: "", 天: "일", 日: "일", 秒: "초", 分钟: "분", 小时: "시간", 点: "포인트", 元: "위안" },
    fr: { 手: " lots", 股: " actions", 张: " contrats", 根: " barres", 条: " éléments", 个: "", 天: " jours", 日: " jours", 秒: "s", 分钟: " min", 小时: "h", 点: " pts", 元: "" },
    de: { 手: " Lots", 股: " Aktien", 张: " Kontrakte", 根: " Kerzen", 条: " Einträge", 个: "", 天: " Tage", 日: " Tage", 秒: "s", 分钟: " Min.", 小时: "h", 点: " Pkt.", 元: "" },
    es: { 手: " lots", 股: " acciones", 张: " contratos", 根: " barras", 条: " elementos", 个: "", 天: " días", 日: " días", 秒: "s", 分钟: " min", 小时: "h", 点: " pts", 元: "" },
    pt: { 手: " lots", 股: " ações", 张: " contratos", 根: " barras", 条: " itens", 个: "", 天: " dias", 日: " dias", 秒: "s", 分钟: " min", 小时: "h", 点: " pts", 元: "" },
    ru: { 手: " лот.", 股: " акц.", 张: " контр.", 根: " бар.", 条: " шт.", 个: "", 天: " дн.", 日: " дн.", 秒: "с", 分钟: " мин", 小时: "ч", 点: " пт.", 元: "" },
  };
  const units = table[lang] ?? table.en;
  if (unit === "元") return lang === "en" || !table[lang] ? `CNY ${n}` : `${n} CNY`;
  if (unit === "个") return n;
  return `${n}${units[unit] ?? ""}`;
}

/** Contract names such as 螺纹钢2705 stay untranslated; quantities such as 12手 still convert. */
function translateToken(text: string, lang: string, depth: number): string {
  if (!CJK.test(text) || depth > 5) return text;
  const dict = dictionaries[lang];
  const kept = keepContractName(text, lang, (key) => dict.get(key));
  if (kept !== null) return kept;

  const quantity = /^([+-]?\d+(?:\.\d+)?)(万亿|万|亿|手|股|张|根|条|个|天|日|秒|分钟|小时|点|元)$/.exec(text);
  if (quantity) {
    const n = quantity[1];
    if (quantity[2] === "万" || quantity[2] === "亿" || quantity[2] === "万亿") return formatScale(n, quantity[2], lang);
    return formatUnit(n, quantity[2], lang);
  }

  const paren = /^(.+?)[（(](.+)[）)]$/.exec(text);
  if (paren) {
    const a = translate(paren[1], lang, depth + 1);
    const b = translate(paren[2], lang, depth + 1);
    if (a !== paren[1] || b !== paren[2]) return `${a} (${b})`;
  }
  return text;
}

export function tr<T>(value: T): T {
  const lang = language();
  if (lang === "zh-CN" || typeof value !== "string" || !CJK.test(value)) return brandText(value);
  const cache = caches[lang];
  const hit = cache.get(value);
  if (hit !== undefined) return hit as T;
  const result = brandText(translate(value, lang, 0));
  if (cache.size > 5000) cache.clear();
  cache.set(value, result);
  return result as T;
}

/** Native popup menus do not go through localized Text. */
export function translateMenuItems<T>(items: readonly T[]): T[] {
  return items.map((item) => {
    if (!item || typeof item !== "object") return item;
    const entry = item as T & { label?: unknown; submenu?: unknown };
    const next = { ...entry };
    if (typeof entry.label === "string") next.label = tr(entry.label);
    if (Array.isArray(entry.submenu)) next.submenu = translateMenuItems(entry.submenu);
    return next;
  });
}
