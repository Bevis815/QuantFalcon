// SPDX-License-Identifier: GPL-3.0-only
import { expect, open, test } from "nsh/test";

const openDesktop = () => open("./App.tsx", { width: 1280, height: 900, platform: "windows" });
type Desktop = Awaited<ReturnType<typeof openDesktop>>;

async function menu(app: Desktop, name: string, item: string) {
  await app.press(`${name} >> nth=0`);
  await app.press(`${item} >> nth=${app.count(item) > 1 ? 1 : 0}`);
}

async function openJ2701(app: Desktop) {
  await app.waitFor("主力合约");
  await app.press("自选");
  await app.waitFor("自选存储已就绪");
  await app.press("清空自选");
  await app.type("label:自选代码", "j2701");
  await app.press("加入自选");
  await app.waitFor("焦炭2701");
  await app.press("查看 J2701");
  await app.press("查看 J2701");
  await app.waitFor("本地持仓量");
}

test("a horizontal line keeps the price axis and is removed in 画线管理", async () => {
  const app = await openDesktop();
  await openJ2701(app);
  const prices = () => app.texts().filter((text) => /^\d+\.\d$/.test(text));
  const axis = prices();
  expect(axis.length >= 2).toBe(true);
  await app.keyboard.press("f12");
  await app.waitFor("label:画线工具箱");
  if (app.count("label:画线工具 水平线") === 0) await app.press("label:勾选画线工具 水平线");
  await app.waitUntil(() => app.count("label:画线工具 水平线") === 1);
  await app.press("label:关闭画线工具箱");
  await app.press("label:画线工具 水平线");
  await app.press("label:画线手柄层", { position: { x: 300, y: 120 } });
  await app.waitUntil(() => app.count("label:水平线") === 1);
  const chart = app.layout("label:画线手柄层")!;
  const line = app.layout("label:水平线 >> nth=0")!;
  expect(line.width).toBe(chart.width);
  expect(Math.abs(line.y - chart.y - 120) < 2).toBe(true);
  for (const label of axis) expect(prices()).toContain(label);
  // J2701 moves in steps of 0.5.
  const price = Number(app.texts().find((text) => text.startsWith("水平线 "))!.slice(4));
  expect(price * 2).toBe(Math.round(price * 2));

  await menu(app, "系统工具", "画线管理");
  await app.waitFor("定位点");
  expect(app.windowIds()).toContain("quantfalcon-drawings");
  await app.press("画线 1");
  await app.press("删除");
  await app.waitFor("没有画线");
  expect(app.count("label:水平线")).toBe(0);
});

test("a page is saved, restored and set as start page", async () => {
  const app = await openDesktop();
  await openJ2701(app);
  await menu(app, "个性化", "页面另存为");
  await app.waitFor("页面名称：");
  await app.type("label:页面名称", "测试页");
  await app.press("确认");
  await app.press("label:行情");
  await app.waitFor("label:合约行");
  await menu(app, "个性化", "页面还原");
  await app.waitFor("本地持仓量");
  await menu(app, "个性化", "设置起始页");
  await app.press("页面 测试页");
  await app.press("设置为起始页");
  await app.waitFor("是");
  await app.press("取消起始页");
  await app.waitUntil(() => !app.texts().includes("是"));
});

test("shortcuts and the toolbar menu", async () => {
  const app = await openDesktop();
  await app.waitFor("主力合约");
  await app.keyboard.press("ctrl+2");
  await app.waitFor("K线工作台");
  await app.keyboard.press("f6");
  await app.waitFor("自选存储已就绪");
  await app.rightClick("label:主工具栏");
  const labels = app.menu()!.map((item) => item.label);
  expect(labels).toContain("新开K线副本");
  expect(labels).toContain("恢复默认布局");
});
