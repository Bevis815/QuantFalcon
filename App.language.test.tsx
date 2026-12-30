// SPDX-License-Identifier: GPL-3.0-only
import { expect, open, test } from "nsh/test";

test("system tools switches the interface between Chinese and English", async () => {
  const app = await open("./App.tsx", { width: 1280, height: 900, platform: "windows" });
  await app.waitFor("主力合约");
  await app.press("系统工具 >> nth=0");
  await app.press("语言 >> nth=0");
  await app.waitFor("English");
  await app.press("English");
  await app.waitFor("System Tools");
  await app.waitFor("Main Contracts");

  await app.reopen();
  await app.waitFor("System Tools");
  await app.waitFor("Main Contracts");

  await app.keyboard.press("ctrl+2");
  await app.waitFor("Intraday");
  await app.press("System Tools >> nth=0");
  await app.press("Language >> nth=0");
  await app.waitFor("简体中文");
  await app.press("简体中文");
  await app.waitFor("系统工具");
  expect(app.texts()).toContain("K线工作台");
});

test("system tools lists every interface language and can switch to Japanese", async () => {
  const app = await open("./App.tsx", { width: 1280, height: 900, platform: "windows" });
  await app.waitFor("主力合约");
  await app.press("系统工具 >> nth=0");
  await app.press("语言 >> nth=0");
  for (const label of ["简体中文", "繁體中文", "English", "日本語", "한국어", "Français", "Deutsch", "Español", "Português", "Русский"]) {
    await app.waitFor(label);
  }
  await app.press("日本語");
  await app.waitFor("システムツール");
  await app.waitFor("主力限月");

  await app.press("システムツール >> nth=0");
  await app.press("言語 >> nth=0");
  await app.waitFor("简体中文");
  await app.press("简体中文");
  await app.waitFor("系统工具");
  expect(app.texts()).toContain("主力合约");
});

test("kline toolbar shows D W M C outside Chinese", async () => {
  const app = await open("./App.tsx", { width: 1280, height: 900, platform: "windows" });
  await app.waitFor("主力合约");
  await app.press("系统工具 >> nth=0");
  await app.press("语言 >> nth=0");
  await app.waitFor("한국어");
  await app.press("한국어");
  await app.waitFor("시스템 도구");
  await app.keyboard.press("ctrl+2");
  await app.waitFor("분봉 차트");
  expect(app.texts()).toContain("D");
  expect(app.texts()).toContain("W");
  expect(app.texts()).toContain("M");
  expect(app.texts()).toContain("C");
  await app.press("시스템 도구 >> nth=0");
  await app.press("언어 >> nth=0");
  await app.waitFor("简体中文");
  await app.press("简体中文");
  await app.waitFor("系统工具");
});
