// SPDX-License-Identifier: GPL-3.0-only
import { signal, View } from "nsh";
import { Core } from "quantfalcon-native";
import { Text } from "../../ui/localized";
import { currentWorkspace, klineHistoryPeriod, klineSymbol } from "../../store";
import { currentQuoteTitle, quoteView } from "../quote-workbench";
import { klineChartPage } from "../kline-chart-state";

export const contextEnabled = signal(false);

export type MarketContext = {
  page: string;
  symbol: string;
  exchange: string;
  period: string;
  ready: boolean;
};

function pageName() {
  const workspace = currentWorkspace();
  if (workspace === "quotes") return currentQuoteTitle();
  if (workspace === "kline") {
    const page = klineChartPage();
    return page === "分时图" ? "系统分时图" : page === "资讯链" || page === "F10资料" ? page : "系统K线图";
  }
  if (workspace === "trade") return "交易面板";
  if (workspace === "formula") return "公式";
  if (workspace === "tools") return "工具";
  if (workspace === "web") return "网页";
  if (workspace === "news") return "资讯";
  if (workspace === "guide") return "小编导读";
  return workspace;
}

export function readMarketContext(): MarketContext {
  const symbol = klineSymbol().trim();
  let exchange = "";
  if (symbol) {
    try {
      const row = Core.lookupContract(symbol);
      if (row.resolved && row.market && row.market !== "UNKNOWN") exchange = row.market;
    } catch {
      exchange = "";
    }
  }
  const workspace = currentWorkspace();
  const period = workspace === "kline" || workspace === "quotes" ? klineHistoryPeriod() : "";
  const quote = workspace === "quotes" ? quoteView() : null;
  const page = quote ? `${quote.category} / ${quote.page || pageName()}` : pageName();
  const ready = Boolean(page || symbol || exchange || period);
  return { page, symbol, exchange, period, ready };
}

export function contextPrompt(base: string) {
  if (!contextEnabled()) return base;
  const ctx = readMarketContext();
  if (!ctx.ready || (!ctx.symbol && !ctx.page)) return base;
  const lines = [
    "[当前行情上下文]",
    ctx.page ? `页面：${ctx.page}` : "",
    ctx.symbol ? `品种：${ctx.symbol}` : "",
    ctx.exchange ? `交易所：${ctx.exchange}` : "",
    ctx.period ? `周期：${ctx.period}` : "",
  ].filter(Boolean);
  return `${base}\n\n${lines.join("\n")}`;
}

export function FloatingMarketContext() {
  const ctx = readMarketContext();
  return (
    <View class="gap-1 border border-[#1e3a5f] bg-[#17243A] px-2 py-2">
      <View class="flex-row items-center justify-between">
        <Text class="text-[11px] text-[#D6AD55]">当前行情上下文</Text>
        <View
          class={`h-6 items-center justify-center border px-2 ${contextEnabled() ? "border-[#3B82F6] bg-[#16345c]" : "border-[#2b4a73]"}`}
          accessibilityLabel="当前上下文开关"
          onPress={() => contextEnabled.set(!contextEnabled())}
        >
          <Text class="text-[11px] text-[#E5E7EB]">{contextEnabled() ? "已开启" : "已关闭"}</Text>
        </View>
      </View>
      {ctx.ready && (ctx.symbol || ctx.page) ? (
        <View class="gap-0.5">
          {ctx.page ? <Text raw class="text-[11px] text-[#94A3B8]">{`页面：${ctx.page}`}</Text> : null}
          {ctx.symbol ? <Text raw class="text-[11px] text-[#94A3B8]">{`品种：${ctx.symbol}`}</Text> : null}
          {ctx.exchange ? <Text raw class="text-[11px] text-[#94A3B8]">{`交易所：${ctx.exchange}`}</Text> : null}
          {ctx.period ? <Text raw class="text-[11px] text-[#94A3B8]">{`周期：${ctx.period}`}</Text> : null}
        </View>
      ) : (
        <Text class="text-[11px] text-[#94A3B8]">尚未获取当前行情上下文。</Text>
      )}
    </View>
  );
}
