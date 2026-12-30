// SPDX-License-Identifier: GPL-3.0-only
import { expect, open, test } from "nsh/test";

const PARITY = {
  width: 1280,
  height: 900,
  platform: "windows" as const,
  colorScheme: "light" as const,
  fontScale: 1,
  uiScale: 1,
  locale: "zh-CN",
};

async function openJ2701(app: Awaited<ReturnType<typeof open>>) {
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
  // The outer container exists before the bars; the inner chart appears with them.
  await app.waitUntil(() => app.count("本地K线主图") >= 2);
}

test("kline draws a trend line and resizes the interest pane", async () => {
  const app = await open("./App.tsx", PARITY);
  await openJ2701(app);
  await app.keyboard.press("f12");
  await app.waitFor("label:画线工具箱");
  // A tick puts the tool on the main toolbar; it is chosen there.
  if (app.count("label:画线工具 趋势线") === 0) await app.press("label:勾选画线工具 趋势线");
  await app.waitUntil(() => app.count("label:画线工具 趋势线") === 1);
  await app.press("label:关闭画线工具箱");
  await app.press("label:画线工具 趋势线");
  await app.press("本地K线主图", { position: { x: 560, y: 200 } });
  await app.press("本地K线主图", { position: { x: 760, y: 300 } });
  await app.drag("调节CCL高度", { y: -80 });
});

test("f12 opens the drawing toolbox, 2 Enter switches the period, and the dialogs open", async () => {
  const app = await open("./App.tsx", PARITY);
  await openJ2701(app);
  await app.keyboard.press("f12");
  await app.waitFor("label:画线工具箱");
  for (const name of ["默认颜色/线型/粗细", "画线管理"]) {
    if (app.count(`label:画线工具 ${name}`) === 0) await app.press(`label:勾选画线工具 ${name}`);
    await app.waitUntil(() => app.count(`label:画线工具 ${name}`) === 1);
  }
  expect(app.texts()).toContain("画线工具的使用技巧");
  await app.press("label:关闭画线工具箱");
  await app.waitUntil(() => app.count("label:画线工具箱") === 0);

  await app.press("label:画线工具 默认颜色/线型/粗细");
  await app.waitFor("线型");
  await app.press("label:关闭默认颜色/线型/粗细");
  await app.waitUntil(() => app.count("label:关闭默认颜色/线型/粗细") === 0);

  await app.press("label:画线工具 画线管理");
  await app.waitFor("定位点");
  await app.press("关闭");
  await app.waitUntil(() => app.count("定位点") === 0);

  await app.keyboard.press("2");
  await app.keyboard.press("enter");
  await app.waitFor("3分钟");
});
