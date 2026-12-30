// SPDX-License-Identifier: GPL-3.0-only
// Open interest page of a Hyperliquid perpetual contract. History comes from local samples only.
import { signal, View } from "nsh";
import { tr } from "../i18n";
import { Text } from "../ui/localized";
import { price, utc, type HL } from "./hyperliquid-chart";
import { grouped, signedPct, signTone, type HistoryRange } from "./hyperliquid-info-format";
import {
  collateralName, ContractSummary, createHistory, HistoryTable, MetricStrip, PageHeader, RangeTabs, SectionTitle,
  type Detail, type HistoryColumn, type MetricItem,
} from "./hyperliquid-info-kit";

const range = signal<HistoryRange>("1d");

export function HyperOpenInterestPage(props: { symbol: () => string; detail: Detail }) {
  const history = createHistory("oiHistory", props.symbol, range, 5000);
  const quote = (): HL => props.detail()?.quote ?? {};
  const digits = () => Number(props.detail()?.instrument?.szDecimals ?? 5);
  const notionalLabel = () => {
    const name = collateralName(props.detail());
    return name === "--" ? tr("OI 名义价值") : tr("OI 名义价值（{0}）").replace("{0}", name);
  };
  const metrics: MetricItem[] = [
    { label: () => "当前未平仓量", value: () => grouped(quote().openInterest, digits()) },
    { label: notionalLabel, value: () => grouped(quote().oiNotional, 2) },
    { label: () => "市场均价", value: () => price(props.detail()?.avgPx) },
    { label: () => "标记价格", value: () => price(quote().markPx) },
    {
      label: () => "24H 未平仓量变化",
      value: () => {
        const h = history.info();
        if (h?.change24h == null) return "--";
        const amount = grouped(h.change24h, digits());
        return `${amount.startsWith("-") || amount === "0" ? "" : "+"}${amount} (${signedPct(h.change24hPct, 2)})`;
      },
      tone: () => signTone(history.info()?.change24h),
    },
  ];
  const columns: HistoryColumn[] = [
    { title: () => "时间（UTC）", value: (r) => utc(r.time, true) },
    { title: () => "未平仓量", value: (r) => grouped(r.openInterest, digits()) },
    { title: notionalLabel, value: (r) => grouped(r.notional, 2), tone: () => "text-[#00c8c8]" },
    { title: () => "市场均价", value: (r) => price(r.avgPx) },
    {
      title: () => "变化率",
      value: (r) => `${signedPct(r.changePct, 4)}${r.gap && r.changePct != null ? " *" : ""}`,
      tone: (r) => signTone(r.changePct),
    },
  ];
  const seconds = () => String(Math.round(Number(history.info()?.sampleMs ?? 60000) / 1000));
  const note = () => {
    if (history.error()) return history.error();
    const h = history.info();
    if (!h?.firstMs) return "";
    return `${tr("本地采样始于 {0} UTC，此前没有历史数据").replace("{0}", utc(h.firstMs, true))}　${tr("最近采样 {0} UTC").replace("{0}", utc(h.latestMs, true))}`;
  };
  const empty = () => {
    if (history.loading() || history.error()) return "";
    return history.info()?.firstMs
      ? tr("该时间范围内没有本地采样")
      : tr("暂无本地采样。Hyperliquid 不提供历史未平仓量，程序运行期间每 {0} 秒记录一次。").replace("{0}", seconds());
  };
  return (
    <View class="min-h-0 flex-1" accessibilityLabel="Hyperliquid未平仓量页">
      <PageHeader symbol={props.symbol()} page="未平仓量" detail={props.detail} />
      <ContractSummary symbol={props.symbol()} detail={props.detail} />
      <MetricStrip items={metrics} />
      <SectionTitle title="历史未平仓量" note={note()}>
        <RangeTabs value={range()} onChange={(next) => range.set(next)} />
      </SectionTitle>
      <HistoryTable label="Hyperliquid历史未平仓量" columns={columns} rows={history.rows}
        resetKey={`${props.symbol()}|${range()}`} empty={empty()} />
      <View class="shrink-0 border-t border-[#402020] px-2 py-1">
        <Text raw class="text-xs text-[#909090]">
          {`${range() === "1d"
            ? tr("每 {0} 秒采样一次。").replace("{0}", seconds())
            : tr("每小时显示最后一次采样。")} ${tr("市场均价为 24 小时名义成交额除以成交量。24H 变化需要 24 小时前的本地采样。* 表示与上一条采样之间有中断。")}`}
        </Text>
      </View>
    </View>
  );
}
