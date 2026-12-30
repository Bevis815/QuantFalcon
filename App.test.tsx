// SPDX-License-Identifier: GPL-3.0-only
﻿import { expect, open, test } from "nsh/test";

function openDesktop() {
  return open("./App.tsx", { width: 1280, height: 1200, platform: "windows" });
}

test("shell shows disconnected quote workbench", async () => {
  const app = await openDesktop();
  await app.waitFor("主力合约");
  await app.waitFor("当周涨幅%");
  await app.waitFor("交易所");
  await app.scroll("label:行情列表", 2800);
  await app.waitFor("合约代码");
  await app.waitFor("300元/点");
  await app.press("期货");
  await app.waitFor("300股指加权");
  await app.waitFor("股指期货");
  await app.waitFor("沉淀资金");
  await app.waitFor("报价单位");
  await app.waitFor("指数点");
  await app.press("首页");
  await app.press("自选");
  await app.waitFor("自选存储已就绪");
  await app.press("清空自选");
  await app.waitFor("自选列表为空");
  // Saved sign-in may have connected by now; either state must be named.
  expect(app.texts().some((text) => /^(行情未连接|行情已连接|已发送登录请求)/.test(text))).toBe(true);
});

test("quote option tab lists local chain names and keeps prices blank", async () => {
  const app = await openDesktop();
  await app.waitFor("主力合约");
  await app.press("期权");
  await app.waitFor("〈行权价〉");
  await app.waitFor("看涨");
  await app.waitFor("沪铜");
  await app.waitFor("上期所期权");
  const text = app.texts().join("\n");
  expect(text).toContain("----");
  // 期权主力合约 is a list of contracts with its rankings below, not a chain.
  await app.press("期权主力合约 >> nth=0");
  await app.waitFor("涨幅%");
  await app.waitFor("综合排名");
  await app.press("期货");
  await app.waitFor("300股指加权");
});

test("main futures grid keeps its header visible while scrolling contracts", async () => {
  const app = await open("./App.tsx", { width: 960, height: 440, platform: "windows" });
  await app.waitFor("当周涨幅%");
  const y = app.layout("text:当周涨幅%")?.y;
  expect(typeof y).toBe("number");
  await app.scroll("label:合约行", 300);
  expect(app.layout("text:当周涨幅%")?.y).toBe(y);
  await app.scroll("label:行情列表", 3200);
  await app.waitFor("合约代码");
});

test("workspace tabs switch without inventing kline data", async () => {
  const app = await openDesktop();
  await app.waitFor("主力合约");
  await app.press("自选");
  await app.press("清空自选");
  await app.press("日线");
  await app.waitFor("K线工作台");
  expect(app.texts().some((text) => text.trim() === "未选择合约")).toBe(true);
  await app.press("label:行情");
  await app.waitFor("label:行情列表");
});

test("watchlist accepts a code and keeps prices blank", async () => {
  const app = await openDesktop();
  await app.waitFor("主力合约");
  await app.press("自选");
  await app.waitFor("自选存储已就绪");
  await app.press("清空自选");
  await app.waitFor("自选列表为空");
  await app.type("label:自选代码", "rb2701");
  await app.press("加入自选");
  await app.waitFor("螺纹钢2701");
  expect(app.texts().join("\n")).not.toContain("3500");
  await app.press("清空自选");
  await app.waitFor("自选列表为空");
});

test("toolbar focuses dock panels and restores the default layout", async () => {
  const app = await openDesktop();
  await app.press("个性化");
  await app.press("页面还原");
  await app.press("日线");
  await app.waitFor("K线工作台");
  await app.press("行情");
  await app.waitFor("label:合约行");
  await app.press("个性化");
  await app.press("页面还原");
  await app.waitFor("label:行情列表");
  await app.press("资讯");
  await app.press("24小时实时资讯");
  await app.waitFor("按时间排序");
  await app.waitFor("收藏夹");
  await app.press("行情");
  await app.waitFor("label:合约行");
  // The trading entries are hidden, see src/trade-entries.ts.
  expect(app.count("下单小窗口")).toBe(0);
});

test("kline chart draws local j2701 day bars", async () => {
  const app = await openDesktop();
  await app.waitFor("主力合约");
  await app.press("自选");
  await app.waitFor("自选存储已就绪");
  await app.press("清空自选");
  await app.type("label:自选代码", "j2701");
  await app.press("加入自选");
  await app.waitFor("焦炭2701");
  await app.press("查看 J2701");
  await app.press("查看 J2701");
  await app.waitFor("本地K线主图");
  await app.waitFor("本地持仓量");
  const text = app.texts().join("\n");
  expect(text).toContain("焦炭2701");
  expect(text).toContain("日线");
  expect(text).toContain("成交量");
  expect(text).toContain("持仓量");
});
