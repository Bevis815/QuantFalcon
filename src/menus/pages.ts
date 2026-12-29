// SPDX-License-Identifier: GPL-3.0-only
import { signal } from "nsh";
import { klineChartPage } from "../pages/kline-chart-state";
import { newsDeskName, showNewsDesk } from "../pages/news-desk";
import { quoteView, restoreQuoteView, showBottomTab, showQuoteBoard } from "../pages/quote-workbench";
import { setNotice } from "../pages/trade-store";
import { showWebPage, webPageTitle } from "../pages/web-workbench";
import { currentWorkspace, klineHistoryPeriod, klineSymbol, loadLocalHistory, setHistoryPeriod, setWorkspace, type Workspace } from "../store";
import { TRADE_ENTRIES } from "../trade-entries";
import { openDialog, pages, startPage, type PageView } from "./state";
import { openFloatingAi } from "../pages/floating-ai/FloatingAIWidget";

export const FIXED_PAGES = ["我的合约", "期权主力合约"];
/** The saved page on screen; 保存页面 writes to it. */
export const currentPage = signal("");

export function currentView(): PageView {
  const workspace = currentWorkspace();
  const page = workspace === "web" ? webPageTitle() : workspace === "news" ? newsDeskName() : quoteView().page;
  return { workspace, ...quoteView(), page, symbol: klineSymbol(), period: klineHistoryPeriod(), chartPage: klineChartPage() };
}

export function openWebPage(name: string) {
  showWebPage(name);
  setWorkspace("web");
}

export function openNewsPage(name: string, text?: string) {
  showNewsDesk(name, text);
  setWorkspace("news");
}

export function openGuide() {
  showNewsDesk("24小时实时资讯");
  setWorkspace("guide");
}

export function openAi() {
  openFloatingAi();
}

export function applyView(view: PageView) {
  if (view.workspace === "web") return openWebPage(view.page);
  if (view.workspace === "news") return openNewsPage(view.page);
  if (view.workspace === "guide") return openGuide();
  if (view.workspace === "ai") return openAi();
  if (view.workspace === "quotes") return restoreQuoteView(view);
  if (view.workspace !== "kline") return setWorkspace((view.workspace === "trade" && !TRADE_ENTRIES ? "quotes" : view.workspace) as Workspace);
  klineChartPage.set((view.chartPage === "账户" ? "K线图" : view.chartPage) as Parameters<typeof klineChartPage.set>[0]);
  setHistoryPeriod(view.period);
  setWorkspace("kline");
  void loadLocalHistory(view.symbol);
}

export function openPage(name: string) {
  currentPage.set("");
  if (name === "我的合约") return showBottomTab("自选");
  if (name === "期权主力合约") return showBottomTab(name);
  const page = pages.get().find((item) => item.name === name);
  if (!page) return setNotice(`没有找到页面 ${name}`);
  applyView(page.view);
  currentPage.set(name);
}

/** What is wrong with a page name, or "" when it can be used. */
export function pageNameError(name: string, own = ""): string {
  if (!name.trim()) return "请输入页面名称";
  if (name.length > 20) return "页面名称最多 20 个字";
  if (FIXED_PAGES.includes(name) || (name !== own && pages.get().some((item) => item.name === name))) return "已有同名页面";
  return "";
}

export function addPage(name: string, view: PageView) {
  pages.set([...pages.get(), { name, shortcut: "", view }]);
  currentPage.set(name);
}

/** 保存页面: writes to the open saved page, else asks for a name. */
export function savePage() {
  const name = currentPage();
  if (!pages.get().some((item) => item.name === name)) return openDialog("saveAs");
  pages.set(pages.get().map((item) => (item.name === name ? { ...item, view: currentView() } : item)));
  setNotice(`页面 ${name} 已保存`);
}

export function restorePage() {
  const page = pages.get().find((item) => item.name === currentPage());
  if (page) applyView(page.view);
  else showQuoteBoard("期货", "行业板块");
  setNotice(page ? `页面 ${page.name} 已还原` : "已还原到期货行业分类");
}

export function openStartPage() {
  if (startPage.get()) openPage(startPage.get());
}
