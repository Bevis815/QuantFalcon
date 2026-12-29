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
