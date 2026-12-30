// SPDX-License-Identifier: GPL-3.0-only
import { View, type JSX } from "nsh";
import { Text } from "../ui/localized";
import { tr } from "../i18n";
import { price, type HL } from "./hyperliquid-chart";
import {
  contractStatus, grouped, isolatedOnly, marginModeText, ratePct, signedPct, signTone,
} from "./hyperliquid-info-format";
import { collateralName, leverage, SectionTitle, type Detail } from "./hyperliquid-info-kit";

const dash = (v: unknown): string => {
  if (v === null || v === undefined || v === "") return "--";
  if (typeof v === "object") return JSON.stringify(v);
  return String(v);
};

function Info(props: { label: string; value: unknown; color?: string }) {
  return (
    <View class="flex-row items-start justify-between gap-2">
      <Text class="shrink-0 text-xs text-[#d8d800]">{props.label}</Text>
      <Text raw class={`min-w-0 flex-1 text-right text-xs ${props.color ?? "text-foreground"}`}>{tr(dash(props.value))}</Text>
    </View>
  );
}

/** One line of the contract tables. */
function Row(props: { label: string; value: unknown; color?: string }) {
  return (
    <View class="flex-row items-center justify-between gap-3 border-b border-[#181818] px-2 py-0.5" style={{ minHeight: 22 }}>
      <Text class="shrink-0 text-xs text-[#909090]">{props.label}</Text>
      <Text raw class={`min-w-0 flex-1 text-right text-xs ${props.color ?? "text-foreground"}`}
        style={{ fontVariant: "tabular-nums" }}>{tr(dash(props.value))}</Text>
    </View>
  );
}

function Column(props: { title: string; children: JSX.Element | JSX.Element[] }) {
  return (
    <View class="flex-1 border-r border-[#262626]" style={{ minWidth: 250 }}>
      <SectionTitle title={props.title} />
      {props.children}
    </View>
  );
}

function yesNo(value: boolean | null): string | null {
  return value === null ? null : value ? "是" : "否";
}

function impactText(value: unknown): string | null {
  if (!Array.isArray(value) || value.length === 0) return null;
  return value.map((p) => price(p)).join(" / ");
}

function collateralText(detail: HL): string | null {
  if (detail.collateralName) {
    return detail.collateralToken == null ? String(detail.collateralName) : tr("{0}（Token Index {1}）").replace("{0}", String(detail.collateralName)).replace("{1}", String(detail.collateralToken));
  }
  if (detail.collateralToken == null || detail.collateralToken === "") return null;
  return `Token Index ${detail.collateralToken}`;
}

export function HyperMarketInfo(props: { detail: Detail }) {
  const kind = () => props.detail()?.instrument?.key?.marketType;
  return (
    <View class="gap-2">
      {kind() === "spot" ? <SpotInfo detail={props.detail} /> : <ContractInfo detail={props.detail} />}
    </View>
  );
}

function ContractInfo(props: { detail: Detail }) {
  const d = () => props.detail() ?? {};
  const r = () => d().quote ?? {};
  const i = () => d().instrument ?? {};
  const key = () => i().key ?? {};
  const hip3 = () => key().marketType === "hip3";
  const dex = () => {
    if (!i().symbol) return null;
    if (!hip3()) return "主市场";
    const info = d().dexInfo ?? {};
    return info.fullName && info.fullName !== info.dex ? `${info.dex} · ${info.fullName}` : info.dex ?? key().dex;
  };
  const currency = () => collateralName(props.detail());
  const amount = (v: unknown) => v == null ? null : currency() === "--" ? grouped(v, 2) : `${grouped(v, 2)} ${currency()}`;
  const funding = () => {
    const raw = r().fundingRaw;
    if (raw == null || raw === "") return null;
    const multiplier = d().fundingMultiplier;
    return `${ratePct(r().funding)} (${raw}${multiplier == null ? "" : ` × ${multiplier}`})`;
  };
  return (
    <View>
      <View class="flex-row flex-wrap">
        <Column title="基本资料">
          <Row label="交易所" value={key().exchange === "hyperliquid" ? "Hyperliquid" : key().exchange} />
          <Row label="市场类型" value={!i().symbol ? null : hip3() ? "HIP-3 合约" : "永续合约"} />
          <Row label="DEX" value={dex()} color="text-[#00c8c8]" />
          <Row label="合约代码" value={i().symbol} color="text-[#00c8c8]" />
          <Row label={hip3() ? "DEX 内序号" : "合约 ID"} value={i().assetIndex} />
          <Row label="合约唯一标识" value={key().id} />
          <Row label="数量精度" value={i().szDecimals} />
          <Row label="最大杠杆" value={leverage(i().maxLeverage)} />
          <Row label="保证金币种" value={collateralText(d())} />
          <Row label="保证金模式" value={marginModeText(i())} />
          <Row label="是否仅支持逐仓" value={yesNo(isolatedOnly(i()))} />
          <Row label="合约状态" value={contractStatus(i())} />
          <If when={hip3()}>
            <Row label="部署者" value={d().dexInfo?.deployer} />
            <Row label="分类" value={r().category} />
          </If>
        </Column>
        <Column title="价格信息">
          <Row label="最新成交价" value={price(r().lastTrade)} />
          <Row label="标记价格" value={price(r().markPx)} />
          <Row label="预言机价格" value={price(r().oraclePx)} />
          <Row label="中间价" value={price(d().exchangeMidPx)} />
          <Row label="盘口中间价" value={price(d().bookMidPx)} />
          <Row label="24H 涨跌额" value={price(r().change)} color={signTone(r().change)} />
          <Row label="24H 涨跌幅" value={signedPct(r().changePct, 2)} color={signTone(r().changePct)} />
          <Row label="价格偏离" value={price(d().markOracleDiff)} color={signTone(d().markOracleDiff)} />
          <Row label="价格偏离率" value={signedPct(d().markOracleDiffPct, 4)} color={signTone(d().markOracleDiffPct)} />
          <Text class="px-2 py-1 text-xs text-[#707070]">24H 涨跌按标记价格与 24 小时前价格计算，价格偏离为标记价格减预言机价格。</Text>
        </Column>
        <Column title="市场统计">
          <Row label="24H 名义成交额" value={amount(r().dayNtlVlm)} />
          <Row label="未平仓量" value={grouped(r().openInterest, Number(i().szDecimals ?? 8))} />
          <Row label="OI 名义价值" value={amount(r().oiNotional)} />
          <Row label="当前资金费率" value={funding()} color={signTone(r().funding)} />
          <Row label="溢价 Premium" value={ratePct(r().premium)} color={signTone(r().premium)} />
          <Row label="冲击价格（买 / 卖）" value={impactText(d().impactPxs)} />
        </Column>
      </View>
      <MarginTiers detail={props.detail} currency={currency()} />
      <If when={hip3()}><DexDetails detail={props.detail} /></If>
    </View>
  );
}

function MarginTiers(props: { detail: Detail; currency: string }) {
  const table = () => props.detail()?.marginTable ?? null;
  const tiers = (): HL[] => Array.isArray(table()?.marginTiers) ? table()!.marginTiers : [];
  const id = () => props.detail()?.instrument?.marginTableId;
  const note = () => id() == null ? "" : `marginTableId ${id()}${table()?.description ? ` · ${table()!.description}` : ""}`;
  return (
    <View accessibilityLabel="Hyperliquid保证金等级">
      <SectionTitle title="保证金等级" note={note()} />
      <View class="flex-row items-center gap-3 border-b border-[#704819] px-2" style={{ height: 22 }}>
        <Text class="w-16 text-xs text-[#00c8c8]">等级</Text>
        <Text raw class="flex-1 text-right text-xs text-[#00c8c8]" style={{ numberOfLines: 1 }}>
          {props.currency === "--" ? tr("仓位名义价值下限") : tr("仓位名义价值下限（{0}）").replace("{0}", props.currency)}
        </Text>
        <Text class="flex-1 text-right text-xs text-[#00c8c8]" style={{ numberOfLines: 1 }}>最大杠杆</Text>
      </View>
      <Each of={tiers()} key="index">
        {(tier, index) => (
          <View class="flex-row items-center gap-3 border-b border-[#181818] px-2" style={{ height: 22 }}>
            <Text raw class="w-16 text-xs text-foreground">{String(index() + 1)}</Text>
            <Text raw class="flex-1 text-right text-xs text-foreground" style={{ fontVariant: "tabular-nums" }}>{grouped(tier().lowerBound, 2)}</Text>
            <Text raw class="flex-1 text-right text-xs text-[#d8d800]" style={{ fontVariant: "tabular-nums" }}>{leverage(tier().maxLeverage)}</Text>
          </View>
        )}
      </Each>
      <If when={tiers().length === 0}><Text raw class="px-2 py-1 text-xs text-[#909090]">--</Text></If>
    </View>
  );
}

function DexDetails(props: { detail: Detail }) {
  const d = () => props.detail() ?? {};
  const r = () => d().quote ?? {};
  const symbol = () => d().instrument?.symbol;
  const extra = () => d().dexDetails ?? {};
  const limits = () => extra().perpDexLimits ?? {};
  const coinCap = () => (limits().coinToOiCap ?? []).find((p: HL[]) => p[0] === symbol())?.[1];
  const atCap = () => Array.isArray(extra().perpsAtOpenInterestCap) ? extra().perpsAtOpenInterestCap.includes(symbol()) : null;
  return (
    <View>
      <SectionTitle title="DEX 补充" />
      <Row label="说明" value={r().description} />
      <Row label="关键词" value={Array.isArray(r().keywords) ? r().keywords.join("、") : null} />
      <Row label="状态" value={r().status} />
      <Row label="增长模式" value={d().instrument?.raw?.growthMode} />
      <Row label="DEX 净存入" value={extra().perpDexStatus?.totalNetDeposit} />
      <Row label="DEX 持仓上限" value={limits().totalOiCap} />
      <Row label="合约持仓上限" value={coinCap()} />
      <Row label="合约流式持仓上限" value={d().streamingOiCap} />
      <Row label="达到持仓上限" value={yesNo(atCap())} />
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
      <Info label="基础币精度" value={tr("数量 {0} / 最小单位 {1}").replace("{0}", dash(base().szDecimals)).replace("{1}", dash(base().weiDecimals))} />
      <Info label="基础币 EVM 合约" value={base().evmContract?.address ?? base().evmContract} />
      <Info label="计价币" value={quote().name} />
      <Info label="计价币 Token Index" value={quote().tokenIndex} />
      <Info label="计价币 Token ID" value={quote().tokenId} />
      <Info label="计价币精度" value={tr("数量 {0} / 最小单位 {1}").replace("{0}", dash(quote().szDecimals)).replace("{1}", dash(quote().weiDecimals))} />
      <Info label="最新价" value={`${price(r().last)} (${tr(String(r().priceSource ?? "--"))})`} />
      <Info label="中间价" value={price(r().midPx)} />
      <Info label="现货参考价" value={price(r().spotPrice)} />
      <Info label="最大供应量" value={token().maxSupply} />
      <Info label="总供应量" value={token().totalSupply ?? r().totalSupply} />
      <Info label="流通供应量" value={token().circulatingSupply ?? r().circulatingSupply} />
      <Info label="24h 本地成交量" value={tr("{0} {1}（{2}，连续采集 {3} 分钟）").replace("{0}", dash(r().dayBaseVlm)).replace("{1}", String(base().name ?? "")).replace("{2}", tr(r().volumeComplete ? "完整" : "不完整")).replace("{3}", String(Math.floor(Number(r().volumeCoverageSeconds ?? 0) / 60)))} />
      <Info label="24h 交易所成交量" value={r().exchangeDayBaseVlm == null ? null : `${r().exchangeDayBaseVlm} ${base().name ?? ""}`} />
      <Info label="24h 成交额" value={r().dayNtlVlm == null ? null : `${r().dayNtlVlm} ${quote().name ?? ""}`} />
    </View>
  );
}
