// SPDX-License-Identifier: GPL-3.0-only
// Offline checks of the three Hyperliquid information pages. The answers below are test fixtures.
import { expect, open, test } from "nsh/test";

const HOUR = 3600000;
const NOW = Date.UTC(2026, 11, 28, 8, 30, 5);
const LAST = Date.UTC(2026, 11, 28, 8, 0, 0);

const contracts: Record<string, any> = {
  kPEPE: {
    index: 13, leverage: 10, digits: 0, funding: "0.00125", mark: "0.0041234", oi: "21234567890", table: 52,
    tiers: [{ lowerBound: "0.0", maxLeverage: 10 }, { lowerBound: "20000000.0", maxLeverage: 5 }],
  },
  AVAX: {
    index: 6, leverage: 20, digits: 2, funding: "-0.0034", mark: "13.05", oi: "4567890.12", table: 20,
    tiers: [{ lowerBound: "0.0", maxLeverage: 20 }],
  },
};

function server() {
  const state = { live: true, names: {} as Record<string, string>, calls: [] as any[], older: 0 };
  const quote = (symbol: string) => {
    const c = contracts[symbol];
    return {
      symbol, name: state.names[symbol] ?? symbol, last: c.mark, markPx: c.mark, funding: c.funding,
      fundingRaw: "0.0000125", premium: "-0.0412", openInterest: c.oi, oiNotional: "87558617.37", szDecimals: c.digits,
      change: "-0.0001", changePct: "-2.37", dayNtlVlm: "12345678.9", lastTrade: null, oraclePx: "0.004125",
      maxLeverage: c.leverage,
    };
  };
  const detail = (symbol: string, interval: string) => {
    const c = contracts[symbol];
    return {
      interval, quote: quote(symbol), candles: [], trades: [], oiHistory: [], funding: [],
      instrument: {
        symbol, assetIndex: c.index, szDecimals: c.digits, maxLeverage: c.leverage, marginTableId: c.table,
        key: { exchange: "hyperliquid", marketType: "perp", dex: "", id: `hyperliquid|perp||${symbol}` },
      },
      marginTable: { description: "", marginTiers: c.tiers }, collateralName: "USDC", collateralToken: 0,
      predictedFundings: [
        { venue: "BinPerp", fundingPct: "0.01", nextFundingTime: LAST + 8 * HOUR, fundingIntervalHours: 8 },
        { venue: "HlPerp", fundingPct: "0.0025", nextFundingTime: LAST, fundingIntervalHours: 1 },
      ],
      avgPx: "0.00417", exchangeMidPx: "0.0041235", bookMidPx: null, impactPxs: ["0.004123", "0.004124"],
      infoUpdatedAtMs: NOW, infoQuality: { isStale: !state.live },
    };
  };
  const answer = (action: string, q: any): any => {
    state.calls.push({ action, ...q });
    if (action === "view") {
      return {
        live: state.live, connection: state.live ? "connected" : "reconnecting", initialized: true, serverTime: NOW,
        rows: Object.keys(contracts).map(quote), errors: {}, displayNames: state.names,
        config: { oiIntervalMs: 60000 }, detail: q.detail ? detail(q.detail, q.interval) : null,
      };
    }
    if (action === "fundingHistory") {
      if (q.older) state.older++;
      const count = q.range === "1d" ? 24 : q.range === "all" ? 200 + state.older * 100 : 168;
      const revision = `${q.symbol}|${q.range}|${count}`;
      return {
        symbol: q.symbol, range: q.range, revision, loading: false, complete: state.older > 0, error: null, updatedAtMs: NOW,
        rows: q.revision === revision ? null : Array.from({ length: count }, (_, i) => ({
          time: LAST - i * HOUR, fundingPct: i === 1 ? "-0.0007" : contracts[q.symbol].funding,
          premiumPct: i === 2 ? null : "0.0123", intervalHours: 1,
        })),
      };
    }
    if (action === "oiHistory") {
      // AVAX has no local samples yet.
      const empty = q.symbol === "AVAX";
      return {
        symbol: q.symbol, range: q.range, revision: `${q.symbol}|${q.range}`, sampleMs: 60000,
        firstMs: empty ? null : LAST - 120000, latestMs: empty ? null : LAST, change24h: null, change24hPct: null,
        rows: empty ? [] : [
          { time: LAST, openInterest: "21234567890", notional: "87558617.37", avgPx: null, changePct: "0.0123", gap: false },
          { time: LAST - 600000, openInterest: "21231956210", notional: "87547848.24", avgPx: "0.00417", changePct: null, gap: false },
        ],
      };
    }
    if (action === "setting" && q.key === "displayNames") state.names = q.value;
    return {};
  };
  return { state, answer };
}

async function start() {
  const { state, answer } = server();
  const app = await open("./App.tsx", {
    width: 1440, height: 900, platform: "windows",
    modules: { "quantfalcon-native": {
      "Core.hyperliquid": (action: string, payload: string) => JSON.stringify(answer(action, JSON.parse(payload))),
    } },
  });
  await app.waitUntil(() => app.count("主力合约") > 0 || app.count("进入主界面") > 0, { timeout: 15000 });
  if (app.count("进入主界面") > 0) await app.press("进入主界面");
  await app.waitFor("主力合约");
  await app.press("label:Hyperliquid");
  await app.press("label:Hyperliquid 永续合约");
  await app.waitFor("label:查看 Hyperliquid kPEPE", { timeout: 10000 });
  for (const title of ["序号", "代码", "UTC日增仓", "速涨", "现涨"]) expect(app.count(`label:Hyperliquid排序 ${title}`)).toBe(0);
  expect(app.count("label:Hyperliquid排序 合约名称")).toBe(1);
  await app.rightClick("label:查看 Hyperliquid kPEPE");
  await app.chooseMenuItem("查看K线图");
  await app.waitFor("label:Hyperliquid合约详情");
  return { app, state };
}

const tab = (name: string) => `label:Hyperliquid合约详情 >> label:${name}`;
const FUNDING = "label:Hyperliquid资金费率页";
const OI = "label:Hyperliquid未平仓量页";

test("funding page shows rates, settlement and paged history", async () => {
  const { app, state } = await start();
  const panel = app.layout("label:Hyperliquid右侧行情");
  await app.press(tab("资金费率"));
  await app.waitFor(`${FUNDING} >> kPEPE · Hyperliquid 永续合约`);
  await app.waitFor(`${FUNDING} >> +0.0025%`);
  // The settlement returned by the API has passed, so the next hour is shown.
  await app.waitFor(`${FUNDING} >> 12-28 09:00 UTC`);
  await app.waitFor(`${FUNDING} >> 2026-12-28 08:30:05 UTC`);
  await app.waitFor(`${FUNDING} >> 2026-12-28 08:00:00`);
  await app.waitFor(`${FUNDING} >> -0.0007%`);
  expect(app.layout("label:Hyperliquid右侧行情")).toEqual(panel);
  // Rows outside the viewport are not mounted.
  expect(app.count("1小时") < 60).toBe(true);

  await app.press("label:Hyperliquid历史范围 全部");
  await app.waitFor("加载更早记录");
  await app.press("加载更早记录");
  await app.waitFor("已到最早记录");
  expect(state.older).toBe(1);
  await app.press("label:Hyperliquid历史范围 1天");
  await app.waitUntil(() => state.calls.some((c) => c.action === "fundingHistory" && c.range === "1d"));
  await app.waitUntil(() => app.count("已到最早记录") === 0);
}, 60000);

test("open interest page uses local samples and says when there are none", async () => {
  const { app } = await start();
  await app.press(tab("持仓量"));
  await app.waitFor(`${OI} >> 87,558,617.37`);
  await app.waitFor(`${OI} >> 21,231,956,210`);
  await app.waitFor(`${OI} >> +0.0123%`);
  await app.waitFor("OI 名义价值（USDC）");
  expect(app.texts().some((t) => t.startsWith("本地采样始于 2026-12-28 07:58:00 UTC"))).toBe(true);

  await app.press("label:下翻");
  await app.waitFor(`${OI} >> AVAX · Hyperliquid 永续合约`);
  await app.waitUntil(() => app.texts().some((t) => t.startsWith("暂无本地采样")));
  await app.waitFor(`${OI} >> 4,567,890.12`);
  expect(app.count(`${OI} >> 21,231,956,210`)).toBe(0);
}, 60000);

test("contract info, margin tiers and names follow the selected contract", async () => {
  const { app, state } = await start();
  await app.press(tab("合约资料"));
  await app.waitFor("基本资料");
  await app.waitFor("全仓 / 逐仓");
  await app.waitFor("20,000,000");
  await app.waitFor("marginTableId 52");
  await app.waitFor("USDC（Token Index 0）");
  await app.waitFor("冲击价格（买 / 卖）");

  await app.press("label:下翻");
  await app.waitFor("hyperliquid|perp||AVAX");
  await app.waitFor("marginTableId 20");
  expect(app.count("20,000,000")).toBe(0);

  await app.type("label:Hyperliquid显示名称", "雪崩");
  await app.press("保存名称");
  await app.waitUntil(() => state.names.AVAX === "雪崩");
  expect(state.names.kPEPE).toBe(undefined);

  await app.press(tab("资金费率"));
  await app.waitFor(`${FUNDING} >> -0.0034%`);
  state.live = false;
  await app.waitUntil(() => app.texts().some((t) => t.includes("数据已过期")), { timeout: 5000 });
}, 60000);
