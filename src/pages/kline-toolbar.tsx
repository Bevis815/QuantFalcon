// SPDX-License-Identifier: GPL-3.0-only
import { Image, signal, View } from "nsh";
import { Text } from "../ui/localized";
import type { ImageAsset, JSX } from "nsh";
import { Menu, MenuItem, MenuSeparator, Tooltip } from "nsh/base";
import backIcon from "../assets/toolbar/back.png";
import downIcon from "../assets/toolbar/down.png";
import leftIcon from "../assets/toolbar/left.png";
import menuBack from "../assets/toolbar/menu-back.png";
import menuCustom from "../assets/toolbar/menu-custom.png";
import menuDay from "../assets/toolbar/menu-day.png";
import menuDown from "../assets/toolbar/menu-down.png";
import menuDraw from "../assets/toolbar/menu-draw.png";
import menuFlash from "../assets/toolbar/menu-flash.png";
import menuHour from "../assets/toolbar/menu-hour.png";
import menuLeft from "../assets/toolbar/menu-left.png";
import menuM1 from "../assets/toolbar/menu-m1.png";
import menuM10 from "../assets/toolbar/menu-m10.png";
import menuM15 from "../assets/toolbar/menu-m15.png";
import menuM3 from "../assets/toolbar/menu-m3.png";
import menuM30 from "../assets/toolbar/menu-m30.png";
import menuM5 from "../assets/toolbar/menu-m5.png";
import menuMonth from "../assets/toolbar/menu-month.png";
import menuQuarter from "../assets/toolbar/menu-quarter.png";
import menuRadar from "../assets/toolbar/menu-radar.png";
import menuRange from "../assets/toolbar/menu-range.png";
import menuRight from "../assets/toolbar/menu-right.png";
import menuSecond from "../assets/toolbar/menu-second.png";
import menuTimeshare from "../assets/toolbar/menu-timeshare.png";
import menuUp from "../assets/toolbar/menu-up.png";
import menuWarn from "../assets/toolbar/menu-warn.png";
import menuWeek from "../assets/toolbar/menu-week.png";
import menuYear from "../assets/toolbar/menu-year.png";
import menuZoomin from "../assets/toolbar/menu-zoomin.png";
import menuZoomout from "../assets/toolbar/menu-zoomout.png";
import moreIcon from "../assets/toolbar/more.png";
import p1Icon from "../assets/toolbar/p1.png";
import p10Icon from "../assets/toolbar/p10.png";
import p15Icon from "../assets/toolbar/p15.png";
import p3Icon from "../assets/toolbar/p3.png";
import p30Icon from "../assets/toolbar/p30.png";
import p5Icon from "../assets/toolbar/p5.png";
import pcustomIcon from "../assets/toolbar/pcustom.png";
import pdayIcon from "../assets/toolbar/pday.png";
import phIcon from "../assets/toolbar/ph.png";
import pmonthIcon from "../assets/toolbar/pmonth.png";
import pweekIcon from "../assets/toolbar/pweek.png";
import radarIcon from "../assets/toolbar/radar.png";
import rangeIcon from "../assets/toolbar/range.png";
import rightIcon from "../assets/toolbar/right.png";
import timeshareIcon from "../assets/toolbar/timeshare.png";
import upIcon from "../assets/toolbar/up.png";
import warnIcon from "../assets/toolbar/warn.png";
import zoomInIcon from "../assets/toolbar/zoomin.png";
import zoomOutIcon from "../assets/toolbar/zoomout.png";
import flashIcon from "../assets/toolbar/flash.png";
import {
  klineHistoryPeriod,
  klineRangeMode,
  klineSymbol,
  loadLocalHistory,
  noteChartAction,
  panChart,
  quoteRows,
  setHistoryPeriod,
  toggleRangeSelect,
  zoomChart,
  stepContract,
} from "../store";
import { openDialog, toolbarButtons } from "../menus/state";
import { DrawToolbarIcons } from "./kline-drawbar";
import { activeHyperToolbar, type HyperChartAction } from "./hyperliquid-toolbar";
import { setNotice } from "./trade-store";
import { compactChinese } from "../i18n";
import { ToolbarGlyph, ToolbarIcon } from "../ui/toolbar-icon";
import {
  klineChartPage,
  klineChartToolsOpen,
} from "./kline-workbench";

type ToolId =
  | "back"
  | "warn"
  | "radar"
  | "timeshare"
  | "flash"
  | "m1"
  | "m3"
  | "m5"
  | "m10"
  | "m15"
  | "m30"
  | "hour"
  | "day"
  | "week"
  | "month"
  | "quarter"
  | "year"
  | "second"
  | "custom"
  | "zoomin"
  | "zoomout"
  | "left"
  | "right"
  | "up"
  | "down"
  | "range";

const menuTools: { id: ToolId; label: string; icon: ImageAsset }[] = [
  { id: "back", label: "返回", icon: menuBack },
  { id: "warn", label: "价格预警列表", icon: menuWarn },
  { id: "radar", label: "市场雷达列表", icon: menuRadar },
  { id: "timeshare", label: "分时图", icon: menuTimeshare },
  { id: "flash", label: "闪电图", icon: menuFlash },
  { id: "m1", label: "一分钟", icon: menuM1 },
  { id: "m3", label: "三分钟", icon: menuM3 },
  { id: "m5", label: "五分钟", icon: menuM5 },
  { id: "m10", label: "十分钟", icon: menuM10 },
  { id: "m15", label: "十五分钟", icon: menuM15 },
  { id: "m30", label: "三十分钟", icon: menuM30 },
  { id: "hour", label: "小时周期", icon: menuHour },
  { id: "day", label: "日线", icon: menuDay },
  { id: "week", label: "周线", icon: menuWeek },
  { id: "month", label: "月线", icon: menuMonth },
  { id: "quarter", label: "季线", icon: menuQuarter },
  { id: "year", label: "年线", icon: menuYear },
  { id: "second", label: "秒周期", icon: menuSecond },
  { id: "custom", label: "自定义周期", icon: menuCustom },
  { id: "zoomin", label: "水平放大", icon: menuZoomin },
  { id: "zoomout", label: "水平压缩", icon: menuZoomout },
  { id: "left", label: "左翻", icon: menuLeft },
  { id: "right", label: "右翻", icon: menuRight },
  { id: "up", label: "上翻", icon: menuUp },
  { id: "down", label: "下翻", icon: menuDown },
  { id: "range", label: "区间统计/放大", icon: menuRange },
];

const defaultVisible: ToolId[] = [
  "back",
  "warn",
  "timeshare",
  "m1",
  "m3",
  "m5",
  "m10",
  "m15",
  "m30",
  "hour",
  "day",
  "week",
  "month",
  "custom",
  "zoomin",
  "zoomout",
  "left",
  "right",
  "up",
  "down",
  "range",
];

const customOpen = signal(false);
const secondOpen = signal(false);

const customPeriods = ["Tick", "5秒", "10秒", "15秒", "30秒", "2小时", "3小时", "4小时"];
const secondPeriods = ["Tick", "5秒", "10秒", "15秒", "30秒"];

const visibleTools = () => (toolbarButtons.get().length > 0 ? toolbarButtons.get() : defaultVisible);

function shown(id: ToolId) {
  return visibleTools().includes(id);
}

function toggleTool(id: ToolId) {
  const current = visibleTools();
  toolbarButtons.set(current.includes(id) ? current.filter((item) => item !== id) : [...current, id]);
}

export function KlineToolbar(props: {
  onQuotes: () => void;
  onChart: () => void;
  menus: JSX.Element;
}) {
  const hyper = activeHyperToolbar;
  const hyperPeriods: Record<string, string> = {
    "分时": "timeshare", "1分钟": "1m", "3分钟": "3m", "5分钟": "5m", "10分钟": "10m",
    "15分钟": "15m", "30分钟": "30m", "60分钟": "1h", "2小时": "2h", "3小时": "3h",
    "4小时": "4h", "日线": "1d", "周线": "1w", "月线": "1M",
  };
  const timeshare = () => hyper() ? hyper()!.interval() === "timeshare" : klineChartPage() === "分时图" || klineHistoryPeriod() === "分时";
  const periodOn = (period: string) => !timeshare() && (hyper() ? hyper()!.interval() === hyperPeriods[period] : klineHistoryPeriod() === period);
  const chartAction = (action: HyperChartAction, fallback: () => void) => {
    const h = hyper();
    if (!h) fallback();
    else if (h.interval() === "timeshare") setNotice("请先切换到K线周期再使用此工具。");
    else h.chart(action);
  };
  const openPeriod = (period: string) => {
    const h = hyper();
    if (h) {
      const next = hyperPeriods[period];
      if (next) h.setInterval(next);
      else setNotice(`Hyperliquid 暂不支持${period}周期。`);
      customOpen.set(false);
      secondOpen.set(false);
      return;
    }
    setHistoryPeriod(period);
    klineChartPage.set(period === "分时" ? "分时图" : "K线图");
    customOpen.set(false);
    secondOpen.set(false);
    props.onChart();
    void loadLocalHistory();
  };
  const step = (delta: number) => {
    const h = hyper();
    if (h) {
      h.step(delta);
      return;
    }
    props.onChart();
    stepContract(delta);
  };

  return (
    <>
      {shown("back") ? (
        <ToolbarIcon src={backIcon} tip="返回" accessibilityLabel="行情" onPress={() => { const h = hyper(); if (h) h.back(); else props.onQuotes(); }} />
      ) : null}
      {shown("warn") ? (
        <ToolbarIcon
          src={warnIcon}
          tip="价格预警列表"
          onPress={() => openDialog("alertList")}
        />
      ) : null}
      {shown("radar") ? (
        <ToolbarIcon src={radarIcon} tip="市场雷达列表" onPress={() => openDialog("radarList")} />
      ) : null}
      {shown("timeshare") ? (
        <ToolbarIcon src={timeshareIcon} tip="分时图" selected={timeshare()} onPress={() => openPeriod("分时")} />
      ) : null}
      {shown("flash") ? (
        <ToolbarIcon src={flashIcon} tip="闪电图" onPress={() => noteChartAction("闪电图未接入")} />
      ) : null}
      {shown("m1") ? <ToolbarIcon src={p1Icon} tip="1分钟" selected={periodOn("1分钟")} onPress={() => openPeriod("1分钟")} /> : null}
      {shown("m3") ? <ToolbarIcon src={p3Icon} tip="3分钟" selected={periodOn("3分钟")} onPress={() => openPeriod("3分钟")} /> : null}
      {shown("m5") ? <ToolbarIcon src={p5Icon} tip="5分钟" selected={periodOn("5分钟")} onPress={() => openPeriod("5分钟")} /> : null}
      {shown("m10") ? <ToolbarIcon src={p10Icon} tip="10分钟" selected={periodOn("10分钟")} onPress={() => openPeriod("10分钟")} /> : null}
      {shown("m15") ? <ToolbarIcon src={p15Icon} tip="15分钟" selected={periodOn("15分钟")} onPress={() => openPeriod("15分钟")} /> : null}
      {shown("m30") ? <ToolbarIcon src={p30Icon} tip="30分钟" selected={periodOn("30分钟")} onPress={() => openPeriod("30分钟")} /> : null}
      {shown("hour") ? (
        <ToolbarIcon src={phIcon} tip="小时周期" accessibilityLabel="小时周期" selected={periodOn("60分钟")} onPress={() => openPeriod("60分钟")} />
      ) : null}
      {shown("day") ? (
        compactChinese()
          ? <ToolbarIcon src={pdayIcon} tip="日线" selected={periodOn("日线")} onPress={() => openPeriod("日线")} />
          : <ToolbarGlyph label="D" tip="日线" accessibilityLabel="日线" selected={periodOn("日线")} onPress={() => openPeriod("日线")} />
      ) : null}
      {shown("week") ? (
        compactChinese()
          ? <ToolbarIcon src={pweekIcon} tip="周线" selected={periodOn("周线")} onPress={() => openPeriod("周线")} />
          : <ToolbarGlyph label="W" tip="周线" accessibilityLabel="周线" selected={periodOn("周线")} onPress={() => openPeriod("周线")} />
      ) : null}
      {shown("month") ? (
        compactChinese()
          ? <ToolbarIcon src={pmonthIcon} tip="月线" selected={periodOn("月线")} onPress={() => openPeriod("月线")} />
          : <ToolbarGlyph label="M" tip="月线" accessibilityLabel="月线" selected={periodOn("月线")} onPress={() => openPeriod("月线")} />
      ) : null}
      {shown("quarter") ? (
        <ToolbarIcon src={menuQuarter} tip="季线" onPress={() => noteChartAction("本地没有季线周期")} />
      ) : null}
      {shown("year") ? <ToolbarIcon src={menuYear} tip="年线" onPress={() => noteChartAction("本地没有年线周期")} /> : null}
      {shown("second") ? (
        <ToolbarIcon src={menuSecond} tip="秒周期" selected={secondOpen()} onPress={() => secondOpen.set(!secondOpen())} />
      ) : null}
      {shown("custom") ? (
        compactChinese()
          ? <ToolbarIcon src={pcustomIcon} tip="自定义周期" selected={customOpen()} onPress={() => customOpen.set(!customOpen())} />
          : <ToolbarGlyph label="C" tip="自定义周期" accessibilityLabel="自定义周期" selected={customOpen()} onPress={() => customOpen.set(!customOpen())} />
      ) : null}
      {shown("zoomin") ? (
        <ToolbarIcon src={zoomInIcon} tip="水平放大" accessibilityLabel="放大" onPress={() => chartAction("zoomin", () => zoomChart("in"))} />
      ) : null}
      {shown("zoomout") ? <ToolbarIcon src={zoomOutIcon} tip="水平压缩" onPress={() => chartAction("zoomout", () => zoomChart("out"))} /> : null}
      {shown("left") ? <ToolbarIcon src={leftIcon} tip="左翻" onPress={() => chartAction("left", () => panChart("left"))} /> : null}
      {shown("right") ? <ToolbarIcon src={rightIcon} tip="右翻" onPress={() => chartAction("right", () => panChart("right"))} /> : null}
      {shown("up") ? <ToolbarIcon src={upIcon} tip="上翻" onPress={() => step(-1)} /> : null}
      {shown("down") ? <ToolbarIcon src={downIcon} tip="下翻" onPress={() => step(1)} /> : null}
      {shown("range") ? (
        <ToolbarIcon src={rangeIcon} tip="区间统计/放大" selected={hyper() ? hyper()!.range() : klineRangeMode()} onPress={() => chartAction("range", () => toggleRangeSelect())} />
      ) : null}
      <DrawToolbarIcons />
      <Menu
        popupClass="min-w-40 border border-[#8a8a8a] bg-[#f0f0f0] py-0"
        popupStyle={{ backgroundColor: "#f0f0f0" }}
        trigger={
          <View
            class="h-8 w-[30px] items-center justify-center hover:bg-[#32363c] active:bg-[#4a525c]"
            accessibilityLabel="其他按钮"
            tooltip={
              <Tooltip class="border border-[#a0a0a0] bg-[#f0f0f0] px-2 py-1" delay={400}>
                <Text class="text-xs text-black">其他按钮</Text>
              </Tooltip>
            }
          >
            <Image src={moreIcon} />
          </View>
        }
      >
        <MenuItem
          class="h-6 flex-row items-center bg-[#f0f0f0] pr-4 hover:bg-[#d6e6f2] active:bg-[#bcd8ec]"
          accessibilityLabel="画线工具箱"
          onSelect={() => {
            if (!hyper()) props.onChart();
            klineChartToolsOpen.set(true);
          }}
        >
          <View class="h-6 flex-row items-center">
            <View class="w-[18px]" />
            <Image src={menuDraw} class="ml-1" />
            <Text class="ml-1 text-[13px] text-black">画线工具箱</Text>
          </View>
        </MenuItem>
        <MenuSeparator class="h-px bg-[#c0c0c0]" />
        {menuTools.map((item) => (
          <MenuItem
            class="h-5 flex-row items-center bg-[#f0f0f0] pr-4 hover:bg-[#d6e6f2]"
            checked={shown(item.id)}
            closeOnSelect={false}
            accessibilityLabel={item.label}
            indicator={
              <View class="h-5 w-[18px] items-center justify-center bg-[#bed5e5]">
                <View
                  class={`items-center justify-center border ${shown(item.id) ? "border-[#0078d4] bg-[#f7fbfe]" : "border-[#8aa4b8] bg-[#f7fbfe]"}`}
                  style={{ width: 18, height: 18 }}
                >
                  {shown(item.id) ? <Text class="text-[15px] font-bold leading-none text-black">✓</Text> : null}
                </View>
              </View>
            }
            onSelect={() => toggleTool(item.id)}
          >
            <View class="h-5 flex-row items-center">
              <Image src={item.icon} class="ml-1" />
              <Text class="ml-1 text-[13px] text-black">{item.label}</Text>
            </View>
          </MenuItem>
        ))}
      </Menu>
      {customOpen()
        ? (hyper() ? ["2小时", "3小时", "4小时"] : customPeriods).map((period) => (
            <ToolbarGlyph
              label={period}
              tip={period}
              selected={hyper() ? periodOn(period) : klineHistoryPeriod() === period}
              onPress={() => openPeriod(period)}
            />
          ))
        : null}
      {secondOpen()
        ? secondPeriods.map((period) => (
            <ToolbarGlyph
              label={period}
              tip={period}
              selected={klineHistoryPeriod() === period}
              onPress={() => openPeriod(period)}
            />
          ))
        : null}
      <View class="flex-1" />
      {props.menus}
    </>
  );
}
