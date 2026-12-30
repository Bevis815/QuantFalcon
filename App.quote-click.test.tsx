// SPDX-License-Identifier: GPL-3.0-only
import { expect, open, test } from "nsh/test";

test("quote row click selects and double click opens the kline chart", async () => {
  const app = await open("./App.tsx", { width: 1280, height: 1000, platform: "windows" });
  await app.waitFor("主力合约");
  await app.waitFor("label:查看 NI2702");

  await app.press("label:查看 NI2702");
  expect(app.accessibility("label:查看 NI2702")?.selected).toBe(true);
  await app.press("日线");
  await app.waitFor("K线工作台");
  expect(app.texts().some((text) => text.trim() === "未选择合约")).toBe(true);

  await app.press("label:行情");
  await app.waitFor("label:查看 NI2702");
  await app.press("label:查看 NI2702");
  await app.press("label:查看 NI2702");
  await app.waitFor("只统计大单");
  expect(app.texts().some((text) => text.trim() === "未选择合约")).toBe(false);
});
