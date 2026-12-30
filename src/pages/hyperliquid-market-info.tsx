// SPDX-License-Identifier: GPL-3.0-only
import { View } from "nsh";
import { Text } from "../ui/localized";
import { fmt, price, type HL } from "./hyperliquid-chart";

const show = (v: unknown): string => {
  if (v === null || v === undefined || v === "") return "—";
  if (typeof v === "object") return JSON.stringify(v);
  return String(v);
};

function Info(props: { label: string; value: unknown }) {
  return (
    <View class="flex-row items-start gap-2">
      <Text class="w-36 shrink-0 text-xs text-muted-foreground">{props.label}</Text>
      <Text raw class="min-w-0 flex-1 text-xs text-foreground">{show(props.value)}</Text>
    </View>
  );
}

export function HyperMarketInfo(props: { detail: () => HL | null }) {
  const kind = () => props.detail()?.instrument?.key?.marketType;
  return (
    <View class="gap-1">
      {kind() === "spot" ? <SpotInfo detail={props.detail} /> : kind() === "hip3" ? <Hip3Info detail={props.detail} /> : <PerpInfo detail={props.detail} />}
    </View>
  );
}

function marginModeText(instrument: HL): string | null {
  if (instrument.marginMode) return String(instrument.marginMode);
  if (instrument.onlyIsolatedLegacy === true) return "isolated";
  return null;
}

function delistedText(value: unknown): string | null {
  if (value === true) return "已下架";
  if (value === false) return "正常";
  return null;
}

function MarginTable(props: { table: HL | null | undefined }) {
  const table = () => props.table ?? null;
  const tiers = () => (Array.isArray(table()?.marginTiers) ? table()!.marginTiers as HL[] : []);
  return (
    <View class="gap-1">
      <Info label="保证金档位" value={table()?.description || (table() ? null : "—")} />
      {tiers().map((tier) => (
        <Info
          label="保证金档位"
          value={`持仓金额 ${show(tier.lowerBound)} 起，最高 ${show(tier.maxLeverage)}x`}
        />
      ))}
    </View>
  );
}

function PerpInfo(props: { detail: () => HL | null }) {
  const d = () => props.detail() ?? {};
  const r = () => d().quote ?? {};
  const i = () => d().instrument ?? {};
  return (
    <View class="gap-1">
      <Info label="市场" value="永续合约" />
      <Info label="合约代码" value={i().symbol ?? r().symbol} />
      <Info label="市场主键" value={i().key?.id} />
      <Info label="数量精度" value={i().szDecimals ?? r().szDecimals} />
      <Info label="最大杠杆" value={(i().maxLeverage ?? r().maxLeverage) == null ? null : `${i().maxLeverage ?? r().maxLeverage}x`} />
      <Info label="保证金模式" value={marginModeText(i())} />
      <Info label="仅逐仓" value={i().onlyIsolatedLegacy === true ? "是" : i().onlyIsolatedLegacy === false ? "否" : null} />
      <Info label="状态" value={delistedText(i().isDelisted ?? r().isDelisted)} />
      <Info label="抵押币" value={d().collateralToken == null ? null : `Token Index ${d().collateralToken}`} />
      <MarginTable table={d().marginTable} />
      <Info label="标记价" value={price(r().markPx)} />
      <Info label="预言机价" value={price(r().oraclePx)} />
      <Info label="中间价" value={price(r().midPx)} />
      <Info label="溢价" value={fmt(r().premium, 4, "%")} />
      <Info label="资金费率" value={fmt(r().funding, 4, "%")} />
      <Info label="持仓量" value={r().openInterest} />
      <Info label="持仓金额（按标记价估算）" value={r().oiNotional == null ? null : fmt(r().oiNotional, 2)} />
    </View>
  );
}

function Hip3Info(props: { detail: () => HL | null }) {
  const d = () => props.detail() ?? {};
  const r = () => d().quote ?? {};
  const i = () => d().instrument ?? {};
  const dex = () => d().dexInfo ?? {};
  const extra = () => d().dexDetails ?? {};
  const limits = () => extra().perpDexLimits ?? {};
  const coinCap = () => (limits().coinToOiCap ?? []).find((p: HL[]) => p[0] === i().symbol)?.[1];
  return (
    <View class="gap-1">
      <Info label="市场" value="HIP-3 合约" />
      <Info label="API coin" value={i().symbol} />
      <Info label="市场主键" value={i().key?.id} />
      <Info label="DEX" value={dex().fullName ? `${dex().dex} · ${dex().fullName}` : dex().dex} />
      <Info label="部署者" value={dex().deployer} />
      <Info label="分类" value={r().category} />
      <Info label="说明" value={r().description} />
      <Info label="关键词" value={Array.isArray(r().keywords) ? r().keywords.join("、") : null} />
      <Info label="状态" value={r().status} />
      <Info label="数量精度" value={i().szDecimals} />
      <Info label="最大杠杆" value={i().maxLeverage == null ? null : `${i().maxLeverage}x`} />
      <Info label="保证金模式" value={i().marginMode ?? (i().onlyIsolatedLegacy === true ? "onlyIsolated（仅逐仓）" : "未知")} />
      <Info label="抵押币" value={d().collateralToken == null ? null : `${r().collateralName ?? "未知"}（Token Index ${d().collateralToken}）`} />
      <MarginTable table={d().marginTable} />
      <Info label="预言机价" value={price(r().oraclePx)} />
      <Info label="中间价" value={price(r().midPx)} />
      <Info label="溢价" value={fmt(r().premium, 4, "%")} />
      <Info label="影响价格" value={Array.isArray(d().impactPxs) ? d().impactPxs.map((p: unknown) => price(p)).join(" / ") : null} />
      <Info label="资金费率原值" value={r().fundingRaw} />
      <Info label="资金费率倍数" value={d().fundingMultiplier} />
      <Info label="持仓金额（估算）" value={r().oiNotional == null ? null : `${fmt(r().oiNotional, 2)} ${r().collateralName ?? ""}（持仓量 × 标记价）`} />
      <Info label="增长模式" value={i().raw?.growthMode} />
      <Info label="DEX 净存入" value={extra().perpDexStatus?.totalNetDeposit} />
      <Info label="DEX 持仓上限" value={limits().totalOiCap} />
      <Info label="合约持仓上限" value={coinCap()} />
      <Info label="合约流式持仓上限" value={d().streamingOiCap} />
      <Info label="达到持仓上限" value={Array.isArray(extra().perpsAtOpenInterestCap) ? (extra().perpsAtOpenInterestCap.includes(i().symbol) ? "是" : "否") : null} />
    </View>
  );
}

function SpotInfo(props: { detail: () => HL | null }) {
  const d = () => props.detail() ?? {};
  const r = () => d().quote ?? {};
  const i = () => d().instrument ?? {};
  const base = () => d().baseToken ?? {};
  const quote = () => d().quoteToken ?? {};
  const token = () => d().tokenDetails ?? {};
  return (
    <View class="gap-1">
      <Info label="市场" value="Spot 现货" />
      <Info label="交易对" value={r().displaySymbol} />
      <Info label="API coin" value={i().symbol} />
      <Info label="市场主键" value={i().key?.id} />
      <Info label="Pair Index" value={i().assetIndex} />
      <Info label="规范交易对" value={r().canonical} />
      <Info label="基础币" value={base().fullName ? `${base().name} · ${base().fullName}` : base().name} />
      <Info label="基础币 Token Index" value={base().tokenIndex} />
      <Info label="基础币 Token ID" value={base().tokenId} />
      <Info label="基础币精度" value={`数量 ${show(base().szDecimals)} / 最小单位 ${show(base().weiDecimals)}`} />
      <Info label="基础币 EVM 合约" value={base().evmContract?.address ?? base().evmContract} />
      <Info label="计价币" value={quote().name} />
      <Info label="计价币 Token Index" value={quote().tokenIndex} />
      <Info label="计价币 Token ID" value={quote().tokenId} />
      <Info label="计价币精度" value={`数量 ${show(quote().szDecimals)} / 最小单位 ${show(quote().weiDecimals)}`} />
      <Info label="最新价" value={`${price(r().last)}（${r().priceSource ?? "—"}）`} />
      <Info label="中间价" value={price(r().midPx)} />
      <Info label="现货参考价" value={price(r().spotPrice)} />
      <Info label="最大供应量" value={token().maxSupply} />
      <Info label="总供应量" value={token().totalSupply ?? r().totalSupply} />
      <Info label="流通供应量" value={token().circulatingSupply ?? r().circulatingSupply} />
      <Info label="24h 本地成交量" value={`${show(r().dayBaseVlm)} ${base().name ?? ""}（${r().volumeComplete ? "完整" : "不完整"}，连续采集 ${Math.floor(Number(r().volumeCoverageSeconds ?? 0) / 60)} 分钟）`} />
      <Info label="24h 交易所成交量" value={r().exchangeDayBaseVlm == null ? null : `${r().exchangeDayBaseVlm} ${base().name ?? ""}`} />
      <Info label="24h 成交额" value={r().dayNtlVlm == null ? null : `${r().dayNtlVlm} ${quote().name ?? ""}`} />
    </View>
  );
}
