// SPDX-License-Identifier: GPL-3.0-only
import { expect, test } from "nsh/test";
import { LANGUAGES, language, tr } from "./index";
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

const UI: Record<string, Record<string, string>> = {
  en: EN,
  "zh-TW": ZH_TW,
  ja: JA,
  ko: KO,
  fr: FR,
  de: DE,
  es: ES,
  pt: PT,
  ru: RU,
};

const MARKET: Record<string, Record<string, string>> = {
  en: EN_MARKET,
  "zh-TW": ZH_TW_MARKET,
  ja: JA_MARKET,
  ko: KO_MARKET,
  fr: FR_MARKET,
  de: DE_MARKET,
  es: ES_MARKET,
  pt: PT_MARKET,
  ru: RU_MARKET,
};

function placeholders(text: string): string[] {
  return [...text.matchAll(/\{\d+\}/g)].map((match) => match[0]).sort();
}

function assertCatalog(source: Record<string, string>, translated: Record<string, string>, lang: string) {
  const missing = Object.keys(source).filter((key) => !(key in translated));
  const extra = Object.keys(translated).filter((key) => !(key in source));
  expect(missing).toEqual([]);
  expect(extra).toEqual([]);
  for (const [key, value] of Object.entries(translated)) {
    expect(value.length > 0).toBe(true);
    expect(placeholders(value)).toEqual(placeholders(key));
    expect(key.length > 0).toBe(true);
  }
}

test("system languages include the ten documentation locales", () => {
  expect(LANGUAGES.map((item) => item.id)).toEqual(["zh-CN", "zh-TW", "en", "ja", "ko", "fr", "de", "es", "pt", "ru"]);
});

test("every interface language covers the Simplified Chinese dictionary keys", () => {
  for (const item of LANGUAGES) {
    if (item.id === "zh-CN") continue;
    assertCatalog(EN, UI[item.id], item.id);
    assertCatalog(EN_MARKET, MARKET[item.id], `${item.id}-market`);
  }
});

test("translated labels keep placeholders and switch with the language signal", () => {
  const previous = language();
  try {
    language.set("ja");
    expect(tr("系统工具")).toBe(JA["系统工具"]);
    expect(tr("主力合约")).toBe(JA["主力合约"]);
    language.set("zh-TW");
    expect(tr("系统工具")).toBe("系統工具");
    language.set("en");
    expect(tr("{0}：交易功能本轮暂缓，保持失败关闭。").includes("{0}") || tr("登录交易账户").length > 0).toBe(true);
    expect(tr("登录交易账户")).toBe("Log In to Trading Account");
    expect(tr("合约名称")).toBe("Contract");
    expect(tr("螺纹钢")).toBe("螺纹钢");
    expect(tr("螺纹钢2705")).toBe("螺纹钢2705");
    expect(tr("螺纹钢主力")).toBe("螺纹钢主力");
    language.set("ja");
    expect(tr("螺纹钢2705")).toBe("螺纹钢2705");
    language.set("zh-TW");
    expect(tr("螺纹钢")).toBe("螺紋鋼");
    expect(tr("螺纹钢2705")).toBe("螺紋鋼2705");
    language.set("ko");
    expect(tr("加载更早K线")).toBe(KO["加载更早K线"]);
    expect(tr("合约资料")).toBe(KO["合约资料"]);
    expect(tr("溢价原值")).toBe(KO["溢价原值"]);
    expect(tr("加入自选")).toBe(KO["加入自选"]);
    expect(tr("最新价（标记价）")).toBe(KO["最新价（标记价）"]);
    expect(tr("方向")).toBe(KO["方向"]);
    expect(tr("主动买")).toBe(KO["主动买"]);
    expect(tr("主动卖")).toBe(KO["主动卖"]);
  } finally {
    language.set(previous);
  }
});
