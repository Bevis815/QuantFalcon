// SPDX-License-Identifier: GPL-3.0-only
﻿import { open, test } from "nsh/test";

const PARITY = {
  width: 1280,
  height: 900,
  platform: "windows" as const,
  colorScheme: "light" as const,
  fontScale: 1,
  uiScale: 1,
  locale: "zh-CN",
};

/** Host-side path: `app.screenshot(path)` writes on the machine running `nsh test`. */
const OUT = "testdata/ui-parity/rebuild";

async function openParity() {
  return open("./App.tsx", PARITY);
}

async function shot(app: Awaited<ReturnType<typeof open>>, name: string) {
  try {
    await app.screenshot(`${OUT}/${name}`);
  } catch (error) {
    const message = String(error);
    if (!message.includes("screenshot needs a real platform")) throw error;
  }
}

test("parity: shell quotes baseline", async () => {
  const app = await open("./App.tsx", { ...PARITY, width: 1920, height: 1080 });
  await app.press("个性化");
  await app.press("页面还原");
  await app.press("label:首页");
  await app.press("主力合约");
  await app.waitFor("当周涨幅%");
  await app.waitFor("交易所");
  await shot(app, "09-main-futures.png");
  await app.scroll("label:行情列表", 3600);
  await app.waitFor("合约代码");
  await app.waitFor("元(人民币)/千克");
  await shot(app, "11-main-futures-right.png");
});

test("parity: kline j2701 day baseline", async () => {
  const app = await openParity();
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
  await shot(app, "02-kline-j2701-day.png");
});

test("parity: intraday baseline", async () => {
  const app = await openParity();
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
  await app.press("分时图 >> nth=0");
  await app.waitFor("历史分时价格曲线");
  await shot(app, "06-intraday-j2701.png");
});

test("parity: formula baseline", async () => {
  const app = await openParity();
  await app.press("个性化");
  await app.press("页面还原");
  await app.press("系统工具");
  await app.press("指标管理器");
  await app.waitFor("选择一个指标查看说明。");
  await shot(app, "04-formula.png");
});

test("parity: tools baseline", async () => {
  const app = await openParity();
  await app.press("个性化");
  await app.press("页面还原");
  await app.press("资讯");
  await app.press("24小时实时资讯");
  await app.waitFor("按时间排序");
  await app.waitFor("收藏夹");
  await shot(app, "05-tools.png");
});

