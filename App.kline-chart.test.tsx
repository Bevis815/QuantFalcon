// SPDX-License-Identifier: GPL-3.0-only
import { expect, open, test } from "nsh/test";

const openDesktop = () => open("./App.tsx", { width: 1280, height: 900, platform: "windows" });
type Desktop = Awaited<ReturnType<typeof openDesktop>>;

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

test("the title menus switch the indicator of their own pane", async () => {
  const app = await openDesktop();
  await openJ2701(app);
  expect(app.texts()).toContain("CJL");
  expect(app.texts()).toContain("CCL");

  await app.press("label:持仓量指标菜单");
  await app.waitFor("label:切换指标 CJL");
  // The active pane alone lists the shortcuts.
  expect(app.count("label:副图快捷 MACD")).toBe(1);
  await app.press("label:切换指标 CJL");
  await app.waitUntil(() => app.count("label:本地持仓量") === 0);
  expect(app.count("label:本地成交量")).toBe(2);
  expect(app.count("label:关闭指标菜单")).toBe(0);

  await app.press("label:副图快捷 MACD");
  await app.waitFor("label:本地MACD");
  const text = app.texts().join("\n");
  expect(text).toContain("DIFF ");
  expect(text).not.toContain("增仓");

  await app.press("label:主图指标菜单");
  await app.waitFor("label:更多指标");
  await app.press("label:关闭指标菜单", { position: { x: 700, y: 500 } });
  await app.waitUntil(() => app.count("label:更多指标") === 0);
});

test("the main pane labels two prices and shows only its own indicator", async () => {
  const app = await openDesktop();
  await openJ2701(app);
  expect(app.texts().filter((text) => /^\d+\.\d$/.test(text)).length >= 2).toBe(true);
  expect(app.texts().some((text) => text.startsWith("MA60 "))).toBe(true);
  expect(app.count("label:副图快捷 MACD")).toBe(0);
  await app.press("label:主图指标菜单");
  await app.waitFor("label:更多指标");
  const names = app.count("label:切换指标 BOLL");
  if (names > 0) {
    await app.press("label:切换指标 BOLL");
    await app.waitUntil(() => app.texts().includes("BOLL"));
    expect(app.texts().some((text) => text.startsWith("MA60 "))).toBe(false);
  }
});
