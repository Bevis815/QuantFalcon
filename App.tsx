// SPDX-License-Identifier: GPL-3.0-only
import { tr } from "./src/i18n";
import { computed, effect, keymap, mount, signal, View } from "nsh";
import { Text } from "./src/ui/localized";
import {
  DockArea,
  Toolbar,
  ToolbarSeparator,
  type DockAreaLayout,
  type DockAreaRef,
  type DockPanel,
  type DockTab,
} from "nsh/base";
import { Application, displays, isAvailable as desktopAvailable, Menu, Window, currentWindow } from "nsh/desktop";
import { Core } from "quantfalcon-native";
import {
  ALL_PANELS,
  defaultDockLayout,
  PANEL_LABEL,
  panelDefaultSize,
  panelHome,
  panelWindowId,
  parseShellLayout,
  serializeShellLayout,
  type PanelId,
} from "./src/dock-layout";
import { FormulaWorkbench } from "./src/pages/formula-workbench";
import { IndicatorDialogs } from "./src/pages/indicator-dialogs";
import { TickAnalysisDialog } from "./src/pages/tick-analysis";
import { KlineToolbar } from "./src/pages/kline-toolbar";
import { KlineWorkbench, restoreSubPaneHeights } from "./src/pages/kline-workbench";
import { KeyboardWizard, wizardWindowPress } from "./src/pages/keyboard-wizard";
import { klineChartPage } from "./src/pages/kline-chart-state";
import { AlertDialogs } from "./src/menus/alert-dialogs";
import { boardItems, newsItems, personalItems, systemItems, takeScreenshot, toggleFullScreen } from "./src/menus/menus";
import { monitorTick, syncMonitor } from "./src/menus/monitor";
import { BottomBar } from "./src/menus/page-tabs";
import { tickClock } from "./src/pages/clock";
import { TRADE_ENTRIES } from "./src/trade-entries";
import { openPage, openStartPage, savePage } from "./src/menus/pages";
import { PersonalDialogs } from "./src/menus/personal-dialogs";
import { loadMenuState, locked, options, pages } from "./src/menus/state";
import { lockScreen, LockScreen, SystemDialogs } from "./src/menus/system-dialogs";
import { NewsDesk, newsDeskTitle, NewsGuide } from "./src/pages/news-desk";
import { newsReady, NewsWindows } from "./src/pages/news-workbench";
import { currentQuoteTitle, QuoteWorkbench, showBottomTab } from "./src/pages/quote-workbench";
import { WebWorkbench, webPageTitle } from "./src/pages/web-workbench";
import { AiWorkbench } from "./src/pages/ai-workbench";
import { FloatingAIWidget } from "./src/pages/floating-ai/FloatingAIWidget";
import { ToolsWorkbench, showToolsTab } from "./src/pages/tools-workbench";
import { TradeWorkbench } from "./src/pages/trade-workbench";
import { flashNotice, setNotice } from "./src/pages/trade-store";
import {
  currentWorkspace,
  loadLocalHistory,
  restoreWatchlist,
  removeSelectedDrawing,
  setWorkspace,
  klineSelectedDrawingId,
  refreshLiveQuotes,
  liveQuoteTick,
} from "./src/store";
import { Button } from "./src/ui/button";
import { TopMenu, type TopMenuEntry } from "./src/ui/top-menu";
import { StartupScreen } from "./src/pages/startup-screen";
import { applyTray, clearTray, setMainWindow, shell } from "./src/desktop-host";

/** How often the screen takes over the quotes the feed collected. */
const REFRESH_MS = 500;
const dockLayout = signal<DockAreaLayout>(defaultDockLayout());
const detachedPanels = signal<PanelId[]>([]);
const layoutReady = signal(false);
const layoutNote = signal("停靠布局使用默认排列。");
let dockRef: DockAreaRef | undefined;
/** Panels currently mid-close so onOpenChange does not double-redock. */
const closingDetached = new Set<PanelId>();
const quoteNodeName = signal("");
let quoteNodeLookupAt = 0;

/** Name of the 8206 node that accepted the login, as the title bar shows it. */
function loginNodeName(): string {
  const known = quoteNodeName();
  if (known) return known;
  if (Date.now() - quoteNodeLookupAt < 5000) return "";
  quoteNodeLookupAt = Date.now();
  try {
    const address = Core.activeQuoteNode();
    if (!address) return "";
    const hit = Core.pingQuoteNodes(120).find((node) => node.address === address);
    if (hit?.name) quoteNodeName.set(hit.name);
  } catch {
    // Keep the title without a node until the channel reports one.
  }
  return quoteNodeName();
}

/** What the title bar and the status bar call the page on screen. */
function pageTitle(): string {
  const workspace = currentWorkspace();
  if (workspace === "quotes") return currentQuoteTitle();
  if (workspace === "web") return webPageTitle();
  if (workspace === "news") return newsDeskTitle();
  if (workspace === "guide") return "小编导读";
  if (workspace === "ai") return "QuantFalcon AI";
  if (workspace !== "kline") return PANEL_LABEL[workspace] ?? "";
  const page = klineChartPage();
  return page === "分时图" ? "系统分时图" : page === "资讯链" || page === "F10资料" ? page : "系统K线图";
}

function openTools(tab: string) {
  void focusPanel("tools");
  showToolsTab(tab);
}

const tradeDeferred = (name: string) => () => setNotice(`${name}：交易功能本轮暂缓，保持失败关闭。`);

const accountMenuItems: TopMenuEntry[] = [
  { label: "登录交易账户", onSelect: () => void focusPanel("trade") },
  { label: "期货账户", onSelect: () => void focusPanel("trade") },
  { label: "下单大窗口", onSelect: tradeDeferred("下单大窗口") },
  { label: "画线下单", onSelect: tradeDeferred("画线下单") },
  { label: "下单工具条", onSelect: tradeDeferred("下单工具条") },
  { label: "", separator: true },
  { label: "账户区", onSelect: () => void focusPanel("trade") },
  { label: "下单小窗口", onSelect: tradeDeferred("下单小窗口") },
  { label: "热键炒单", onSelect: tradeDeferred("热键炒单") },
  { label: "盘口炒单", onSelect: tradeDeferred("盘口炒单") },
  { label: "止损开仓", onSelect: tradeDeferred("止损开仓") },
  { label: "双向开仓", onSelect: tradeDeferred("双向开仓") },
  { label: "", separator: true },
  { label: "上期所套利下单", onSelect: tradeDeferred("上期所套利下单") },
  { label: "大商所套利下单", onSelect: tradeDeferred("大商所套利下单") },
  { label: "郑商所套利下单", onSelect: tradeDeferred("郑商所套利下单") },
  { label: "广期所套利下单", onSelect: tradeDeferred("广期所套利下单") },
  { label: "组合持仓列表", onSelect: tradeDeferred("组合持仓列表") },
  { label: "", separator: true },
  { label: "交易记录", onSelect: tradeDeferred("交易记录") },
  { label: "账户交易分析报告", onSelect: tradeDeferred("账户交易分析报告") },
  { label: "中国期货市场监控中心账单查询", onSelect: () => setNotice("监控中心账单查询未接入。") },
  { label: "账单查询及密码修改", onSelect: tradeDeferred("账单查询及密码修改") },
  { label: "期货公司通知", onSelect: () => setNotice("期货公司通知未接入。") },
  { label: "资金划转", onSelect: tradeDeferred("资金划转") },
  { label: "货币兑换", onSelect: tradeDeferred("货币兑换") },
  { label: "账户出入金", onSelect: tradeDeferred("账户出入金") },
  { label: "设置默认登录账户", onSelect: tradeDeferred("设置默认登录账户") },
  { label: "监控运行日志", onSelect: () => openTools("系统工具") },
  { label: "", separator: true },
  { label: "退出", onSelect: () => setNotice("请使用窗口关闭按钮退出。") },
];

function renderPanel(panel: DockPanel) {
  if (panel.id === "web") return <WebWorkbench />;
  if (panel.id === "news") return <NewsDesk />;
  if (panel.id === "guide") return <NewsGuide />;
  if (panel.id === "ai") return <AiWorkbench />;
  if (panel.id === "quotes") return <QuoteWorkbench />;
  if (panel.id === "kline") return <KlineWorkbench />;
  if (panel.id === "formula") return <FormulaWorkbench />;
  if (panel.id === "tools") return <ToolsWorkbench />;
  return <TradeWorkbench />;
}

function renderTab(tab: DockTab) {
  return (
    <Text class="px-2 text-sm text-foreground">{PANEL_LABEL[tab.panel] ?? tab.panel}</Text>
  );
}

function isDetached(panel: PanelId): boolean {
  return detachedPanels().includes(panel);
}

async function persistLayout(layout: DockAreaLayout, announce = true) {
  try {
    await Core.saveDockLayout(serializeShellLayout(layout, detachedPanels()));
    if (announce) layoutNote.set("停靠布局已保存。");
  } catch (error) {
    layoutNote.set(String(error));
  }
}

async function saveCurrentLayout(announce = true) {
  if (!dockRef || !layoutReady()) return;
  try {
    const layout = await dockRef.layout();
    dockLayout.set(layout);
    await persistLayout(layout, announce);
  } catch (error) {
    layoutNote.set(String(error));
  }
}

function panelWindowSize(panel: PanelId): { width: number; height: number } {
  if (panel === "quotes") return { width: 820, height: 720 };
  if (panel === "trade" || panel === "tools") return { width: 720, height: 420 };
  return { width: 960, height: 680 };
}

function openDetachedWindow(
  panel: PanelId,
  options?: { screenPoint?: { x: number; y: number } | null },
) {
  const id = panelWindowId(panel);
  const existing = Window.get(id);
  if (existing) {
    existing.focus();
    return;
  }

  const title = PANEL_LABEL[panel] ?? panel;
  const defaultSize = panelWindowSize(panel);
  const defaultPosition = options?.screenPoint ?? undefined;

  Window.open(
    () => (
      <Window
        id={id}
        title={tr(title)}
        defaultSize={defaultSize}
        defaultPosition={defaultPosition}
        restoreBounds={!defaultPosition}
        onOpenChange={(event) => {
          if (event.open) return;
          if (closingDetached.has(panel)) {
            closingDetached.delete(panel);
            return;
          }
          void redockPanel(panel, false);
        }}
      >
        <View class="min-h-0 flex-1 bg-background">
          <View class="flex-row items-center gap-2 border-b border-border bg-card px-3 py-1">
            <Text class="flex-1 text-sm text-foreground">{title}</Text>
            <Button
              label="收回停靠"
              size="sm"
              variant="secondary"
              onPress={() => void redockPanel(panel, true)}
            />
          </View>
          <View class="min-h-0 flex-1">{renderPanel({ id: panel })}</View>
        </View>
      </Window>
    ),
    {
      id,
      title,
      defaultSize,
      defaultPosition,
      restoreBounds: !defaultPosition,
    },
  );
}

async function detachPanel(
  panel: PanelId,
  options?: { screenPoint?: { x: number; y: number } | null },
) {
  setWorkspace(panel);
  if (isDetached(panel)) {
    openDetachedWindow(panel, options);
    layoutNote.set(`${PANEL_LABEL[panel]} 已在独立窗口。`);
    return;
  }
  if (!layoutReady()) return;

  detachedPanels.set([...detachedPanels(), panel]);
  // NSH: onPanelDropOutside leaves the dock layout unchanged until the app
  // removes the panel after opening the new window.
  dockRef?.removePanel(panel);
  openDetachedWindow(panel, options);
  layoutNote.set(`已拖出 ${PANEL_LABEL[panel]}。`);
  await saveCurrentLayout(false);
}

async function redockPanel(panel: PanelId, closeWindow: boolean) {
  if (!isDetached(panel)) {
    if (closeWindow) Window.get(panelWindowId(panel))?.close();
    return;
  }

  detachedPanels.set(detachedPanels().filter((id) => id !== panel));

  if (closeWindow) {
    closingDetached.add(panel);
    Window.get(panelWindowId(panel))?.close();
  }

  if (dockRef) {
    const group = await dockRef.groupOf(panel);
    if (group == null) {
      dockRef.addPanel(panel, panelHome(panel), panelDefaultSize(panel));
    }
    dockRef.selectPanel(panel);
    if (panel === "quotes") dockRef.setDockOpen("left", true);
    if (panel === "trade" || panel === "tools") dockRef.setDockOpen("bottom", true);
  }

  setWorkspace(panel);
  layoutNote.set(`已收回 ${PANEL_LABEL[panel]}。`);
  await saveCurrentLayout(false);
}

function closeAllDetachedWindows() {
  for (const panel of detachedPanels()) {
    closingDetached.add(panel);
    Window.get(panelWindowId(panel))?.close();
  }
}

async function restoreLayout() {
  try {
    const raw = await Core.loadDockLayout();
    const parsed = parseShellLayout(raw);
    if (parsed) {
      dockLayout.set(parsed.dock);
      detachedPanels.set(parsed.detached);
      layoutNote.set(
        parsed.detached.length > 0
          ? `已恢复停靠布局，并打开 ${parsed.detached.length} 个独立窗口。`
          : "已恢复上次停靠布局。",
      );
    } else if (raw) {
      layoutNote.set("已保存的停靠布局无效，已使用默认排列。");
    }
  } catch (error) {
    layoutNote.set(String(error));
  } finally {
    layoutReady.set(true);
  }

  for (const panel of detachedPanels()) {
    openDetachedWindow(panel);
  }
  await saveCurrentLayout(false);
}

async function resetLayout() {
  try {
    closeAllDetachedWindows();
    detachedPanels.set([]);
    await Core.clearDockLayout();
    dockLayout.set(defaultDockLayout());
    setWorkspace("quotes");
    layoutNote.set("停靠布局已恢复默认。");
  } catch (error) {
    layoutNote.set(String(error));
  }
}

async function focusPanel(panel: PanelId) {
  setWorkspace(panel);
  if (isDetached(panel)) {
    openDetachedWindow(panel);
    return;
  }
  if (!dockRef) return;
  const group = await dockRef.groupOf(panel);
  if (group == null) {
    dockRef.addPanel(panel, panelHome(panel), panelDefaultSize(panel));
  }
  dockRef.selectPanel(panel);
  if (panel === "quotes") dockRef.setDockOpen("left", true);
  if (panel === "trade" || panel === "tools") dockRef.setDockOpen("bottom", true);
  await saveCurrentLayout();
}

/** Extra K-line surface that does not leave the dock (not a detach). */
function openKlineCopyWindow() {
  Window.open(
    () => (
      <Window id="kline-copy" title={tr("K线（副本）")} defaultSize={{ width: 960, height: 680 }} restoreBounds>
        <KlineWorkbench />
      </Window>
    ),
    { id: "kline-copy", title: "K线（副本）", restoreBounds: true },
  );
}

function App() {
  // Chart workspace stays on the live quote path.
  const win = currentWindow();
  const title = computed(() => {
    liveQuoteTick();
    const node = loginNodeName();
    return `QuantFalcon      ${node ? `${tr(node)}      ` : ""}${tr(pageTitle())}`;
  });
  effect(() => win.set({ title: title() }));

  effect(() => {
    const menuState = loadMenuState().then(syncMonitor);
    // A chart as start page needs the contract table.
    void Promise.all([menuState, restoreWatchlist()]).then(openStartPage);
    void restoreSubPaneHeights();
    void restoreLayout();
    setTimeout(refreshLiveQuotes, 0);
    if (Core.quantfalconMarketAutostartAllowed()) void newsReady();
  });

  effect(() => {
    tickClock();
    const timer = setInterval(() => {
      refreshLiveQuotes();
      monitorTick();
      tickClock();
    }, REFRESH_MS);
    return () => clearInterval(timer);
  });

  const unlocked = (run: () => void) => () => {
    if (!locked()) run();
  };
  keymap.bind({
    "ctrl+s": unlocked(savePage),
    "ctrl+w": unlocked(toggleFullScreen),
    "ctrl+alt+o": unlocked(takeScreenshot),
    "ctrl+alt+k": unlocked(lockScreen),
    f6: unlocked(() => showBottomTab("自选")),
    "ctrl+1": unlocked(() => void focusPanel("quotes")),
    "ctrl+2": unlocked(() => void focusPanel("kline")),
    ...(TRADE_ENTRIES ? { "ctrl+3": unlocked(() => void focusPanel("trade")) } : {}),
    "ctrl+4": unlocked(() => void focusPanel("formula")),
    "ctrl+5": unlocked(() => void focusPanel("tools")),
  });
  keymap.bind("delete", unlocked(() => {
    if (options.get().deleteDrawing && currentWorkspace() === "kline" && klineSelectedDrawingId() != null) void removeSelectedDrawing();
  }), { when: "notEditing" });
  effect(() => {
    const undo = pages.get().filter((page) => page.shortcut).map((page) => keymap.bind(page.shortcut.toLowerCase(), unlocked(() => openPage(page.name))));
    return () => undo.forEach((remove) => remove());
  });

  Menu.setApplicationMenu([]);

  return (
    <View class="relative min-h-0 flex-1 bg-background" onTouchStartCapture={(event) => wizardWindowPress(event)}>
      {locked() ? <LockScreen /> : <Shell />}
      <KeyboardWizard />
      {flashNotice() && !locked() ? (
        <View class="absolute inset-x-0 bottom-8 items-center pointer-events-none">
          <Text class="border border-[#704819] bg-[#23262a] px-4 py-2 text-[13px] text-[#f0f0f0]" accessibilityLabel="提示">{flashNotice()}</Text>
        </View>
      ) : null}
      <IndicatorDialogs />
      <TickAnalysisDialog />
      <NewsWindows />
      <AlertDialogs />
      <SystemDialogs />
      <PersonalDialogs />
    </View>
  );
}

function windowMenu() {
  const detached = detachedPanels();
  return [
    { label: "新开K线副本", onSelect: openKlineCopyWindow },
    ...ALL_PANELS.filter((panel) => panel !== "trade" || TRADE_ENTRIES).map((panel) => ({
      label: `${detached.includes(panel) ? "收回" : "拖出"}${PANEL_LABEL[panel]}`,
      onSelect: () => void (detached.includes(panel) ? redockPanel(panel, true) : detachPanel(panel)),
    })),
    { type: "separator" as const },
    { label: "恢复默认布局", onSelect: () => void resetLayout() },
  ];
}

function Shell() {
  return (
    <View class="min-h-0 flex-1">
      <Toolbar
        accessibilityLabel="主工具栏"
        onContextMenu={(event) => void Menu.popup(windowMenu().map((item) => ("label" in item ? { ...item, label: tr(item.label) } : item)), event.pagePosition)}
        class="h-8 flex-row items-center gap-0 border-b border-[#1a1c1f] bg-[#23262a] pl-[4px] pr-[8px]"
      >
        <KlineToolbar
          onQuotes={() => void focusPanel("quotes")}
          onChart={() => {
            void focusPanel("kline");
            void loadLocalHistory();
          }}
          menus={
            <>
              <TopMenu label="板块" items={boardItems} />
              {TRADE_ENTRIES ? <TopMenu label="账户" items={accountMenuItems} /> : null}
              <TopMenu label="资讯" items={newsItems} />
              <TopMenu label="个性化" items={personalItems} />
              <TopMenu label="系统工具" items={systemItems} />
            </>
          }
        />
      </Toolbar>
      <View class="relative min-h-0 flex-1 bg-background">
        {detachedPanels().includes(currentWorkspace() as PanelId) ? (
          <View class="flex-1 items-center justify-center">
            <Text class="text-sm text-muted-foreground">{`${PANEL_LABEL[currentWorkspace()] ?? ""} 已在独立窗口。`}</Text>
          </View>
        ) : (
          renderPanel({ id: currentWorkspace() })
        )}
        <FloatingAIWidget />
      </View>
      <BottomBar />
    </View>
  );
}

export function Root(props: { showStartup?: boolean }) {
  const showStartup = props.showStartup ?? Core.startupScreenEnabled();
  const mainOpen = signal(!showStartup);
  const splashOpen = signal(showStartup);

  effect(() => {
    applyTray();
    return clearTray;
  });

  if (showStartup) {
    void loadMenuState().catch(() => {});
  }

  const display = displays().find((d) => d.primary) ?? displays()[0];
  let width = 960;
  if (display) {
    const available = display.visibleBounds.size;
    width = Math.max(480, Math.min(width, available.width - 40, (available.height - 40 - 127) * 1024 / 431));
  }
  const splashSize = { width: Math.round(width), height: Math.round(width * 431 / 1024) + 127 };

  const finish = (note?: string) => {
    if (mainOpen()) return;
    if (note) setNotice(note);
    mainOpen.set(true);
    if (!desktopAvailable) splashOpen.set(false);
    // Keep the splash until the main window exists so closing it cannot quit the app.
    setTimeout(() => {
      if (Window.get("main") || !desktopAvailable) splashOpen.set(false);
    }, 1500);
  };

  return (
    <>
      {mainOpen() ? (
        <Window
          id="main"
          title="QuantFalcon      期货行业分类"
          defaultSize={{ width: 1280, height: 900 }}
          closeOnPress={false}
          onClosePress={() => shell.hideMainWindow()}
          ref={(node) => setMainWindow(node)}
          onOpenChange={(event) => {
            if (event.open && splashOpen()) {
              splashOpen.set(false);
              Window.get("main")?.focus();
            }
          }}
        >
          <App />
        </Window>
      ) : null}
      {splashOpen() ? (
        <Window
          id="startup"
          title="QuantFalcon"
          defaultSize={splashSize}
          defaultPosition="center"
          restoreBounds={false}
          frame="none"
          resizable={false}
          maximizable={false}
          onOpenChange={(event) => {
            if (!event.open && !mainOpen()) Application.quit();
          }}
        >
          <StartupScreen onFinish={finish} />
        </Window>
      ) : null}
    </>
  );
}

mount(() => <Root />);
