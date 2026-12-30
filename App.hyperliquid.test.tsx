// SPDX-License-Identifier: GPL-3.0-only
import { expect, open, test } from "nsh/test";

async function shot(app: Awaited<ReturnType<typeof open>>, name: string) {
  try {
    await app.screenshot(`_audit_out/hyperliquid/${name}.png`);
  } catch (error) {
    if (!String(error).includes("screenshot needs a real platform")) throw error;
  }
}

test("Hyperliquid shows public perpetual quotes, details and local watchlist", async () => {
  const app = await open("./App.tsx", { width: 1440, height: 960, platform: "windows", network: "live" });
  await app.waitUntil(() => app.count("主力合约") > 0 || app.count("进入主界面") > 0, { timeout: 15000 });
  if (app.count("进入主界面") > 0) await app.press("进入主界面");
  await app.waitFor("主力合约");
  await app.press("label:Hyperliquid");
  await app.waitFor("label:Hyperliquid 永续合约", { timeout: 30000 });
  await app.press("label:Hyperliquid 永续合约");
  await app.waitFor("label:查看 Hyperliquid BTC", { timeout: 30000 });
  await app.waitFor("实时行情", { timeout: 30000 });

  await app.waitFor("最新价（标记价）");

  await shot(app, "initial");
  await app.press("label:Hyperliquid排序 合约名称");
  await app.waitFor("合约名称 ▲");
  await app.press("label:Hyperliquid排序 合约名称");
  await app.press("label:Hyperliquid排序 合约名称");

  await app.scroll("label:Hyperliquid行情列表", 700);
  await app.wait(1500);
  await shot(app, "horizontal");
  await app.scroll("label:Hyperliquid行情列表", -3000);

  await app.scroll("label:Hyperliquid合约行", 800);
  await app.wait(1500);
  await shot(app, "scrolled");
  await app.scroll("label:Hyperliquid合约行", -3000);

  expect(app.texts().includes("交易所")).toBe(false);
  expect(app.texts().includes("隐藏已下架")).toBe(false);
  expect(app.texts().includes("显示已下架")).toBe(false);
  expect(app.texts().includes("回到首列")).toBe(false);
  expect(app.texts().includes("列配置")).toBe(false);
  expect(app.texts().some((t) => t.endsWith("个合约"))).toBe(false);
  expect(app.count("label:搜索Hyperliquid合约")).toBe(0);
  expect(app.count("label:Hyperliquid最小涨幅")).toBe(0);
  expect(app.count("label:Hyperliquid最大涨幅")).toBe(0);
  expect(app.texts().includes("搜索合约")).toBe(false);
  const nameWidth = app.layout("label:Hyperliquid排序 合约名称")?.width ?? 0;
  await app.hover("label:调整列宽 合约名称");
  await shot(app, "resize-hover");
  await app.drag("label:调整列宽 合约名称", { x: 40 });
  expect((app.layout("label:Hyperliquid排序 合约名称")?.width ?? 0) > nameWidth).toBe(true);
  await app.rightClick("label:Hyperliquid排序 合约名称");
  await app.chooseMenuItem("恢复默认栏目");
  await app.waitUntil(() => app.layout("label:Hyperliquid排序 合约名称")?.width === nameWidth);
  await shot(app, "list-toolbar");

  await app.waitFor("label:查看 Hyperliquid BTC");
  await shot(app, "list");

  await app.press("label:Hyperliquid自选 BTC");
  await app.waitFor("★");
  expect(app.count("返回列表")).toBe(0);
  await app.press("label:Hyperliquid 自选");
  await app.waitFor("label:查看 Hyperliquid BTC");

  await app.press("label:查看 Hyperliquid BTC");
  await app.wait(800);
  expect(app.count("返回列表")).toBe(0);
  await app.rightClick("label:查看 Hyperliquid BTC");
  await app.chooseMenuItem("查看K线图");
  await app.waitFor("BTC · Hyperliquid 永续合约");
  await app.waitFor("实时", { timeout: 30000 });
  await app.waitUntil(
    () => app.texts().some((t) => t === "主动买" || t === "主动卖"),
    { timeout: 30000 },
  );
  await app.waitUntil(() => !app.texts().some((t) => t === "暂无K线数据" || t === "正在加载K线…"), { timeout: 30000 });
  await shot(app, "detail");

  await app.press("label:Hyperliquid周期 timeshare");
  await app.waitFor("白色：价格　黄色：估算均价（1分钟K线）");
  await app.waitUntil(() => !app.texts().some((t) => t === "暂无K线数据" || t === "正在加载K线…"), { timeout: 30000 });

  await app.press("label:Hyperliquid周期 3h");
  await app.waitUntil(() => app.texts().some((t) => t.startsWith("MA组合(")));
  await app.waitUntil(() => !app.texts().some((t) => t === "暂无K线数据" || t === "正在加载K线…"), { timeout: 30000 });

  await app.press("label:Hyperliquid合约详情 >> label:资金费率");
  await app.waitFor("历史资金费率", { timeout: 30000 });
  await app.waitUntil(() => app.count("label:Hyperliquid历史资金费率 >> 1小时") > 5, { timeout: 30000 });
  await shot(app, "perp-funding");
  await app.press("label:Hyperliquid合约详情 >> label:持仓量");
  await app.waitFor("历史未平仓量");
  await shot(app, "perp-open-interest");
  expect(app.count("label:Hyperliquid合约详情 >> label:价格预警")).toBe(0);
  expect(app.count("label:Hyperliquid合约详情 >> label:返回列表")).toBe(0);
  await app.press("label:Hyperliquid合约详情 >> label:合约资料");
  await app.waitFor("基本资料", { timeout: 30000 });
  await app.waitFor("最大杠杆", { timeout: 30000 });
  await app.waitFor("数量精度", { timeout: 30000 });
  await app.waitFor("预言机价格", { timeout: 30000 });
  await app.waitFor("最新成交价", { timeout: 30000 });
  await app.waitFor("标记价格", { timeout: 30000 });
  await app.waitFor("保证金等级", { timeout: 30000 });
  await app.waitFor("保存名称", { timeout: 10000 });
  await shot(app, "perp-info");

  await app.press("label:Hyperliquid合约详情 >> label:K线图");
  await app.press("移出自选");
  await app.waitFor("加入自选");
  await app.press("label:行情");
  await app.waitFor("Hyperliquid 自选列表为空");

  await app.press("label:Hyperliquid");
  await app.press("label:Hyperliquid 永续合约");
  await app.waitFor("label:查看 Hyperliquid BTC", { timeout: 30000 });
  await app.waitUntil(() => app.count("label:查看 Hyperliquid AVAX") > 0, { timeout: 30000 });
  await app.rightClick("label:查看 Hyperliquid AVAX");
  await app.chooseMenuItem("查看K线图");
  await app.waitFor("AVAX · Hyperliquid 永续合约");
  await app.press("label:Hyperliquid合约详情 >> label:合约资料");
  await app.waitFor("AVAX", { timeout: 30000 });
  await app.waitFor("最大杠杆", { timeout: 30000 });
  await app.waitFor("等级", { timeout: 30000 });
  await shot(app, "avax-info");
  await app.press("label:行情");

  await app.press("label:Hyperliquid HIP-3 合约");
  await app.waitFor("label:Hyperliquid筛选 DEX", { timeout: 30000 });
  await app.waitFor("合约简称", { timeout: 30000 });
  await app.waitUntil(() => !app.texts().some((t) => t.includes("正在加载 Hyperliquid HIP-3")), { timeout: 30000 });
  await app.press("label:Hyperliquid筛选 DEX");
  await app.waitFor("label:Hyperliquid筛选项 xyz", { timeout: 30000 });
  await app.press("label:Hyperliquid筛选项 xyz");
  await app.waitUntil(() => app.count("label:查看 Hyperliquid xyz:XYZ100") > 0, { timeout: 30000 });
  await app.press("清除筛选");

  await app.press("label:Hyperliquid 现货");
  await app.waitFor("label:Hyperliquid筛选 基础币", { timeout: 30000 });
  await app.waitFor("label:查看 Hyperliquid PURR/USDC", { timeout: 60000 });
  await app.rightClick("label:查看 Hyperliquid PURR/USDC");
  await app.chooseMenuItem("查看K线图");
  await app.waitFor("PURR/USDC · Hyperliquid 现货");
  expect(app.count("label:Hyperliquid合约详情 >> label:价格预警")).toBe(0);
  expect(app.count("label:Hyperliquid合约详情 >> label:返回列表")).toBe(0);
  expect(app.count("label:Hyperliquid合约详情 >> label:资金费率")).toBe(0);
  await app.press("label:Hyperliquid合约详情 >> label:合约资料");
  await app.waitFor("现货资料");
  await app.waitFor("PURR/USDC");
  await shot(app, "spot-info");
  await app.press("label:行情");
  await app.waitFor("label:查看 Hyperliquid PURR/USDC", { timeout: 30000 });

  await app.press("label:期货");
  await app.waitUntil(() => app.count("label:Hyperliquid行情") === 0);
  await app.press("label:外盘");
  expect(app.count("label:Hyperliquid行情")).toBe(0);
  await app.press("label:Hyperliquid");
  await app.press("label:Hyperliquid 永续合约");
  await app.waitFor("label:查看 Hyperliquid BTC", { timeout: 30000 });
}, 240000);
