// SPDX-License-Identifier: GPL-3.0-only
import { expect, open, test } from "nsh/test";

test("floating falcon opens and closes the AI chat without leaving quotes", async () => {
  const app = await open("./App.tsx", { width: 1280, height: 900, platform: "windows" });
  await app.waitFor("主力合约");
  expect(app.texts()).toContain("系统工具");
  expect(app.texts()).toContain("行情未连接");

  const start = app.layout("id:floating-falcon");
  expect(start).toBeTruthy();
  expect(start!.x).toBeGreaterThan(900);
  expect(start!.y).toBeGreaterThan(600);

  await app.press("QuantFalcon AI");
  await app.waitFor("你的智能量化研究助手。");
  expect(app.texts()).toContain("新建会话");
  expect(app.texts()).toContain("关闭");
  expect(app.texts()).toContain("主力合约");

  await app.press("关闭");
  await app.waitFor("主力合约");
  expect(app.texts()).not.toContain("你的智能量化研究助手。");

  const beforeDrag = app.layout("id:floating-falcon");
  await app.drag("id:floating-falcon", { x: -80, y: -40 });
  const afterDrag = app.layout("id:floating-falcon");
  expect(afterDrag!.x).toBeLessThan(beforeDrag!.x - 20);
  expect(afterDrag!.y).toBeLessThan(beforeDrag!.y - 10);
  expect(app.texts()).not.toContain("你的智能量化研究助手。");

  await app.setViewport(960, 700);
  await app.waitFor("主力合约");
  const resized = app.layout("id:floating-falcon");
  expect(resized).toBeTruthy();
  expect(resized!.x).toBeGreaterThanOrEqual(108);
  expect(resized!.x + resized!.width).toBeLessThanOrEqual(960);
  expect(resized!.y).toBeGreaterThanOrEqual(0);
  expect(resized!.y + resized!.height).toBeLessThanOrEqual(700);
  expect(app.texts()).toContain("系统工具");
  expect(app.texts()).toContain("行情未连接");
});
