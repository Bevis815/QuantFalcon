// SPDX-License-Identifier: GPL-3.0-only
import { expect, open, test } from "nsh/test";
import { Core } from "quantfalcon-native";

const VIEW = { width: 1280, height: 1000, platform: "windows" as const };
const OUT = "docs/r1c-screenshots";

async function shot(app: Awaited<ReturnType<typeof open>>, name: string) {
  try {
    await app.screenshot(`${OUT}/${name}`);
  } catch (error) {
    if (!String(error).includes("screenshot needs a real platform")) throw error;
  }
}

async function openJ2701() {
  const app = await open("./App.tsx", VIEW);
  await app.waitFor("主力合约");
  await app.press("自选");
  await app.waitFor("自选存储已就绪");
  await app.press("清空自选");
  await app.type("label:自选代码", "j2701");
  await app.press("加入自选");
  await app.waitFor("焦炭2701");
  return app;
}

test("r1c quote page shows contract, blank prices, source and status", async () => {
  const app = await open("./App.tsx", VIEW);
  await app.waitFor("主力合约");
  await app.press("系统工具");
  await app.press("刷新来源状态");
  await app.waitUntil(() => app.texts().some((text) => text.includes("数据来源")));
  const text = app.texts().join("\n");
  expect(text).toContain("数据来源");
  expect(text).toContain("数据状态");
  expect(text).toContain("HistoricalProvider");
  expect(text).toContain("历史数据不作为实时行情");
  expect(text).toContain("最新价 —");
  await shot(app, "01-quote-workbench.png");
});

test("r1c kline page reads J2701 day bars through unified query", async () => {
  const app = await openJ2701();
  await app.press("查看 J2701");
  await app.press("查看 J2701");
  await app.waitFor("本地K线主图");
  await app.press("读取K线");
  await app.waitFor("本地K线主图");
  const text = app.texts().join("\n");
  expect(text).toContain("J2701 日线");
  expect(text).toContain("历史数据不作为实时行情");
  expect(text.includes("来源 LocalFile") || text.includes("来源未核实（Unverified）") || text.includes("来源标记")).toBe(true);
  await shot(app, "02-kline-j2701-day.png");

  await app.press("5分钟");
  const min5 = app.texts().join("\n");
  expect(min5).toContain("J2701 5分钟");
  await shot(app, "03-kline-j2701-min5.png");
});

test("r1c historical timeshare keeps four trading days and 347 points", async () => {
  const app = await openJ2701();
  await app.press("查看 J2701");
  await app.press("查看 J2701");
  await app.waitFor("本地K线主图");
  await app.press("分时图");
  await app.waitFor("系统分时图");
  for (const date of ["2026-12-17", "2026-12-18", "2026-12-21", "2026-12-22"]) {
    await app.press(date);
    const text = app.texts().join("\n");
    expect(text).toContain(`交易日 ${date} · 347 个历史分时点`);
    expect(text).toContain("LocalHistoricalMemoryCache");
    expect(text).toContain("方向原始标记");
    expect(text).toContain("不解释为主动买卖方向");
  }
  await app.waitFor("历史分时价格曲线");
  await shot(app, "04-timeshare-j2701.png");
});

test("r1c contract without historical timeshare shows NoData", async () => {
  const app = await open("./App.tsx", VIEW);
  await app.waitFor("主力合约");
  await app.press("自选");
  await app.waitFor("自选存储已就绪");
  await app.press("清空自选");
  await app.type("label:自选代码", "rb2701");
  await app.press("加入自选");
  await app.waitFor("螺纹钢2701");
  await app.press("查看 RB2701");
  await app.press("查看 RB2701");
  await app.waitFor("K线工作台");
  await app.press("分时图");
  await app.waitFor("系统分时图");
  await app.press("2026-12-22");
  const text = app.texts().join("\n");
  expect(text).toContain("NoData");
  expect(text).not.toContain("347 个历史分时点");
  await shot(app, "05-timeshare-rb2701-nodata.png");
});

test("r1c closing HistoricalProvider removes the valid query session display", async () => {
  const app = await openJ2701();
  await app.press("查看 J2701");
  await app.press("查看 J2701");
  await app.waitFor("本地K线主图");
  await app.press("读取K线");
  await app.waitFor("本地K线主图");
  await app.press("画线");
  await app.press("关闭历史Provider");
  let text = app.texts().join("\n");
  expect(text).toContain("HistoricalProvider 已关闭，当前没有有效的历史查询会话");
  expect(text).toContain("HistoricalProvider Closed");
  expect(text).toContain("查询状态 NotConnected");
  expect(text).not.toContain("本地K线主图");
  await app.press("取消查询");
  expect(app.texts().join("\n")).toContain("查询状态 Cancelled");
  await app.press("读取K线");
  text = app.texts().join("\n");
  expect(text).toContain("NotConnected");
  expect(text).not.toContain("本地K线主图");
  await shot(app, "06-kline-provider-closed.png");
  await app.press("打开历史Provider");
  await app.waitFor("本地K线主图");
  expect(app.texts().join("\n")).toContain("HistoricalProvider Ready");
});

test("r1c page switching and repeated queries do not subscribe", async () => {
  const before = JSON.parse(Core.marketQueryStatus().payloadJson).subscription_requests;
  const app = await openJ2701();
  await app.press("查看 J2701");
  await app.press("查看 J2701");
  await app.waitFor("本地K线主图");
  for (let index = 0; index < 3; index += 1) {
    await app.press("读取K线");
    await app.press("行情列表");
    await app.waitFor("期货行业分类");
    await app.press("查看 J2701");
    await app.press("查看 J2701");
    await app.waitFor("本地K线主图");
  }
  await app.press("分时图");
  await app.press("2026-12-22");
  const after = JSON.parse(Core.marketQueryStatus().payloadJson).subscription_requests;
  expect(after).toBe(before);
  expect(Core.quantfalconMarketStatus().subscriptions.length).toBe(0);
});

test("r1c invalid date range shows an explicit error", async () => {
  const app = await openJ2701();
  await app.press("查看 J2701");
  await app.press("查看 J2701");
  await app.waitFor("本地K线主图");
  await app.press("画线");
  await app.type("label:K线起始日期", "not-a-date");
  await app.press("按日期范围查询");
  const text = app.texts().join("\n");
  expect(text).toContain("加载失败（InvalidArgument）");
  expect(text).toContain("错误状态：");
  await shot(app, "07-kline-query-error.png");
});
