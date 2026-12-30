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

const OUT = "testdata/ui-parity/rebuild";

async function shot(app: Awaited<ReturnType<typeof open>>, name: string) {
  try {
    await app.screenshot(`${OUT}/${name}`);
  } catch (error) {
    const message = String(error);
    if (!message.includes("screenshot needs a real platform")) throw error;
  }
}

test("restore check shows interest and f10, and no trading entry", async () => {
  const app = await open("./App.tsx", PARITY);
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
  await shot(app, "07-kline-open-interest.png");
  await app.press("F10资料");
  await app.waitFor("label:F10资料页");
  await shot(app, "08-f10-contract.png");
  // The trading entries are hidden, see src/trade-entries.ts.
  expect(app.count("下单小窗口")).toBe(0);
});
