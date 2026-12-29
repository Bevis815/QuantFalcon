// SPDX-License-Identifier: GPL-3.0-only
import { expect, open, test } from "nsh/test";
import { tr } from "./src/i18n";
import { localSetting } from "./src/local-settings";

const brandTests: { detect: string; version: string; cases: [string, string][] } =
  JSON.parse(localSetting("BRAND_TEST_DATA"));

test("help and online support are hidden and the toolbar has no brand logo", async () => {
  const app = await open("./App.tsx", { width: 1280, height: 900, platform: "windows" });
  await app.waitFor("主力合约");
  expect(app.texts()).not.toContain("QuantFalcon");
  expect(app.texts()).toContain("系统工具");
  expect(app.texts()).not.toContain("帮助");
  expect(app.texts()).not.toContain("在线客服");

  await app.press("系统工具 >> nth=0");
  await app.waitFor("语言");
  expect(app.texts().some((text) => new RegExp(`${brandTests.detect}|QuantFalcon官网`, "i").test(text))).toBe(false);
});

test("dynamic display text uses the new brand", () => {
  for (const [source, expected] of brandTests.cases) {
    expect(tr(source)).toBe(expected);
  }
  expect(tr("螺纹钢2705")).toBe("螺纹钢2705");
});
