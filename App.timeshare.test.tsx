// SPDX-License-Identifier: GPL-3.0-only
import { expect, open, test } from "nsh/test";

test("the timeshare chart shows several days around the previous settlement", async () => {
  const app = await open("./App.tsx", { width: 1280, height: 900, platform: "windows" });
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
  await app.press("分时图 >> nth=0");
  await app.waitFor("label:历史分时价格曲线");
  await app.waitUntil(() => app.texts().includes("12/17"));

  const text = app.texts();
  for (const date of ["12/17", "12/18", "12/21", "12/22"]) expect(text).toContain(date);
  expect(text).toContain("0.00%");
  expect(text.filter((item) => /^[+-]\d+\.\d\d%$/.test(item)).length >= 10).toBe(true);
  expect(text.join("\n")).toContain("日窗");
  await app.screenshot("_audit_out/kline-lines/ts-new.png");

  await app.hover("label:历史分时价格曲线");
  await app.waitUntil(() => app.texts().some((item) => /^12\/\d\d \d\d:\d\d$/.test(item)));
  await app.screenshot("_audit_out/kline-lines/ts-cross.png");

  // Zooming in shows fewer days, down to one with clock times on its axis.
  for (let step = 0; step < 5; step += 1) await app.press("label:放大");
  await app.waitUntil(() => !app.texts().includes("12/21"));
  expect(app.texts()).toContain("21:00");
  await app.screenshot("_audit_out/kline-lines/ts-one.png");
});
