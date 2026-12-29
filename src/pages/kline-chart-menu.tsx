// SPDX-License-Identifier: GPL-3.0-only
import { untracked, View } from "nsh";
import { Text } from "../ui/localized";
import { ContextMenu, MenuItem, MenuSeparator, Submenu } from "nsh/base";
import { Core } from "quantfalcon-native";
import {
  klineHistoryPeriod,
  klineSymbol,
  loadLocalHistory,
  removeSelectedDrawing,
  selectDrawing,
  setDrawTool,
  setHistoryPeriod,
  showRecentBars,
  showRecentDays,
  toggleRangeSelect,
} from "../store";
import { openAlertForm } from "../menus/alert-dialogs";
import { lockedDrawings } from "../menus/state";
import { copyDrawing } from "./kline-drawings";
import { setNotice } from "./trade-store";
import {
  addKlineSubPane,
  klineChartPage,
  klineChartToolsOpen,
  klineDrawPropsId,
  klineEnlargeMain,
  klineHideDrawings,
  klineHideMainIndicators,
  klineHoverDrawingId,
  klineIncludeOverlayInScale,
  klineLogCoord,
  klineQuotePanelOpen,
  klineReverseCoord,
  klineShowDaySplit,
  klineShowLimitLines,
  klineShowOvernightBox,
  klineShowOvernightGap,
  klineShowSwingPrices,
  klineShowUnfilledGap,
  klineShowWarningLines,
  klineShowXAxis,
  klineShowXGrid,
  klineShowYAxis,
  klineShowYearLine,
  klineShowYGrid,
  klineSubPanes,
  klineVerticalScale,
  removeKlineSubPane,
  showKlineWarningList,
  toggleFlag,
} from "./kline-chart-state";
import {
  indicatorOverlayOpen,
  openCommonIndex,
  openIndicatorManager,
  openIndicatorParams,
} from "./indicator-dialogs";
import { commonFormulasOf, userCategories, klineStudyTarget, klineStudyTargetPinned, pinStudyTarget, replaceChartStudy } from "./kline-studies";

const periods: { label: string; period: string; key: string; splitBefore?: boolean }[] = [
  { label: "Tick", period: "Tick", key: "0 Enter" },
  { label: "1分钟", period: "1分钟", key: "1 Enter" },
  { label: "3分钟", period: "3分钟", key: "2 Enter" },
  { label: "5分钟", period: "5分钟", key: "3 Enter" },
  { label: "10分钟", period: "10分钟", key: "4 Enter" },
  { label: "15分钟", period: "15分钟", key: "5 Enter" },
  { label: "30分钟", period: "30分钟", key: "6 Enter" },
  { label: "1小时", period: "60分钟", key: "7 Enter" },
  { label: "2小时", period: "2小时", key: "" },
  { label: "3小时", period: "3小时", key: "8 Enter" },
  { label: "4小时", period: "4小时", key: "" },
  { label: "1天", period: "日线", key: "9 Enter" },
  { label: "1周", period: "周线", key: "13 Enter" },
  { label: "1月", period: "月线", key: "14 Enter" },
  { label: "1季", period: "", key: "15 Enter", splitBefore: true },
  { label: "1年", period: "", key: "16 Enter" },
  { label: "5秒", period: "5秒", key: "", splitBefore: true },
  { label: "10秒", period: "10秒", key: "" },
  { label: "15秒", period: "15秒", key: "17 Enter" },
  { label: "30秒", period: "30秒", key: "18 Enter" },
  { label: "自定义分析周期", period: "", key: "" },
];
const shapeStudies = [
  { label: "K线图", name: "K线图" },
  { label: "竹线", name: "竹线" },
  { label: "宝塔线", name: "宝塔线" },
  { label: "收盘线", name: "收盘线" },
];

function itemClass() {
  return "px-3 py-1 hover:bg-[#b8cfe4] active:bg-[#9dbcd8]";
}

/** Name on the left, shortcut or submenu arrow in a column on the right. */
function Row(props: { label: string; shortcut?: string; sub?: boolean; isNew?: boolean }) {
  return (
    <View class="min-w-44 flex-1 flex-row items-center">
      <Text class="text-sm text-black">{props.label}</Text>
      {props.isNew ? <NewBadge /> : null}
      <View class="min-w-6 flex-1" />
      {props.shortcut ? <Text class="text-xs text-[#505050]">{props.shortcut}</Text> : null}
      {props.sub ? <Text class="text-[10px] text-black">▶</Text> : null}
    </View>
  );
}

function NewBadge() {
  return <Text class="ml-1 rounded-[2px] bg-[#d04040] px-1 text-[10px] leading-[14px] text-white">NEW</Text>;
}

function openPeriod(period: string) {
  setHistoryPeriod(period);
  klineChartPage.set(period === "分时" ? "分时图" : "K线图");
  void loadLocalHistory();
}

async function addCurrentToWatch() {
  const symbol = klineSymbol();
  if (!symbol) {
    setNotice("尚未选择合约。");
    return;
  }
  try {
    await Core.addWatch(symbol);
    setNotice(`已加入自选 ${symbol}`);
  } catch (error) {
    setNotice(String(error));
  }
}

function StudyItems(props: { category: string; pane: "main" | number; skip?: string[] }) {
  const skip = new Set(props.skip ?? []);
  const entries = commonFormulasOf(props.category).filter((entry) => !skip.has(entry.name) && !skip.has(entry.file.replace(/\.XTRD$/i, "")));
  if (entries.length === 0) {
    return (
      <MenuItem class={itemClass()} disabled>
        <Text class="text-sm text-[#808080]">本地无此类公式</Text>
      </MenuItem>
    );
  }
  return (
    <>
      {entries.map((entry) => (
        <MenuItem
          class={itemClass()}
          onSelect={() => {
            const pane = klineStudyTargetPinned()
              ? klineStudyTarget()
              : entry.property === 1
                ? "main"
                : props.pane === "main"
                  ? 0
                  : props.pane;
            void replaceChartStudy(entry.name, pane);
          }}
        >
          <Text class="text-sm text-black">{entry.encrypted ? `${entry.name} [加密]` : entry.name}</Text>
        </MenuItem>
      ))}
    </>
  );
}

function openCustomStudy(category: string, pane: "main" | number) {
  pinStudyTarget(pane);
  openIndicatorManager();
  setNotice(`请在指标管理器中选择「${category}」。`);
}

function CategoryMenu(props: { label: string; category: string; pane: "main" | number; custom?: string; extra?: { label: string; name: string }[]; skip?: string[] }) {
  return (
    <Submenu
      trigger={
        <MenuItem class={itemClass()}>
          <Row label={props.label} sub />
        </MenuItem>
      }
    >
      {props.custom ? (
        <MenuItem class={itemClass()} onSelect={() => openCustomStudy(props.category, props.pane)}>
          <Text class="text-sm text-black">{props.custom}</Text>
        </MenuItem>
      ) : null}
      {(props.extra ?? []).map((item) => (
        <MenuItem class={itemClass()} onSelect={() => void replaceChartStudy(item.name, props.pane)}>
          <Text class="text-sm text-black">{item.label}</Text>
        </MenuItem>
      ))}
      <MenuItem class={itemClass()} onSelect={() => openCommonIndex(props.category)}>
        <Text class="text-sm text-black">{">>>"}</Text>
      </MenuItem>
      <MenuSeparator />
      <StudyItems
        category={props.category}
        pane={props.pane}
        skip={[...(props.extra ?? []).map((item) => item.name), ...(props.skip ?? [])]}
      />
    </Submenu>
  );
}

function DrawingMenu(props: { id: number }) {
  const { id } = props;
  const isLocked = lockedDrawings.get().includes(id);
  return (
    <>
      <MenuItem class={itemClass()} onSelect={() => klineDrawPropsId.set(id)}>
        <Row label="画线属性" />
      </MenuItem>
      <MenuItem
        class={itemClass()}
        onSelect={() => lockedDrawings.set(isLocked ? lockedDrawings.get().filter((item) => item !== id) : [...lockedDrawings.get(), id])}
      >
        <Row label={isLocked ? "解锁画线" : "锁定画线"} />
      </MenuItem>
      <MenuItem class={itemClass()} onSelect={() => copyDrawing(id)}>
        <Row label="复制画线" />
      </MenuItem>
      <MenuSeparator class="my-1 h-px bg-[#a8a8a8]" />
      <MenuItem class={itemClass()} onSelect={() => void removeSelectedDrawing()}>
        <Row label="删除画线" shortcut="Delete" />
      </MenuItem>
    </>
  );
}

/** Right-clicking a drawing opens its own menu, anywhere else the chart's. */
function ChartMenuItems() {
  // Read once: the pointer leaves the drawing as it moves onto the menu.
  const id = untracked(() => klineHoverDrawingId());
  return id == null ? <ChartItems /> : <DrawingMenu id={id} />;
}

export function KlineChartMenu(props: { children: any }) {
  return (
    <ContextMenu
      class="h-full w-full min-h-0 min-w-0"
      trigger={props.children}
      popupClass="min-w-52 border border-[#808080] bg-[#d4d4d4] py-1"
      onOpenChange={(event) => {
        if (event.open) selectDrawing(untracked(() => klineHoverDrawingId()));
      }}
    >
      <ChartMenuItems />
    </ContextMenu>
  );
}

function ChartItems() {
  return (
    <>
      <MenuItem class={itemClass()} onSelect={() => void addCurrentToWatch()}>
        <Row label="加入自选" shortcut="Alt+S" />
      </MenuItem>
      <MenuItem class={itemClass()} onSelect={() => openAlertForm(undefined, klineSymbol())}>
        <Text class="text-sm text-black">价格预警</Text>
      </MenuItem>
      {klineHistoryPeriod() === "Tick" ? null : (
        <MenuItem class={itemClass()} onSelect={() => setNotice("交易复盘未接入。")}>
          <Text class="text-sm text-black">交易复盘</Text>
        </MenuItem>
      )}
      <MenuItem class={itemClass()} onSelect={() => setNotice("选择合约请用键盘输入代码，或用工具栏上翻、下翻合约。")}>
        <Text class="text-sm text-black">选择合约</Text>
      </MenuItem>
      {klineHistoryPeriod() === "Tick" ? null : (
      <Submenu
        trigger={
          <MenuItem class={itemClass()}>
            <Row label="分析周期" sub />
          </MenuItem>
        }
      >
        {periods.map((item) => (
          <>
            {item.splitBefore ? <MenuSeparator /> : null}
            <MenuItem
              class={itemClass()}
              checked={item.period !== "" && klineHistoryPeriod() === item.period}
              onSelect={() => {
                if (!item.period) {
                  setNotice(`${item.label}未接入。`);
                  return;
                }
                openPeriod(item.period);
              }}
            >
              <Row label={item.label} shortcut={item.key} />
            </MenuItem>
          </>
        ))}
      </Submenu>
      )}
      <Submenu
        trigger={
          <MenuItem class={itemClass()}>
            <Row label="技术指标" sub />
          </MenuItem>
        }
      >
        <CategoryMenu
          label="K线形态指标（主图）"
          category="K线形态"
          pane="main"
          extra={shapeStudies.map((item) => ({
            label: item.label,
            name: item.name,
          }))}
          skip={["K线", "BAR", "TOWER", "CLOSE", "K线图", "竹线", "宝塔线", "收盘线"]}
        />
        <CategoryMenu
          label="趋势分析指标（主图）"
          category="趋势分析"
          pane="main"
          custom="自定义趋势指标"
          extra={[{ label: "只显示K线", name: "只显示K线" }]}
        />
        <CategoryMenu label="摆动分析" category="摆动分析" pane={1} custom="自定义摆动指标" />
        <CategoryMenu label="量仓分析" category="量仓分析" pane={0} custom="自定义量仓指标" />
        <CategoryMenu label="编写示例" category="编写示例" pane={1} />
        <CategoryMenu label="其他" category="其他" pane={1} />
        {userCategories().map((name) => <CategoryMenu label={name} category={name} pane={1} />)}
      </Submenu>
      <MenuItem class={itemClass()} onSelect={() => openIndicatorParams()}>
        <Text class="text-sm text-black">设置指标参数</Text>
      </MenuItem>
      <Submenu
        trigger={
          <MenuItem class={itemClass()}>
            <Row label="坐标" sub />
          </MenuItem>
        }
      >
        <MenuItem class={itemClass()} checked={klineReverseCoord()} onSelect={() => toggleFlag(klineReverseCoord)}>
          <Row label="坐标反转" shortcut="Ctrl+R" />
        </MenuItem>
        <MenuItem class={itemClass()} checked={klineShowXAxis()} onSelect={() => toggleFlag(klineShowXAxis)}>
          <Row label="显示横坐标区" shortcut="Alt+X" />
        </MenuItem>
        <MenuItem class={itemClass()} checked={klineShowYAxis()} onSelect={() => toggleFlag(klineShowYAxis)}>
          <Row label="显示纵坐标区" shortcut="Alt+Y" />
        </MenuItem>
        <MenuItem class={itemClass()} checked={klineLogCoord()} onSelect={() => toggleFlag(klineLogCoord)}>
          <Row label="切换到对数坐标" shortcut="Alt+L" />
        </MenuItem>
        <MenuItem class={itemClass()} onSelect={() => setNotice("临时纵坐标范围按当前窗口高低价自动计算。")}>
          <Text class="text-sm text-black">临时设置纵坐标范围</Text>
        </MenuItem>
        <MenuItem class={itemClass()} onSelect={() => setNotice("合约化坐标线未接入。")}>
          <Text class="text-sm text-black">合约化坐标线</Text>
        </MenuItem>
      </Submenu>
      {klineHistoryPeriod() === "Tick" ? null : (
        <MenuItem
          class={itemClass()}
          onSelect={() => klineChartToolsOpen.set(true)}
        >
          <Row label="画线分析" shortcut="F12" />
        </MenuItem>
      )}
      {klineHistoryPeriod() === "Tick" ? null : (
        <MenuItem class={itemClass()} onSelect={() => showKlineWarningList()}>
          <Row label="画线预警" shortcut="Shift+F1" />
        </MenuItem>
      )}
      <MenuItem class={itemClass()} onSelect={() => indicatorOverlayOpen.set(true)}>
        <Text class="text-sm text-black">叠加/删除技术指标</Text>
      </MenuItem>
      {klineHistoryPeriod() === "Tick" ? (
        <MenuItem class={itemClass()} checked={klineQuotePanelOpen()} onSelect={() => toggleFlag(klineQuotePanelOpen)}>
          <Row label="显示右侧盘口信息" shortcut="Ctrl+L" />
        </MenuItem>
      ) : null}
      <MenuItem class={itemClass()} onSelect={() => setNotice("叠加参考合约未接入。")}>
        <Text class="text-sm text-black">叠加参考合约</Text>
      </MenuItem>
      <Submenu
        trigger={
          <MenuItem class={itemClass()}>
            <Row label="复盘训练" sub />
          </MenuItem>
        }
      >
        <MenuItem class={itemClass()} onSelect={() => setNotice("日内逐笔复盘未接入。")}>
          <Row label="日内逐笔" isNew />
        </MenuItem>
        <MenuItem class={itemClass()} onSelect={() => setNotice("多日逐根复盘未接入。")}>
          <Row label="多日逐根" isNew />
        </MenuItem>
      </Submenu>
      <Submenu
        trigger={
          <MenuItem class={itemClass()}>
            <Row label="最近时间范围" sub />
          </MenuItem>
        }
      >
        <MenuItem class={itemClass()} onSelect={() => showRecentDays(1)}>
          <Text class="text-sm text-black">最近1天</Text>
        </MenuItem>
        <MenuItem class={itemClass()} onSelect={() => showRecentDays(2)}>
          <Text class="text-sm text-black">最近2天</Text>
        </MenuItem>
        <MenuItem class={itemClass()} onSelect={() => showRecentDays(5)}>
          <Text class="text-sm text-black">最近5天</Text>
        </MenuItem>
      </Submenu>
      <Submenu
        trigger={
          <MenuItem class={itemClass()}>
            <Row label="调整图表显示" sub />
          </MenuItem>
        }
      >
        <MenuItem class={itemClass()} checked={klineHideDrawings()} onSelect={() => toggleFlag(klineHideDrawings)}>
          <Row label="临时隐藏手工画线" shortcut="Alt+T" />
        </MenuItem>
        <MenuItem class={itemClass()} checked={klineHideMainIndicators()} onSelect={() => toggleFlag(klineHideMainIndicators)}>
          <Row label="临时隐藏主图指标线" shortcut="Alt+R" />
        </MenuItem>
        <MenuItem class={itemClass()} onSelect={() => setNotice("交易日记未接入。")}>
          <Row label="临时隐藏交易日记" shortcut="Alt+N" />
        </MenuItem>
        <MenuItem class={itemClass()} checked={klineEnlargeMain()} onSelect={() => toggleFlag(klineEnlargeMain)}>
          <Row label="临时放大k线图主图" shortcut="Ctrl+K" />
        </MenuItem>
        <MenuItem
          class={itemClass()}
          onSelect={() => klineVerticalScale.set(Math.min(4, klineVerticalScale() * 1.2))}
        >
          <Row label="临时纵向放大显示比例" shortcut="Ctrl+↑" />
        </MenuItem>
        <MenuItem
          class={itemClass()}
          onSelect={() => klineVerticalScale.set(Math.max(0.4, klineVerticalScale() / 1.2))}
        >
          <Row label="临时纵向压缩显示比例" shortcut="Ctrl+↓" />
        </MenuItem>
        <MenuSeparator />
        <MenuItem class={itemClass()} checked={klineShowWarningLines()} onSelect={() => toggleFlag(klineShowWarningLines)}>
          <Row label="显示价格预警线" shortcut="Alt+M" />
        </MenuItem>
        <MenuItem
          class={itemClass()}
          checked={klineQuotePanelOpen()}
          onSelect={() => klineQuotePanelOpen.set(!klineQuotePanelOpen())}
        >
          <Row label="显示右侧盘口信息" shortcut="Ctrl+L" />
        </MenuItem>
        <MenuItem class={itemClass()} checked={klineShowSwingPrices()} onSelect={() => toggleFlag(klineShowSwingPrices)}>
          <Text class="text-sm text-black">显示波段高低价</Text>
        </MenuItem>
        <MenuItem class={itemClass()} checked={klineShowLimitLines()} onSelect={() => toggleFlag(klineShowLimitLines)}>
          <Text class="text-sm text-black">显示涨跌停线</Text>
        </MenuItem>
        <MenuItem class={itemClass()} checked={klineShowDaySplit()} onSelect={() => toggleFlag(klineShowDaySplit)}>
          <Text class="text-sm text-black">显示今天/昨天分割线</Text>
        </MenuItem>
        <MenuItem class={itemClass()} checked={klineShowOvernightBox()} onSelect={() => toggleFlag(klineShowOvernightBox)}>
          <Text class="text-sm text-black">显示分钟/小时周期隔日框</Text>
        </MenuItem>
        <MenuItem class={itemClass()} checked={klineShowOvernightGap()} onSelect={() => toggleFlag(klineShowOvernightGap)}>
          <Row label="显示分钟周期隔日跳空指示条" isNew />
        </MenuItem>
        <MenuItem class={itemClass()} checked={klineShowUnfilledGap()} onSelect={() => toggleFlag(klineShowUnfilledGap)}>
          <Text class="text-sm text-black">显示未回补的跳空缺口</Text>
        </MenuItem>
        <MenuItem class={itemClass()} checked={klineShowYearLine()} onSelect={() => toggleFlag(klineShowYearLine)}>
          <Text class="text-sm text-black">显示年度灰线指示</Text>
        </MenuItem>
        <MenuItem class={itemClass()} checked={klineShowXGrid()} onSelect={() => toggleFlag(klineShowXGrid)}>
          <Text class="text-sm text-black">显示横坐标线</Text>
        </MenuItem>
        <MenuItem class={itemClass()} checked={klineShowYGrid()} onSelect={() => toggleFlag(klineShowYGrid)}>
          <Text class="text-sm text-black">显示纵坐标线</Text>
        </MenuItem>
        <MenuItem class={itemClass()} checked={klineIncludeOverlayInScale()} onSelect={() => toggleFlag(klineIncludeOverlayInScale)}>
          <Row label="主图纵向范围考虑所有附属指标" shortcut="Alt+U" />
        </MenuItem>
      </Submenu>
      <MenuItem class={itemClass()} onSelect={() => void loadLocalHistory()}>
        <Row label="重传数据" shortcut="F11" />
      </MenuItem>
      <MenuItem class={itemClass()} disabled>
        <Text class="text-sm text-[#808080]">期权链</Text>
      </MenuItem>
      <Submenu
        trigger={
          <MenuItem class={itemClass()}>
            <Row label="更多..." sub />
          </MenuItem>
        }
      >
        <MenuItem class={itemClass()} onSelect={() => setNotice("多股同列未接入。")}>
          <Row label="多股同列" shortcut="Ctrl+M" />
        </MenuItem>
        <MenuItem class={itemClass()} onSelect={() => setNotice("多周期同列未接入。")}>
          <Row label="多周期同列" shortcut="Ctrl+X" />
        </MenuItem>
        <MenuItem class={itemClass()} onSelect={() => addKlineSubPane("MACD")}>
          <Row label="增加副图子窗口" shortcut="Insert" />
        </MenuItem>
        <MenuItem class={itemClass()} onSelect={() => removeKlineSubPane()}>
          <Row label="删除副图子窗口" shortcut="Delete" />
        </MenuItem>
        <MenuItem class={itemClass()} onSelect={() => setNotice("大单阈值未接入。")}>
          <Text class="text-sm text-black">设置大单阈值</Text>
        </MenuItem>
        <MenuItem class={itemClass()} onSelect={() => setNotice("当日逐笔数据统计分析未接入。")}>
          <Row label="当日逐笔数据统计分析" shortcut="Ctrl+D" />
        </MenuItem>
        <MenuItem class={itemClass()} onSelect={() => setNotice("消除跳空未接入。")}>
          <Row label="消除跳空" isNew />
        </MenuItem>
        <MenuItem class={itemClass()} disabled>
          <Text class="text-sm text-[#808080]">股票除权/复权    Alt+K</Text>
        </MenuItem>
        <MenuItem class={itemClass()} onSelect={() => setNotice("螺旋历法未接入。")}>
          <Text class="text-sm text-black">螺旋历法</Text>
        </MenuItem>
        <MenuItem
          class={itemClass()}
          onSelect={() => setDrawTool("折线")}
        >
          <Text class="text-sm text-black">涂鸦笔</Text>
        </MenuItem>
        <MenuItem class={itemClass()} onSelect={() => setNotice("分钟K线图只使用当日数据未接入。")}>
          <Row label="分钟k线图只使用当日数据" shortcut="Alt+J" />
        </MenuItem>
        <MenuItem class={itemClass()} onSelect={() => setNotice("指定K线起始日期未接入。")}>
          <Row label="指定k线起始日期" shortcut="Ctrl+Home" />
        </MenuItem>
        <MenuItem class={itemClass()} onSelect={() => showRecentBars("all")}>
          <Row label="回到最新的k线位置" shortcut="Ctrl+End" />
        </MenuItem>
        <MenuItem class={itemClass()} onSelect={() => setNotice("K线图只显示当年合约的数据未接入。")}>
          <Row label="k线图只显示当年合约的数据" shortcut="Ctrl+J" />
        </MenuItem>
        <MenuItem class={itemClass()} onSelect={() => toggleRangeSelect()}>
          <Text class="text-sm text-black">区间统计/放大</Text>
        </MenuItem>
        <MenuItem class={itemClass()} onSelect={() => setNotice("信息灯塔未接入。")}>
          <Text class="text-sm text-black">信息灯塔(关键交易日解读)</Text>
        </MenuItem>
        <MenuItem class={itemClass()} onSelect={() => setNotice("交易日记未接入。")}>
          <Row label="交易日记" shortcut="Ctrl+N" />
        </MenuItem>
      </Submenu>
    </>
  );
}
