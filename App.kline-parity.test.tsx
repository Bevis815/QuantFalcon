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
  await app.waitFor("本地K线主图");
}

test("the chart context menu lists the expected items and submenus", async () => {
  const app = await open("./App.tsx", PARITY);
  await openJ2701(app);
  await app.rightClick("label:本地K线主图 >> nth=0");
  const labels = app.texts().slice(-30);
  expect(labels).toContain("最近时间范围");
  expect(labels).toContain("叠加/删除技术指标");
  expect(labels).not.toContain("指标管理");

  await app.press("最近时间范围");
  await app.waitFor("最近1天");
  expect(app.texts()).toContain("最近2天");
  expect(app.texts()).toContain("最近5天");
  await app.press("最近5天");
});

test("the 更多 submenu lists the expected action items", async () => {
  const app = await open("./App.tsx", PARITY);
  await openJ2701(app);
  await app.rightClick("label:本地K线主图 >> nth=0");
  await app.keyboard.press("end");
  await app.keyboard.press("enter");
  await app.waitFor("多股同列");
  const more = app.texts();
  expect(more).toContain("消除跳空");
  expect(more.some((text) => text.startsWith("股票除权/复权"))).toBe(true);
  expect(more).not.toContain("左翻");
  expect(more).not.toContain("水平放大");
});

test("指标参数修改 and 叠加技术指标 dialogs open from the chart menu", async () => {
  const app = await open("./App.tsx", PARITY);
  await openJ2701(app);
  await app.rightClick("label:本地K线主图 >> nth=0");
  await app.press("设置指标参数");
  await app.waitFor("指标参数修改");
  expect(app.texts()).toContain("名称");
  expect(app.texts()).toContain("当前值");
  expect(app.texts()).toContain("MA组合的算法");
  expect(app.texts()).toContain("算数平均MA ▾");
  expect(app.texts()).toContain("引用系统参数");
  expect(app.texts()).toContain("K线");
  await app.press("取消");
  await app.waitUntil(() => app.count("指标参数修改") === 0);

  // New periods and another algorithm change the averages in place.
  await app.rightClick("label:本地K线主图 >> nth=0");
  await app.press("设置指标参数");
  await app.waitFor("指标参数修改");
  await app.press("label:N1 加1");
  await app.press("label:选择MA组合的算法");
  await app.press("label:算法 三角TRMA");
  await app.press("确定");
  await app.waitUntil(() => app.texts().some((text) => text.startsWith("MA6 ")));
  expect(app.texts().some((text) => text.startsWith("MA5 "))).toBe(false);
  await app.rightClick("label:本地K线主图 >> nth=0");
  await app.press("设置指标参数");
  await app.waitFor("三角TRMA ▾");
  await app.press("引用系统参数");
  await app.press("label:选择MA组合的算法");
  await app.press("label:算法 算数平均MA");
  await app.press("确定");
  await app.waitUntil(() => app.texts().some((text) => text.startsWith("MA5 ")));

  await app.rightClick("label:本地K线主图 >> nth=0");
  await app.press("叠加/删除技术指标");
  await app.waitFor("页面参数");
  expect(app.texts().some((text) => text.includes("K线形态"))).toBe(true);
  expect(app.texts()).toContain("选入 >>");
  expect(app.texts()).toContain("<< 选出");
  await app.press("确定");
  await app.waitUntil(() => app.count("页面参数") === 0);
});

test("the Tick period shows the Tick-only context menu", async () => {
  const app = await open("./App.tsx", PARITY);
  await openJ2701(app);
  await app.keyboard.press("0");
  await app.keyboard.press("enter");
  await app.waitUntil(() => app.texts().some((text) => text.includes("Tick")));
  await app.rightClick("label:本地K线主图 >> nth=0");
  await app.waitFor("叠加/删除技术指标");
  const labels = app.texts();
  expect(labels).toContain("显示右侧盘口信息");
  expect(labels).not.toContain("交易复盘");
  expect(labels).not.toContain("分析周期");
  expect(labels).not.toContain("画线分析");
  expect(labels).not.toContain("画线预警");
});
