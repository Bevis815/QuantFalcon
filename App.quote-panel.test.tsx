// SPDX-License-Identifier: GPL-3.0-only
import { expect, open, test } from "nsh/test";

async function openNickel() {
  const app = await open("./App.tsx", { width: 1280, height: 1000, platform: "windows" });
  await app.waitFor("主力合约");
  await app.press("label:查看 NI2702");
  await app.press("label:查看 NI2702");
  await app.waitFor("只统计大单");
  return app;
}

test("the quote panel pages follow the expected tabs", async () => {
  const app = await openNickel();
  await app.waitFor("多方均价");
  await app.press("label:明细");
  await app.waitFor("开平");
  expect(app.texts().some((text) => text.includes("只统计大单"))).toBe(false);
  await app.waitFor("卖五");
  await app.waitFor("买五");
  await app.press("label:分价");
  await app.waitFor("多方成交");
  await app.waitFor("空方成交");
  expect(app.texts().some((text) => text.includes("卖五"))).toBe(false);
  await app.press("label:分笔");
  await app.waitFor("只统计大单");
});

test("statistics opens the trade analysis window over the current page", async () => {
  const app = await openNickel();
  await app.press("label:统计");
  await app.waitFor("申请全天明细数据");
  await app.press("label:切片分析");
  await app.waitFor("切片间隔");
  await app.press("label:大单筛选");
  await app.press("label:买卖方向");
  await app.press("label:买卖方向 主动买");
  await app.press("label:统计成交");
  await app.press("label:关闭逐笔分析");
  expect(app.texts().some((text) => text.includes("申请全天明细数据"))).toBe(false);
  await app.waitFor("只统计大单");
});
