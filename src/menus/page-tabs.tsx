// SPDX-License-Identifier: GPL-3.0-only
import { localSetting } from "../local-settings";
import { computed, Scroll, View } from "nsh";
import { Text } from "../ui/localized";
import { boardPage, currentQuoteTitle, OWN_LISTS, quotePages, showQuotePage } from "../pages/quote-workbench";
import { pageLabel } from "../pages/board-pages";
import { clockText } from "../pages/clock";
import { quoteNumbers } from "../pages/quote-display";
import { currentWorkspace, liveQuoteNote, liveQuoteTick } from "../store";
import { TRADE_ENTRIES } from "../trade-entries";
import { lookup, openContract } from "./monitor";
import { currentPage, FIXED_PAGES, openNewsPage, openPage } from "./pages";
import { openPageDialog } from "./personal-dialogs";
import { pages, statusQuotes } from "./state";

export function BarTab(props: { label: string; name?: string; selected: boolean; boxed?: boolean; onPress: () => void }) {
  return (
    <View
      class={`h-full shrink-0 justify-center px-1.5 transition-colors duration-100 hover:bg-[#30343b] active:bg-[#454b55] ${
        props.selected ? (props.boxed ? "bg-[#2b2f36]" : "border-b border-[#e8772e]") : ""
      }`}
      accessibilityLabel={props.name ?? props.label}
      onPress={props.onPress}
    >
      <Text style={{ fontSize: 12 }} class={props.selected ? "text-[#e8772e]" : "text-[#b8bcc4]"}>{props.label}</Text>
    </View>
  );
}

/** The bookmark row: the pages of the open category, or the user's own pages under 首页. */
function PageTabs() {
  const category = computed(() => boardPage()?.category ?? "");
  const onQuotes = () => currentWorkspace() === "quotes" && !currentPage();
  return (
    <>
      {category() ? (
        <>
          {quotePages(category()).map((page) => (
            <BarTab label={pageLabel(category(), page)} name={page} selected={boardPage()?.page === page} onPress={() => showQuotePage(category(), page)} />
          ))}
          {category() === "期货" ? <BarTab label="24小时资讯" selected={false} onPress={() => openNewsPage("24小时实时资讯")} /> : null}
        </>
      ) : (
        <>
          {FIXED_PAGES.map((name) => (
            <BarTab
              label={name}
              selected={onQuotes() && (name === "我的合约" ? OWN_LISTS.includes(currentQuoteTitle()) && currentQuoteTitle() !== "期权主力合约" : currentQuoteTitle() === name)}
              onPress={() => openPage(name)}
            />
          ))}
          {pages.get().map((page) => <BarTab label={page.name} selected={currentPage() === page.name} onPress={() => openPage(page.name)} />)}
          <BarTab label="+" selected={false} onPress={() => openPageDialog("newPage")} />
        </>
      )}
    </>
  );
}

function StatusQuote(props: { label: string; symbol: string }) {
  const quote = () => {
    liveQuoteTick();
    const row = lookup(props.symbol);
    return row ? quoteNumbers(row) : null;
  };
  const tone = () => quote()?.last.tone;
  const change = () => {
    const text = quote()?.change.text ?? "";
    return quote()?.change.tone === "up" ? `+${text}` : text;
  };
  return (
    <View class="shrink-0 flex-row active:opacity-60" accessibilityLabel={`关注报价 ${props.label}`} onPress={() => openContract(props.symbol)}>
      <Text class={`text-xs ${tone() === "up" ? "text-up" : tone() === "down" ? "text-down" : "text-[#b8bcc4]"}`}>
        {!quote() || tone() === "missing" ? `${props.label} ----` : `${props.label} ${quote()!.last.text} ${change()}`}
      </Text>
    </View>
  );
}

function LinkState() {
  const connected = () => liveQuoteNote().startsWith("行情已连接");
  const color = () => (connected() ? "bg-[#1fd01f]" : "bg-[#d03030]");
  return (
    <View class="shrink-0 flex-row items-end gap-1" accessibilityLabel={liveQuoteNote()}>
      <View class={`h-2.5 w-3 ${color()}`} />
      <View class="flex-row items-end gap-px">
        {[4, 6, 8, 10].map((height) => <View class={`w-0.5 ${color()}`} style={{ height }} />)}
      </View>
    </View>
  );
}

/** The two rows at the bottom of the main window. */
export function BottomBar() {
  return (
    <View class="shrink-0">
      <View class="h-6 flex-row items-center border-t border-[#33373e] bg-[#23262b] pl-3 pr-2">
        <Scroll horizontal class="h-6 min-w-0 flex-1" scrollbar={false}>
          <View class="h-6 flex-row items-center"><PageTabs /></View>
        </Scroll>
      </View>
      <View class="h-6 flex-row items-center gap-4 border-t border-[#33373e] bg-[#1b1d22] pl-4 pr-2">
        {statusQuotes.get().map((row) => <StatusQuote label={row.label} symbol={row.symbol} />)}
        <Text class="min-w-0 flex-1 truncate text-xs text-[#8a8e96]">{liveQuoteNote().startsWith("行情已连接") ? "" : liveQuoteNote()}</Text>
        {TRADE_ENTRIES ? <Text class="text-xs text-[#b8bcc4]">期货户</Text> : null}
        {TRADE_ENTRIES ? <Text class="text-xs text-[#b8bcc4]">外盘户</Text> : null}
        <LinkState />
        <Text class="shrink-0 text-xs text-[#b8bcc4]" style={{ fontVariant: "tabular-nums" }}>{`${clockText()}${localSetting("STATUS_SUFFIX")}`}</Text>
      </View>
    </View>
  );
}
