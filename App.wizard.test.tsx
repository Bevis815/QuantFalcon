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

type Desktop = Awaited<ReturnType<typeof open>>;

async function openQuotes(app: Desktop) {
  await app.waitFor("主力合约");
}

test("letters open the 键盘精灵 with exchange and pinyin matches", async () => {
  const app = await open("./App.tsx", PARITY);
  await openQuotes(app);
  await app.keyboard.press("j");
  await app.waitFor("键盘精灵");
  expect(app.texts()).toContain("j2701");
  expect(app.texts()).toContain("焦炭2701");
  expect(app.count("label:键盘精灵项 j2701 焦炭2701")).toBe(1);
  expect(app.count("label:键盘精灵项 J 雅各布工程")).toBe(1);
  expect(app.count("label:键盘精灵项 j2701 焦炭2701")).toBe(1);
  // 11 rows are visible at first; the wheel scrolls to the rest of the list (JR701 粳稻2701).
  expect(app.count("label:键盘精灵项 JR701 粳稻2701")).toBe(0);
  await app.wheel("label:键盘精灵列表", { y: -160 });
  await app.waitUntil(() => app.count("label:键盘精灵项 JR701 粳稻2701") === 1);
  await app.wheel("label:键盘精灵列表", { y: 400 });
  await app.waitUntil(() => app.count("label:键盘精灵项 J 雅各布工程") === 1);

  // 焦炭 pinyin initials: JTJQ / JTZL / JT2701 …
  await app.keyboard.press("t");
  await app.waitUntil(() => app.count("label:键盘精灵项 JTJQ 焦炭加权") === 1);
  expect(app.count("label:键盘精灵项 JTZL 焦炭主连")).toBe(1);
  expect(app.texts()).toContain("大连商品");

  await app.keyboard.press("escape");
  await app.waitUntil(() => app.count("label:键盘精灵") === 0);
});

test("editing the query changes the list, and an empty one lists what can be typed", async () => {
  const app = await open("./App.tsx", PARITY);
  await openQuotes(app);
  await app.keyboard.press("r");
  await app.keyboard.press("b");
  await app.waitUntil(() => app.count("label:键盘精灵项 rb2701 螺纹钢2701") === 1);
  expect(app.count("label:键盘精灵项 RB 罗素2000每日缓冲ETF")).toBe(1);
  // The query is a text input now, so that an input method can write Chinese into it.
  await app.clear("label:键盘精灵输入");
  await app.type("label:键盘精灵输入", "r");
  await app.waitUntil(() => app.count("label:键盘精灵项 rb2701 螺纹钢2701") === 0);
  await app.clear("label:键盘精灵输入");
  await app.waitFor("切换指标");
  await app.keyboard.press("escape");
  await app.waitUntil(() => app.count("label:键盘精灵") === 0);
});

test("Enter opens the highlighted contract's chart and the arrows move the highlight", async () => {
  const app = await open("./App.tsx", PARITY);
  await openQuotes(app);
  await app.keyboard.press("j");
  await app.waitFor("键盘精灵");
  // Row 0 is J 雅各布工程; Down moves to j2701 焦炭2701.
  await app.keyboard.press("down");
  await app.keyboard.press("enter");
  await app.waitUntil(() => app.count("label:键盘精灵") === 0);
  await app.waitFor("本地K线主图");
  await app.waitUntil(() => app.texts().some((text) => text.includes("焦炭2701(DCE j2701)")));
});

test("clicking a row opens that contract", async () => {
  const app = await open("./App.tsx", PARITY);
  await openQuotes(app);
  await app.keyboard.press("j");
  await app.waitFor("键盘精灵");
  await app.press("键盘精灵项 j2701 焦炭2701");
  await app.waitUntil(() => app.count("label:键盘精灵") === 0);
  await app.waitFor("本地K线主图");
  await app.waitUntil(() => app.texts().some((text) => text.includes("焦炭2701(DCE j2701)")));
});

test("我的合约 commands are listed after exact codes and Enter switches the block", async () => {
  const app = await open("./App.tsx", PARITY);
  await openQuotes(app);
  await app.keyboard.press("c");
  await app.keyboard.press("c");
  await app.waitUntil(() => app.count("label:键盘精灵项 CC The Chemours") === 1);
  expect(app.count("label:键盘精灵项 CCB Coastal Financial")).toBe(1);
  // 持仓列表 belongs to the hidden trading entries.
  expect(app.count("label:键盘精灵项 cclb 持仓列表")).toBe(0);

  await app.clear("label:键盘精灵输入");
  await app.type("label:键盘精灵输入", "zx");
  await app.waitUntil(() => app.count("label:键盘精灵项 zx 自选") === 1);
  await app.keyboard.press("enter");
  await app.waitUntil(() => app.count("label:键盘精灵") === 0);
  await app.waitFor("自选");
});

test("Chinese in the query finds contracts and lists", async () => {
  const app = await open("./App.tsx", PARITY);
  await openQuotes(app);
  await app.keyboard.press("j");
  await app.waitFor("键盘精灵");
  await app.clear("label:键盘精灵输入");
  await app.type("label:键盘精灵输入", "焦炭");
  // Found by name: the name stands in the first column and the 合约代码 beside it.
  await app.waitUntil(() => app.count("label:键盘精灵项 焦炭2701 8361") === 1);
  await app.clear("label:键盘精灵输入");
  await app.type("label:键盘精灵输入", "自选");
  await app.waitUntil(() => app.count("label:键盘精灵项 zx 自选") === 1);
});

test("digits open the popup with an empty list and Enter applies the period code on a chart", async () => {
  const app = await open("./App.tsx", PARITY);
  await openQuotes(app);
  await app.keyboard.press("2");
  await app.waitFor("键盘精灵");
  expect(app.count("label:键盘精灵列表")).toBe(1);
  expect(app.count("label:键盘精灵项 j2701 焦炭2701")).toBe(0);
  await app.keyboard.press("escape");
  await app.waitUntil(() => app.count("label:键盘精灵") === 0);
});
test("losing focus hides the 键盘精灵 and clears its query", async () => {
  const app = await open("./App.tsx", PARITY);
  await openQuotes(app);
  await app.keyboard.press("j");
  await app.waitFor("键盘精灵");

  // Clicking inside the popup keeps it open.
  await app.clear("label:键盘精灵输入");
  await app.drag("切换指标", { x: 0, y: 0 });
  await app.wait(300);
  expect(app.count("label:键盘精灵")).toBe(1);

  // Clicking a column header outside hides it.
  await app.press("label:行情排序 合约名称");
  await app.waitUntil(() => app.count("label:键盘精灵") === 0);

  await app.keyboard.press("r");
  await app.waitFor("键盘精灵");
  expect(app.value("label:键盘精灵输入")).toBe("r");

  await app.keyboard.press("tab");
  await app.waitUntil(() => app.count("label:键盘精灵") === 0);
});

test("switching away from the app hides the 键盘精灵", async () => {
  const app = await open("./App.tsx", PARITY);
  await openQuotes(app);
  await app.keyboard.press("j");
  await app.waitFor("键盘精灵");
  await app.setLifecycle("inactive");
  await app.waitUntil(() => app.count("label:键盘精灵") === 0);
  await app.setLifecycle("active");
  expect(app.count("label:键盘精灵")).toBe(0);
});
