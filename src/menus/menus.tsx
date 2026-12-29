// SPDX-License-Identifier: GPL-3.0-only
import { localSetting } from "../local-settings";
import { tr } from "../i18n";
import brandLogo from "../assets/brand/quantfalcon-mark.png";
import { Application, currentWindow, Tray, Window } from "nsh/desktop";
import { Core } from "quantfalcon-native";
import { openIndicatorManager } from "../pages/indicator-dialogs";
import { openMarketAccess, openSourceStatus, showBottomTab, showQuoteBoard } from "../pages/quote-workbench";
import { setNotice } from "../pages/trade-store";
import type { TopMenuEntry } from "../ui/top-menu";
import { openAlertForm, openRadar } from "./alert-dialogs";
import { openContract } from "./monitor";
import { openAi, openGuide, openNewsPage, openWebPage, restorePage, savePage } from "./pages";
import { openOptions, openPageDialog } from "./personal-dialogs";
import { TRADE_ENTRIES } from "../trade-entries";
import { openDialog, setLanguage } from "./state";
import { LANGUAGES, language } from "../i18n";
import { lockScreen, openDrawingManager, openMessages, openServers, openStatusQuotes, openWeb } from "./system-dialogs";

const line: TopMenuEntry = { label: "", separator: true };
const web = (label: string, url: string, more: Partial<TopMenuEntry> = {}): TopMenuEntry => ({ label, onSelect: () => void openWeb(url), ...more });
const off = (label: string, why: string): TopMenuEntry => ({ label, onSelect: () => setNotice(`${label}：${why}`) });

export const openService = () => void openWeb(localSetting("URL_2"));
export const takeScreenshot = () => void openWeb("ms-screenclip:");

export function toggleFullScreen() {
  const win = Window.get("main") ?? currentWindow();
  win.setMode(win.state()?.mode === "fullScreen" ? "normal" : "fullScreen");
}

/** 收到后台运行: the window goes to the notification area; quotes and alerts go on. */
function runInBackground() {
  const win = Window.get("main") ?? currentWindow();
  const back = () => {
    win.show();
    win.focus();
    Tray.set(null);
  };
  Tray.set({
    icon: brandLogo,
    tooltip: "QuantFalcon",
    menu: [{ label: tr("打开 QuantFalcon"), onSelect: back }, { label: tr("退出"), onSelect: () => Application.quit() }],
    onClick: back,
  });
  win.hide();
}

async function updateCatalog() {
  setNotice("正在读取交易所码表…");
  try {
    setNotice(`交易所码表已重新载入，共 ${await Core.reloadContractCatalog()} 个合约`);
  } catch (error) {
    setNotice(String(error));
  }
}

function clearLogs() {
  Core.clearLogs();
  setNotice("日志已清除");
}

export const helpItems: TopMenuEntry[] = [
  web("软件说明书", localSetting("URL_3")),
  web("功能推荐", localSetting("URL_4")),
  { label: "在线客服", shortcut: "F1", onSelect: openService },
  web("小课堂", localSetting("URL_5")),
  line,
  web("期货公司官网", localSetting("URL_6")),
  line,
  web("下载手机期货软件", localSetting("URL_7")),
  line,
  web("用户满意度调查", localSetting("URL_8"), { isNew: true }),
  {
    label: "截图发帖提问",
    shortcut: "Ctrl+Alt+O",
    onSelect: () => {
      takeScreenshot();
      void openWeb(localSetting("URL_9"));
    },
  },
  line,
  web("金融日历", localSetting("URL_10")),
  line,
  off("升级", "当前版本未启用自动升级"),
  off("恢复以前版本", "当前版本没有可恢复的旧版本"),
  web("升级说明", localSetting("URL_11")),
  line,
  { label: "关于", onSelect: () => openDialog("about") },
];

export const systemItems: TopMenuEntry[] = [
  { label: "QuantFalcon AI", onSelect: () => openAi() },
  { label: "市场雷达", onSelect: () => openRadar() },
  { label: "批量预警", onSelect: () => openAlertForm() },
  { label: "价格预警列表", onSelect: () => openDialog("alertList") },
  { label: "市场雷达列表", onSelect: () => openDialog("radarList") },
  { label: "管理关注报价", onSelect: openStatusQuotes },
  line,
  { label: "指标管理器", onSelect: () => openIndicatorManager() },
  line,
  { label: "软件清理", onSelect: () => openDialog("clean") },
  { label: "画线管理", onSelect: openDrawingManager },
  { label: "更新交易所码表", onSelect: () => void updateCatalog() },
  line,
  { label: "截图", shortcut: "Ctrl+Alt+O", onSelect: takeScreenshot },
  { label: "窗口/全屏状态切换", shortcut: "Ctrl+W", onSelect: toggleFullScreen },
  line,
  { label: "软件锁屏", shortcut: "Ctrl+Alt+K", onSelect: lockScreen },
  { label: "收到后台运行", onSelect: runInBackground },
  line,
  { label: "网络状况报告", onSelect: () => openDialog("network") },
  { label: "CPU状态报告", onSelect: () => openDialog("cpu") },
  { label: "优选行情服务器", onSelect: openServers },
  ...(TRADE_ENTRIES ? [off("账号授权", "属于账户登录，保持关闭")] : []),
  { label: "ping服务器", onSelect: openServers },
  { label: "行情源与QuantFalcon登录", onSelect: openMarketAccess },
  { label: "刷新来源状态", onSelect: openSourceStatus },
  line,
  {
    label: "语言",
    items: () =>
      LANGUAGES.map((item) => ({
        label: item.label,
        checked: language() === item.id,
        onSelect: () => setLanguage(item.id),
      })),
  },
  line,
  { label: "日志管理", items: () => [{ label: "清除日志", onSelect: clearLogs }, off("上传日志", "不向外上传本机日志")] },
  line,
  { label: "会员服务(未登录)", disabled: true },
  { label: "消息中心", onSelect: openMessages },
];

export const personalItems: TopMenuEntry[] = [
  { label: "个性化设置", onSelect: openOptions },
  { label: "备份个性化设置", onSelect: () => openDialog("backup") },
  line,
  { label: "新建页面", onSelect: () => openPageDialog("newPage") },
  { label: "打开页面", onSelect: () => openPageDialog("openPage") },
  { label: "保存页面", shortcut: "Ctrl+S", onSelect: () => savePage() },
  { label: "页面另存为", onSelect: () => openPageDialog("saveAs") },
  { label: "设置起始页", onSelect: () => openPageDialog("startPage") },
  { label: "页面还原", onSelect: restorePage },
  { label: "页面管理", onSelect: () => openPageDialog("managePages") },
];

const page = (label: string): TopMenuEntry => ({ label, onSelect: () => openWebPage(label) });
const desk = (label: string, name = label, text?: string): TopMenuEntry => ({ label, onSelect: () => openNewsPage(name, text) });

export const newsItems: TopMenuEntry[] = [
  { label: "小编导读", onSelect: openGuide },
  page("经济数据日程表"),
  page("分析师日历"),
  desk("24小时实时资讯"),
  line,
  page("持仓龙虎榜"),
  line,
  desk("最新公告信息"),
  { label: "检索历史公告信息", onSelect: () => openDialog("newsHistory") },
  line,
  desk("大商所仓单交易报告"),
  desk("大商所基差交易报告"),
];

const board = (label: string, category: string, name: string, tab?: string, group?: string): TopMenuEntry => ({ label, onSelect: () => showQuoteBoard(category, name, tab, group) });
const domestic = (label: string, tab = label, group = "分类查找") => board(label, "股票", "国内股票", tab, group);

function group(label: string, name = label): TopMenuEntry {
  return {
    label,
    items: () => {
      try {
        return Core.quoteTabItems("股票", "国内股票", name).map((item) => domestic(item.label, item.label, name));
      } catch {
        return [{ label: "本地没有这一分类", disabled: true }];
      }
    },
  };
}

function industries(): TopMenuEntry[] {
  try {
    return Core.quoteTabs("期货", "行业板块").map((tab) => board(tab.label, "期货", "行业板块", tab.label));
  } catch {
    return [{ label: "本地没有行业分类", disabled: true }];
  }
}

const ABROAD: [string, string][] = [
  ["纽约商业期货交易所 NYMEX", "纽约NYMEX"], ["纽约商品期货交易所 COMEX", "纽约COMEX"], ["芝加哥期货交易所 CBOT", "芝加哥CBOT"],
  ["芝加哥商业交易所 CME", "CME"], ["芝加哥期权交易所 CBOE", "芝加哥CBOE"], ["欧洲期货交易所 EUREX", "欧洲EUREX"],
  ["美国洲际交易所 ICE_US", "纽约ICE"], ["欧洲洲际交易所 ICE_EU", "伦敦ICE"], ["伦敦金属交易所 LME", "伦敦LME"],
  ["香港交易所 HKEX", "恒生期指"], ["新加坡交易所 SGX", "新加坡SGX"], ["大阪交易所 OSE", "东京TOCOM"], ["马来西亚交易所 BMD", "马来西亚BMD"],
];

/** The board's own page names can carry spaces or suffixes, so a page is found by what it contains. */
function abroad(): TopMenuEntry[] {
  let names: string[] = [];
  try {
    names = Core.quotePages("外盘").map((item) => item.label);
  } catch {
    // Without the local tables every exchange shows as missing.
  }
  return ABROAD.map(([label, want]) => {
    const name = names.find((item) => item === want) ?? names.find((item) => item.includes(want));
    return name ? board(label, "外盘", name) : { label, disabled: true };
  });
}

const stockTabs = (): string[] => {
  try {
    return Core.quoteTabItems("股票", "国内股票", "分类查找").map((item) => item.label);
  } catch {
    return [];
  }
};

export const boardItems: TopMenuEntry[] = [
  { label: "我的自选", shortcut: "F6", onSelect: () => showBottomTab("自选") },
  {
    label: "股票市场",
    items: () => [
      ...stockTabs().map((name) => domestic(name)),
      line,
      group("指数板块"), group("行业板块"), group("地域板块"), group("概念板块"),
    ],
  },
  { label: "债券市场", items: () => stockTabs().filter((name) => name.includes("债")).map((name) => domestic(name)) },
  {
    label: "国内期货",
    items: () => [
      board("上海期货交易所 SHFE", "期货", "上期所"), board("上海国际能源交易中心 INE", "期货", "上能INE"),
      board("大连商品交易所 DCE", "期货", "大商所"), board("郑州商品交易所 CZCE", "期货", "郑商所"),
      board("广州期货交易所 GFEX", "期货", "广期所"), board("金融期货交易所 CFFEX", "期货", "中金所"),
    ],
  },
  { label: "期货行业分类", items: industries },
  { label: "期权合约", onSelect: () => showQuoteBoard("期权") },
  { label: "外盘期货", items: abroad },
  { label: "Hyperliquid", onSelect: () => showQuoteBoard("Hyperliquid") },
  { label: "商品指数", items: () => [{ label: "QuantFalcon_CCI 中国商品指数 CCI", onSelect: () => openContract(localSetting("VALUE_2")) }] },
  { label: "场外OTC", items: () => [board("外币汇率 FX", "场外OTC", "外汇"), board("伦敦金 LDJ", "场外OTC", "伦敦金"), board("上海黄金交易所", "场外OTC", "上海黄金交易所")] },
  { label: "海外股票市场", items: () => [board("全球股票指数 INDEX", "股票", "全球股票指数"), board("香港股票 GG", "股票", "香港股票"), board("美国股票", "股票", "美国股票")] },
];
