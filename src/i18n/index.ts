// SPDX-License-Identifier: GPL-3.0-only
import { signal } from "nsh";
import { EN } from "./en";
import { EN_MARKET } from "./en-market";
import { brandText } from "./brand";

/** Add a language here and provide its dictionary to make it available in the menu. */
export const LANGUAGES = [
  { id: "zh-CN", label: "简体中文" },
  { id: "en", label: "English" },
] as const;

export type Language = (typeof LANGUAGES)[number]["id"];

export const language = signal<Language>("zh-CN");

export function acceptLanguage(value: unknown): Language | null {
  return LANGUAGES.some((item) => item.id === value) ? (value as Language) : null;
}

const CJK = /[\u3400-\u9fff]/;
const dictionaries: Record<string, Map<string, string>> = {
  en: new Map([...Object.entries(EN_MARKET), ...Object.entries(EN)]),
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

const patterns: Record<string, Pattern[]> = { en: compile(dictionaries.en) };
const caches: Record<string, Map<string, string>> = { en: new Map() };

function translate(text: string, lang: string, depth: number): string {
  if (!CJK.test(text)) return text;
  const dict = dictionaries[lang];
  if (!dict) return text;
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
      const suffix = decorated[3].replace("：", ":");
      return `${decorated[1]}${inner}${suffix}`;
    }
  }

  // Composite labels and messages joined from independently translated parts.
  const separators = /(。|；|，|\s+·\s+|：|\n|\s{2,})/;
  const pieces = text.split(separators);
  if (pieces.length > 1) {
    const converted = pieces.map((piece, index) => (index % 2 === 0 ? translate(piece, lang, depth + 1) : piece));
    if (converted.some((piece, index) => piece !== pieces[index])) {
      // Prefer translating a sentence together with its final full stop.
      return converted
        .map((piece, index) => {
          if (index % 2 === 0) return piece;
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

/** Contract names such as 螺纹钢2705 and quantities such as 12手. */
function translateToken(text: string, lang: string, depth: number): string {
  if (!CJK.test(text) || depth > 5) return text;
  const dict = dictionaries[lang];
  const contract = /^(\d*[\u3400-\u9fffA-Za-z]+?)(\d{3,4}(?:[-CP]\d+.*)?)$/.exec(text);
  if (contract && dict.has(contract[1])) return `${dict.get(contract[1])} ${contract[2]}`;
  const series = /^(.+?)(加权|主连|连续|指数|主力)$/.exec(text);
  if (series && dict.has(series[1])) {
    const suffix: Record<string, string> = { 加权: "Weighted", 主连: "Main", 连续: "Continuous", 指数: "Index", 主力: "Main" };
    return `${dict.get(series[1])} ${suffix[series[2]]}`;
  }

  const quantity = /^([+-]?\d+(?:\.\d+)?)(万亿|万|亿|手|股|张|根|条|个|天|日|秒|分钟|小时|点|元)$/.exec(text);
  if (quantity) {
    const n = quantity[1];
    switch (quantity[2]) {
      case "万":
      case "亿":
      case "万亿": {
        const scale = quantity[2] === "万" ? 1e4 : quantity[2] === "亿" ? 1e8 : 1e12;
        const value = Number(n) * scale;
        const abs = Math.abs(value);
        const [divisor, suffix] = abs >= 1e12 ? [1e12, "T"] : abs >= 1e9 ? [1e9, "B"] : abs >= 1e6 ? [1e6, "M"] : abs >= 1e3 ? [1e3, "K"] : [1, ""];
        return `${Number((value / divisor).toFixed(2))}${suffix}`;
      }
      case "手": return `${n} lots`;
      case "股": return `${n} shares`;
      case "张": return `${n} contracts`;
      case "根": return `${n} bars`;
      case "条": return `${n} items`;
      case "个": return n;
      case "天":
      case "日": return `${n} days`;
      case "秒": return `${n}s`;
      case "分钟": return `${n} min`;
      case "小时": return `${n}h`;
      case "点": return `${n} pts`;
      case "元": return `CNY ${n}`;
    }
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
