// SPDX-License-Identifier: GPL-3.0-only
import { View, type JSX } from "nsh";
import { Text } from "../ui/localized";
import { fmt, price, tone, utc, type HL } from "./hyperliquid-chart";

const dash = (v: unknown): string => {
  if (v === null || v === undefined || v === "") return "--";
  if (typeof v === "object") return JSON.stringify(v);
  return String(v);
};

function Info(props: { label: string; value: unknown; color?: string }) {
  return (
    <View class="flex-row items-start justify-between gap-2">
      <Text class="shrink-0 text-xs text-[#d8d800]">{props.label}</Text>
      <Text raw class={`min-w-0 flex-1 text-right text-xs ${props.color ?? "text-foreground"}`}>{dash(props.value)}</Text>
    </View>
  );
}

function Section(props: { title: string; children: JSX.Element | JSX.Element[] }) {
  return (
    <View class="gap-1 border-b border-[#402020] pb-1">
      <Text class="text-xs text-[#d8d800]">{props.title}</Text>
      {props.children}
    </View>
  );
}

function yesNo(value: unknown): string | null {
  if (value === true) return "是";
  if (value === false) return "否";
  return null;
}

function delistedText(value: unknown): string | null {
  if (value === true) return "已下架";
  if (value === false) return "正常";
  return null;
}

function leverageText(value: unknown): string | null {
  if (value === null || value === undefined || value === "") return null;
  return `${value}x`;
}

function impactText(value: unknown): string | null {
  if (!Array.isArray(value) || value.length === 0) return null;
  return value.map((p) => price(p)).join(" / ");
}

function collateralText(detail: HL): string | null {
  if (detail.collateralName) {
    return detail.collateralToken == null ? String(detail.collateralName) : `${detail.collateralName}（Token Index ${detail.collateralToken}）`;
  }
  if (detail.collateralToken == null || detail.collateralToken === "") return null;
  return `Token Index ${detail.collateralToken}`;
}

function fundingText(quote: HL): string | null {
  if (quote.fundingRaw == null || quote.fundingRaw === "") return null;
  const pct = fmt(quote.funding, 4, "%");
  return pct === "--" ? String(quote.fundingRaw) : `${quote.fundingRaw}（${pct}）`;
}

function MarginTable(props: { table: HL | null | undefined }) {
  const table = () => props.table ?? null;
  const tiers = () => (Array.isArray(table()?.marginTiers) ? table()!.marginTiers as HL[] : []);
  return (
    <View class="gap-1">
      <Info label="保证金等级" value={table()?.description || (table() ? null : "--")} />
      {tiers().map((tier) => (
        <Info
          label="保证金档位"
          value={`仓位下限 ${dash(tier.lowerBound)}，最高 ${dash(tier.maxLeverage)}x`}
        />
      ))}
    </View>
  );
}

function Freshness(props: { detail: () => HL | null }) {
  const d = () => props.detail() ?? {};
  const quality = () => d().infoQuality ?? d().quote?.quality ?? {};
  const stale = () => quality().isStale === true;
  return (
    <View class="flex-row items-center justify-between gap-2">
      <Text class="text-xs text-[#d8d800]">数据更新时间</Text>
      <Text raw class={`text-xs ${stale() ? "text-[#e8b04a]" : "text-[#c8c8c8]"}`}>
        {`${utc(d().infoUpdatedAtMs ?? quality().receivedAtMs, true)} UTC${stale() ? "  数据已过期" : ""}`}
      </Text>
    </View>
  );
}

export function HyperMarketInfo(props: { detail: () => HL | null }) {
  const kind = () => props.detail()?.instrument?.key?.marketType;
  return (
    <View class="gap-2">
      {kind() === "spot" ? <SpotInfo detail={props.detail} /> : kind() === "hip3" ? <Hip3Info detail={props.detail} /> : <PerpInfo detail={props.detail} />}
    </View>
  );
}

function PerpInfo(props: { detail: () => HL | null }) {
  const d = () => props.detail() ?? {};
  const r = () => d().quote ?? {};
  const i = () => d().instrument ?? {};
  const key = () => i().key ?? {};
  return (
    <View class="gap-2">
      <Freshness detail={props.detail} />
      <View class="flex-row gap-4">
        <View class="min-w-0 flex-1 gap-2">
          <Section title="合约基本信息">
            <Info label="市场类型" value="永续合约" />
            <Info label="交易所" value={key().exchange ?? r().exchange ?? "Hyperliquid"} />
            <Info label="DEX" value={key().dex === "" ? "主市场" : key().dex} />
            <Info label="合约代码" value={i().symbol ?? r().symbol} />
            <Info label="合约唯一标识" value={key().id} />
            <Info label="数量精度" value={i().szDecimals ?? r().szDecimals} />
            <Info label="最大杠杆" value={leverageText(i().maxLeverage ?? r().maxLeverage)} />
            <Info label="保证金币种" value={collateralText(d())} />
            <Info label="是否仅支持逐仓" value={yesNo(i().onlyIsolatedLegacy)} />
            <Info label="是否下架" value={delistedText(i().isDelisted ?? r().isDelisted)} />
          </Section>
          <Section title="市场统计">
            <Info label="24H 名义成交额" value={r().dayNtlVlm == null ? null : fmt(r().dayNtlVlm, 2)} />
            <Info label="未平仓量 OI" value={r().openInterest == null ? null : String(r().openInterest)} />
            <Info label="OI 名义价值（计算值）" value={r().oiNotional == null ? null : fmt(r().oiNotional, 2)} />
            <Info label="当前资金费率" value={fundingText(r())} />
            <Info label="溢价" value={fmt(r().premium, 4, "%")} />
            <Info label="影响价格" value={impactText(d().impactPxs)} />
          </Section>
        </View>
        <View class="min-w-0 flex-1 gap-2">
          <Section title="价格信息">
            <Info label="最新成交价" value={price(r().lastTrade)} />
            <Info label="标记价格" value={price(r().markPx)} />
            <Info label="预言机价格" value={price(r().oraclePx)} />
            <Info label="中间价" value={price(d().exchangeMidPx ?? r().midPx)} />
            <Info label="盘口中间价" value={price(d().bookMidPx)} />
            <Info label="24H 涨跌额" value={price(r().change)} color={tone(r().change)} />
            <Info label="24H 涨跌幅" value={fmt(r().changePct, 2, "%")} color={tone(r().changePct)} />
            <Info label="价格偏离" value={price(d().markOracleDiff)} color={tone(d().markOracleDiff)} />
            <Info label="价格偏离率" value={fmt(d().markOracleDiffPct, 4, "%")} color={tone(d().markOracleDiffPct)} />
          </Section>
          <Section title="保证金规则">
            <Info label="最大杠杆" value={leverageText(i().maxLeverage ?? r().maxLeverage)} />
            <MarginTable table={d().marginTable} />
            <Info label="逐仓限制" value={yesNo(i().onlyIsolatedLegacy)} />
          </Section>
        </View>
      </View>
    </View>
  );
}

function Hip3Info(props: { detail: () => HL | null }) {
  const d = () => props.detail() ?? {};
  const r = () => d().quote ?? {};
  const i = () => d().instrument ?? {};
  const key = () => i().key ?? {};
  const dex = () => d().dexInfo ?? {};
  const extra = () => d().dexDetails ?? {};
  const limits = () => extra().perpDexLimits ?? {};
  const coinCap = () => (limits().coinToOiCap ?? []).find((p: HL[]) => p[0] === i().symbol)?.[1];
  return (
    <View class="gap-2">
      <Freshness detail={props.detail} />
      <View class="flex-row gap-4">
        <View class="min-w-0 flex-1 gap-2">
          <Section title="合约基本信息">
            <Info label="市场类型" value="HIP-3 合约" />
            <Info label="交易所" value={key().exchange ?? "Hyperliquid"} />
            <Info label="DEX" value={dex().fullName ? `${dex().dex} · ${dex().fullName}` : (dex().dex ?? key().dex)} />
            <Info label="合约代码" value={i().symbol} />
            <Info label="合约唯一标识" value={key().id} />
            <Info label="数量精度" value={i().szDecimals} />
            <Info label="最大杠杆" value={leverageText(i().maxLeverage)} />
            <Info label="保证金币种" value={collateralText(d())} />
            <Info label="是否仅支持逐仓" value={yesNo(i().onlyIsolatedLegacy)} />
            <Info label="是否下架" value={delistedText(i().isDelisted ?? r().isDelisted)} />
            <Info label="部署者" value={dex().deployer} />
            <Info label="分类" value={r().category} />
          </Section>
          <Section title="市场统计">
            <Info label="24H 名义成交额" value={r().dayNtlVlm == null ? null : fmt(r().dayNtlVlm, 2)} />
            <Info label="未平仓量 OI" value={r().openInterest == null ? null : String(r().openInterest)} />
            <Info label="OI 名义价值（计算值）" value={r().oiNotional == null ? null : fmt(r().oiNotional, 2)} />
            <Info label="当前资金费率" value={r().fundingRaw == null ? null : `${r().fundingRaw}${d().fundingMultiplier == null ? "" : ` × ${d().fundingMultiplier}`}`} />
            <Info label="溢价" value={fmt(r().premium, 4, "%")} />
            <Info label="影响价格" value={impactText(d().impactPxs)} />
          </Section>
        </View>
        <View class="min-w-0 flex-1 gap-2">
          <Section title="价格信息">
            <Info label="最新成交价" value={price(r().lastTrade)} />
            <Info label="标记价格" value={price(r().markPx)} />
            <Info label="预言机价格" value={price(r().oraclePx)} />
            <Info label="中间价" value={price(d().exchangeMidPx ?? r().midPx)} />
            <Info label="盘口中间价" value={price(d().bookMidPx)} />
            <Info label="24H 涨跌额" value={price(r().change)} color={tone(r().change)} />
            <Info label="24H 涨跌幅" value={fmt(r().changePct, 2, "%")} color={tone(r().changePct)} />
            <Info label="价格偏离" value={price(d().markOracleDiff)} color={tone(d().markOracleDiff)} />
            <Info label="价格偏离率" value={fmt(d().markOracleDiffPct, 4, "%")} color={tone(d().markOracleDiffPct)} />
          </Section>
          <Section title="保证金规则">
            <Info label="最大杠杆" value={leverageText(i().maxLeverage)} />
            <MarginTable table={d().marginTable} />
            <Info label="逐仓限制" value={yesNo(i().onlyIsolatedLegacy)} />
            <Info label="保证金模式" value={i().marginMode} />
          </Section>
        </View>
      </View>
      <Section title="DEX 补充">
        <Info label="说明" value={r().description} />
        <Info label="关键词" value={Array.isArray(r().keywords) ? r().keywords.join("、") : null} />
        <Info label="状态" value={r().status} />
        <Info label="增长模式" value={i().raw?.growthMode} />
        <Info label="DEX 净存入" value={extra().perpDexStatus?.totalNetDeposit} />
        <Info label="DEX 持仓上限" value={limits().totalOiCap} />
        <Info label="合约持仓上限" value={coinCap()} />
        <Info label="合约流式持仓上限" value={d().streamingOiCap} />
        <Info label="达到持仓上限" value={Array.isArray(extra().perpsAtOpenInterestCap) ? (extra().perpsAtOpenInterestCap.includes(i().symbol) ? "是" : "否") : null} />
      </Section>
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
      <Info label="基础币精度" value={`数量 ${dash(base().szDecimals)} / 最小单位 ${dash(base().weiDecimals)}`} />
      <Info label="基础币 EVM 合约" value={base().evmContract?.address ?? base().evmContract} />
      <Info label="计价币" value={quote().name} />
      <Info label="计价币 Token Index" value={quote().tokenIndex} />
      <Info label="计价币 Token ID" value={quote().tokenId} />
      <Info label="计价币精度" value={`数量 ${dash(quote().szDecimals)} / 最小单位 ${dash(quote().weiDecimals)}`} />
      <Info label="最新价" value={`${price(r().last)}（${r().priceSource ?? "--"}）`} />
      <Info label="中间价" value={price(r().midPx)} />
      <Info label="现货参考价" value={price(r().spotPrice)} />
      <Info label="最大供应量" value={token().maxSupply} />
      <Info label="总供应量" value={token().totalSupply ?? r().totalSupply} />
      <Info label="流通供应量" value={token().circulatingSupply ?? r().circulatingSupply} />
      <Info label="24h 本地成交量" value={`${dash(r().dayBaseVlm)} ${base().name ?? ""}（${r().volumeComplete ? "完整" : "不完整"}，连续采集 ${Math.floor(Number(r().volumeCoverageSeconds ?? 0) / 60)} 分钟）`} />
      <Info label="24h 交易所成交量" value={r().exchangeDayBaseVlm == null ? null : `${r().exchangeDayBaseVlm} ${base().name ?? ""}`} />
      <Info label="24h 成交额" value={r().dayNtlVlm == null ? null : `${r().dayNtlVlm} ${quote().name ?? ""}`} />
    </View>
  );
}
