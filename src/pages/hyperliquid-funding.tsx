// SPDX-License-Identifier: GPL-3.0-only
// Funding rate page of a Hyperliquid perpetual contract.
import { signal, View } from "nsh";
import { tr } from "../i18n";
import { Text } from "../ui/localized";
import { utc, type HL } from "./hyperliquid-chart";
import {
  intervalText, nextSettlement, otherPredictions, ownPrediction, ratePct, signTone, type HistoryRange,
} from "./hyperliquid-info-format";
import {
  ContractSummary, createHistory, HistoryTable, MetricStrip, PageHeader, RangeTabs, SectionTitle,
  type Detail, type HistoryColumn, type MetricItem,
} from "./hyperliquid-info-kit";

const range = signal<HistoryRange>("7d");

const columns: HistoryColumn[] = [
  { title: () => "时间（UTC）", value: (r) => utc(r.time, true) },
  { title: () => "资金费率", value: (r) => ratePct(r.fundingPct), tone: (r) => signTone(r.fundingPct) },
  { title: () => "溢价 Premium", value: (r) => ratePct(r.premiumPct), tone: (r) => signTone(r.premiumPct) },
  { title: () => "结算周期", value: (r) => intervalText(r.intervalHours) },
];

export function HyperFundingPage(props: { symbol: () => string; detail: Detail; now: () => unknown }) {
  const history = createHistory("fundingHistory", props.symbol, range, 5000);
  const quote = (): HL => props.detail()?.quote ?? {};
  const own = () => ownPrediction(props.detail());
  // HIP-3 markets have no prediction, so their interval comes from the settled records.
  const interval = () => own()?.fundingIntervalHours ?? history.rows()[0]?.intervalHours;
  const metrics: MetricItem[] = [
    { label: () => "当前资金费率", value: () => ratePct(quote().funding), tone: () => signTone(quote().funding) },
    { label: () => "预测资金费率", value: () => ratePct(own()?.fundingPct), tone: () => signTone(own()?.fundingPct) },
    { label: () => "溢价 Premium", value: () => ratePct(quote().premium), tone: () => signTone(quote().premium) },
    {
      label: () => "下次结算时间",
      value: () => {
        const time = nextSettlement(own(), props.now());
        return time === null ? "--" : `${utc(time, true).slice(5, 16)} UTC`;
      },
    },
    { label: () => "结算周期", value: () => intervalText(interval()) },
  ];
  const note = () => {
    if (history.error()) return history.error();
    if (history.loading()) return tr("正在加载历史资金费率…");
    const updated = history.info()?.updatedAtMs;
    return updated ? `${tr("历史更新于 {0} UTC").replace("{0}", utc(updated, true))}　${tr("共 {0} 条").replace("{0}", String(history.rows().length))}` : "";
  };
  const others = () => otherPredictions(props.detail())
    .map((p) => `${p.venue} ${ratePct(p.fundingPct)}${p.fundingIntervalHours ? ` / ${tr(intervalText(p.fundingIntervalHours))}` : ""}`)
    .join("　");
  return (
    <View class="min-h-0 flex-1" accessibilityLabel="Hyperliquid资金费率页">
      <PageHeader symbol={props.symbol()} page="资金费率" detail={props.detail} />
      <ContractSummary symbol={props.symbol()} detail={props.detail} />
      <MetricStrip items={metrics} />
      <If when={others() !== ""}>
        <View class="h-6 shrink-0 flex-row items-center gap-3 overflow-hidden border-b border-[#402020] px-2">
          <Text class="shrink-0 text-xs text-[#909090]">其他平台预测</Text>
          <Text raw class="min-w-0 flex-1 text-xs text-[#00c8c8]" style={{ numberOfLines: 1, fontVariant: "tabular-nums" }}>{others()}</Text>
        </View>
      </If>
      <SectionTitle title="历史资金费率" note={note()}>
        <RangeTabs value={range()} onChange={(next) => range.set(next)} />
      </SectionTitle>
      <HistoryTable label="Hyperliquid历史资金费率" columns={columns} rows={history.rows}
        resetKey={`${props.symbol()}|${range()}`} onEnd={history.loadOlder}
        empty={history.loading() ? "" : tr("该时间范围内没有资金费率记录")} />
      <If when={range() === "all" && history.rows().length > 0}>
        <View class="h-6 shrink-0 flex-row items-center border-t border-[#402020] px-2">
          <Text class={`text-xs ${history.info()?.complete || history.loading() ? "text-[#909090]" : "text-[#d8d800]"}`}
            onPress={history.loadOlder}>
            {history.info()?.complete ? "已到最早记录" : history.loading() ? "正在加载更早记录…" : "加载更早记录"}
          </Text>
        </View>
      </If>
    </View>
  );
}
