// SPDX-License-Identifier: GPL-3.0-only
import { expect, open, test } from "nsh/test";
import { moveColumn, orderedColumns, sortQuoteRows } from "./src/pages/quote-columns";
import { quoteText } from "./src/pages/quote-display";

test("quote sorting compares numbers and units and keeps missing values last", () => {
  const values = ["2.5万", "—", "-3", "1.20亿", "900", "----", "2.5万"];
  const rows = values.map((value, index) => ({ value, index }));
  const cell = (row: { value: string }) => quoteText(row.value === "----" ? undefined : row.value);
  expect(sortQuoteRows(rows, "deposited", false, cell).map((row) => row.index)).toEqual([2, 4, 0, 6, 3, 1, 5]);
  expect(sortQuoteRows(rows, "deposited", true, cell).map((row) => row.index)).toEqual([3, 0, 6, 4, 2, 1, 5]);
  expect(moveColumn(["direction", "name", "last", "volume"], "volume", "name")).toEqual(["direction", "volume", "name", "last"]);
  expect(orderedColumns([{ key: "direction" }, { key: "name" }, { key: "last" }, { key: "volume" }], ["volume", "name"]).map((c) => c.key))
    .toEqual(["direction", "volume", "name", "last"]);
});

type App = Awaited<ReturnType<typeof open>>;
function symbols(app: App): string[] {
  const out: string[] = [];
  const walk = (node: any) => {
    if (!node) return;
    if (typeof node.label === "string" && node.label.startsWith("查看 ")) out.push(node.label.slice(3));
    for (const child of node.children ?? []) walk(child);
  };
  walk(app.accessibility());
  return out;
}

test("quote headers sort, move, resize, hide and remember columns", async () => {
  const app = await open("./App.tsx", { width: 1600, height: 900, platform: "windows" });
  await app.waitFor("label:行情排序 最新");
  const original = symbols(app);
  expect(original.length).toBeGreaterThan(5);

  await app.press("label:行情排序 序号");
  expect(symbols(app)).toEqual(original);
  await app.press("label:行情排序 序号");
  const reversed = symbols(app);
  expect(reversed[0]).not.toBe(original[0]);
  await app.press("label:行情排序 序号");
  expect(symbols(app)).toEqual(original);

  await app.press("label:行情排序 合约名称");
  expect(symbols(app)).not.toEqual(original);
  await app.press("label:行情排序 合约名称");
  await app.press("label:行情排序 合约名称");
  expect(symbols(app)).toEqual(original);

  await app.drag("label:调整列宽 合约名称", { x: 60 });
  expect(app.layout("label:行情排序 合约名称")?.width).toBe(192);
  await app.drag("label:调整列宽 合约名称", { x: -40 });
  expect(app.layout("label:行情排序 合约名称")?.width).toBe(152);
  expect(symbols(app)).toEqual(original);

  await app.drag("label:行情排序 最新", "label:行情排序 合约名称");
  expect(app.layout("label:行情排序 最新")!.x).toBeLessThan(app.layout("label:行情排序 合约名称")!.x);
  expect(symbols(app)).toEqual(original);

  const lastHeader = app.layout("label:行情排序 最新")!;
  const firstPrice = app.layout(`label:查看 ${original[0]}`)!;
  expect(firstPrice.x).toBeLessThanOrEqual(lastHeader.x);

  await app.rightClick("label:行情排序 交易所");
  await app.chooseMenuItem("隐藏此列");
  expect(app.count("label:行情排序 交易所")).toBe(0);

  await app.reopen();
  await app.waitFor("label:行情排序 最新");
  await app.waitUntil(() => app.layout("label:行情排序 合约名称")?.width === 152);
  expect(app.layout("label:行情排序 最新")!.x).toBeLessThan(app.layout("label:行情排序 合约名称")!.x);
  expect(app.count("label:行情排序 交易所")).toBe(0);

  await app.rightClick("label:行情排序 最新");
  await app.chooseMenuItem("显示栏目 > 交易所");
  await app.waitFor("label:行情排序 交易所");

  await app.rightClick("label:行情排序 最新");
  await app.chooseMenuItem("恢复默认栏目");
  expect(app.layout("label:行情排序 合约名称")?.width).toBe(132);
  expect(app.layout("label:行情排序 合约名称")!.x).toBeLessThan(app.layout("label:行情排序 最新")!.x);
});

test("a long stock list sorts as a whole", async () => {
  const app = await open("./App.tsx", { width: 1600, height: 900, platform: "windows" });
  await app.waitFor("主力合约");
  await app.press("股票");
  await app.press("label:国内股票");
  await app.waitFor("label:行情排序 代码");
  const original = symbols(app);
  const began = Date.now();
  await app.press("label:行情排序 代码");
  const ascending = symbols(app);
  console.log("stock sort ms", Date.now() - began, original.slice(0, 5), ascending.slice(0, 5));
  await app.press("label:行情排序 代码");
  const descending = symbols(app);
  console.log("stock desc", descending.slice(0, 5));
  expect(ascending.length).toBeGreaterThan(0);
  expect(descending[0]).not.toBe(ascending[0]);
  await app.press("label:行情排序 代码");
  expect(symbols(app)).toEqual(original);
});
