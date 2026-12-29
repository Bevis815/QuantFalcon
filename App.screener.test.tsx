// SPDX-License-Identifier: GPL-3.0-only
import { expect, open, test } from "nsh/test";

function openDesktop() {
  return open("./App.tsx", { width: 1280, height: 900, platform: "windows" });
}

test("stock and futures screening pages filter and return to the quote board", async () => {
  const app = await openDesktop();
  await app.waitFor("主力合约");
  await app.press("期货");
  await app.press("label:期货条件筛选");
  await app.waitFor("添加条件");
  await app.waitUntil(() => app.texts().some((text) => /^共 [1-9]\d* 个，已有行情/.test(text)));

  await app.type("label:筛选代码或名称", "螺纹钢");
  await app.waitUntil(
    () =>
      app.texts().some((text) => /^螺纹钢\d+$/.test(text)) &&
      !app.texts().some((text) => /^300股指\d+$/.test(text)) &&
      app.texts().some((text) => /^共 \d+ 个，已有行情 \d+ 个，符合 [1-9] 个/.test(text)),
  );
  await app.clear("label:筛选代码或名称");
  await app.type("label:筛选代码或名称", "不存在的合约XYZ");
  await app.waitFor("没有符合条件的合约");
  await app.press("label:重置筛选");

  await app.press("label:筛选字段");
  await app.press("label:字段 最新价");
  await app.type("label:条件数值", "99999999");
  await app.press("添加条件");
  await app.waitFor("最新价 ≥ 99999999 ×");
  await app.press("label:删除条件 1");
  await app.waitUntil(() => app.count("最新价 ≥ 99999999 ×") === 0);

  await app.press("下一页");
  await app.waitUntil(() => app.texts().some((text) => /^2\/\d+$/.test(text)));

  await app.press("股票");
  await app.press("label:股票条件筛选");
  await app.waitFor("排除ST");
  await app.waitUntil(() => app.texts().some((text) => /^共 \d{4} 个，已有行情/.test(text)));
  await app.type("label:筛选代码或名称", "浦发银行");
  await app.waitUntil(() => app.texts().filter((text) => text === "浦发银行").length > 0);
  await app.clear("label:筛选代码或名称");
  await app.type("label:筛选代码或名称", "平安银行");
  await app.waitFor("平安银行");

  await app.press("label:国内股票");
  await app.waitFor("label:行情列表");
});

test("an index chart opens its constituent contribution table", async () => {
  const app = await openDesktop();
  await app.waitFor("主力合约");
  await app.press("自选");
  await app.waitFor("自选存储已就绪");
  await app.press("清空自选");
  await app.type("label:自选代码", "000016");
  await app.press("加入自选");
  await app.waitFor("上证50");
  await app.press("上证50 >> nth=0");
  await app.waitFor("label:展开成分贡献度");
  await app.press("label:展开成分贡献度");
  await app.waitFor("上证50 成分贡献度");
  await app.waitFor("共 50");
  await app.press("label:成分下一页");
  await app.waitFor("2/2");
  await app.press("label:成分排序 权重%");
  await app.waitFor("1/2");
  await app.press("label:收起成分贡献度");
  await app.waitFor("label:展开成分贡献度");
});
