// SPDX-License-Identifier: GPL-3.0-only
import { signal, View } from "nsh";
import { Canvas, Text } from "../ui/localized";
import type { CanvasRenderingContext2D } from "nsh";
import { Tooltip } from "nsh/base";
import { Core } from "quantfalcon-native";
import { DRAW_COLOR, formatDrawStyle, LINE_DASH, LINE_TYPES, parseDrawStyle, type DrawStyle } from "../drawing-shapes";
import { drawTools } from "../menus/state";
import {
  clearLocalDrawings,
  klineDrawColor,
  klineDrawTool,
  klineDrawings,
  klineHistoryPeriod,
  klineSelectedDrawingId,
  klineSymbol,
  commitDrawingMove,
  removeSelectedDrawing,
  selectDrawing,
  setDrawColor,
  setDrawingProps,
  setDrawTool,
  type DrawTool,
} from "../store";
import { Input } from "../ui/input";
import {
  klineChartToolsOpen,
  klineDrawColorDialogOpen,
  klineDrawManagerOpen,
  klineDrawPropsId,
} from "./kline-chart-state";
import { setNotice } from "./trade-store";
import { activeHyperToolbar } from "./hyperliquid-toolbar";

const TOOL_OF: Record<string, DrawTool | "action" | "symbol"> = {
  趋势线: "趋势线",
  射线: "射线",
  水平线: "水平线",
  竖线: "竖线",
  线段: "线段",
  指引线: "指引线",
  通道线: "通道线",
  折线: "折线",
  箱体: "箱体",
  三角形: "三角形",
  正弦线: "正弦线",
  圆弧: "圆弧",
  甘氏线: "甘氏线",
  阻速线: "阻速线",
  对称角度线: "对称角度线",
  弧线: "弧线",
  圆: "圆",
  椭圆: "椭圆",
  线性回归带: "线性回归带",
  回归通道: "回归通道",
  黄金率: "黄金率",
  百分比线: "百分比线",
  波浪尺: "波浪尺",
  量度目标: "量度目标",
  周期线: "周期线",
  斐波那契时间序列: "斐波那契时间序列",
  斐波那契时间扩展: "斐波那契时间扩展",
  符号: "symbol",
  时间尺: "时间尺",
  价差尺: "价差尺",
  "标注、标价": "文字标注",
  "默认颜色/线型/粗细": "action",
  删除: "action",
  画线管理: "action",
};

export const SYMBOL_TOOLS: DrawTool[] = [
  "上箭头", "右上箭头", "左上箭头", "下箭头", "右下箭头", "左下箭头", "红色实心圆圈", "蓝色空心圆圈", "圆",
];

export const symbolPickerOpen = signal(false);

export const DRAWBAR_GROUPS: { title: string; items: string[] }[] = [
  { title: "趋势", items: ["趋势线", "射线", "水平线", "竖线", "线段", "指引线"] },
  {
    title: "时空",
    items: ["箱体", "三角形", "正弦线", "圆弧", "甘氏线", "阻速线", "对称角度线", "弧线", "圆", "椭圆", "线性回归带", "回归通道"],
  },
  { title: "空间", items: ["黄金率", "百分比线", "波浪尺", "量度目标"] },
  { title: "时间", items: ["周期线", "斐波那契时间序列", "斐波那契时间扩展"] },
  { title: "工具", items: ["符号", "时间尺", "价差尺", "标注、标价", "默认颜色/线型/粗细", "删除", "画线管理"] },
];

const LINE_WIDTHS = [1, 2, 3];
const COLOR_SWATCHES = [DRAW_COLOR, "#d8d800", "#ff3c3c", "#00e000", "#00e5ff", "#4f7cff", "#ff40ff", "#a0a0a0"];

function chosenTool(name: string) {
  const mapped = TOOL_OF[name];
  if (mapped === undefined || mapped === "action" || mapped === "symbol") return false;
  return klineDrawTool() === mapped;
}

function pickCell(name: string) {
  const mapped = TOOL_OF[name];
  if (name === "默认颜色/线型/粗细") {
    klineDrawColorDialogOpen.set(true);
    return;
  }
  if (name === "删除") {
    if (klineSelectedDrawingId() == null) setNotice("请先单击选中要删除的画线。");
    else void removeSelectedDrawing();
    return;
  }
  if (name === "画线管理") {
    klineDrawManagerOpen.set(true);
    return;
  }
  if (mapped === "symbol") {
    symbolPickerOpen.set(!symbolPickerOpen());
    return;
  }
  if (!mapped || mapped === "action") return;
  const hyper = activeHyperToolbar();
  const period = hyper ? (hyper.interval() === "timeshare" ? "分时" : hyper.interval()) : klineHistoryPeriod();
  if (period === "分时" || period === "Tick") {
    setNotice("请先切换到K线周期再画线。");
    return;
  }
  // A second press on the lit tool puts it away.
  setDrawTool(klineDrawTool() === mapped ? "选择" : mapped);
}

function paintGlyph(cx: CanvasRenderingContext2D, name: string, ink: string) {
  cx.strokeStyle = ink;
  cx.fillStyle = ink;
  cx.lineWidth = 1;
  cx.beginPath();
  const line = (x1: number, y1: number, x2: number, y2: number) => {
    cx.beginPath();
    cx.moveTo(x1, y1);
    cx.lineTo(x2, y2);
    cx.stroke();
  };
  const dot = (x: number, y: number) => {
    cx.beginPath();
    cx.arc(x, y, 2, 0, Math.PI * 2);
    cx.fill();
  };
  const arrow = (x1: number, y1: number, x2: number, y2: number) => {
    line(x1, y1, x2, y2);
    const a = Math.atan2(y2 - y1, x2 - x1);
    line(x2, y2, x2 - 5 * Math.cos(a - 0.5), y2 - 5 * Math.sin(a - 0.5));
    line(x2, y2, x2 - 5 * Math.cos(a + 0.5), y2 - 5 * Math.sin(a + 0.5));
  };
  switch (name) {
    case "趋势线": line(4, 22, 22, 4); break;
    case "射线": cx.setLineDash([3, 2]); line(4, 22, 16, 10); cx.setLineDash([]); break;
    case "水平线": line(4, 13, 22, 13); break;
    case "竖线": line(13, 4, 13, 22); break;
    case "线段": line(5, 21, 21, 5); dot(5, 21); dot(21, 5); break;
    case "指引线": arrow(5, 5, 21, 21); break;
    case "通道线": line(4, 14, 12, 6); line(4, 22, 16, 10); break;
    case "折线": cx.beginPath(); cx.moveTo(3, 20); cx.lineTo(9, 8); cx.lineTo(14, 18); cx.lineTo(22, 5); cx.stroke(); break;
    case "箱体": cx.strokeRect(5, 7, 16, 12); break;
    case "三角形": cx.beginPath(); cx.moveTo(13, 5); cx.lineTo(22, 20); cx.lineTo(4, 20); cx.closePath(); cx.stroke(); break;
    case "正弦线": cx.beginPath(); for (let x = 3; x <= 23; x += 1) { const y = 13 - Math.sin((x - 3) / 20 * Math.PI * 2) * 6; if (x === 3) cx.moveTo(x, y); else cx.lineTo(x, y); } cx.stroke(); break;
    case "圆弧": cx.beginPath(); cx.arc(13, 7, 9, 0.25, Math.PI - 0.25); cx.stroke(); break;
    case "甘氏线": cx.beginPath(); cx.moveTo(4, 21); cx.lineTo(22, 21); cx.lineTo(22, 6); cx.closePath(); cx.stroke(); cx.fillText("G", 10, 19); break;
    case "阻速线": cx.beginPath(); cx.moveTo(4, 21); cx.lineTo(22, 21); cx.lineTo(22, 6); cx.closePath(); cx.stroke(); line(4, 21, 17, 14); break;
    case "对称角度线": line(5, 21, 13, 6); line(13, 6, 21, 21); cx.strokeStyle = "#4f8cf0"; line(13, 21, 21, 12); break;
    case "弧线": cx.beginPath(); cx.arc(13, 14, 10, Math.PI + 0.3, -0.3); cx.stroke(); cx.beginPath(); cx.arc(13, 14, 5, Math.PI + 0.4, -0.4); cx.stroke(); break;
    case "圆": cx.beginPath(); cx.arc(13, 13, 8, 0, Math.PI * 2); cx.stroke(); break;
    case "椭圆": cx.beginPath(); cx.ellipse(13, 13, 9, 6, 0, 0, Math.PI * 2); cx.stroke(); break;
    case "线性回归带": cx.strokeStyle = "#4f8cf0"; line(6, 8, 3, 22); line(22, 8, 19, 22); line(4, 15, 21, 15); break;
    case "回归通道": line(6, 8, 3, 22); line(22, 8, 19, 22); cx.strokeStyle = "#4f8cf0"; line(4, 15, 21, 15); break;
    case "黄金率": cx.fillText("G", 9, 9); cx.strokeStyle = "#4f8cf0"; line(4, 18, 22, 18); line(4, 21, 22, 21); break;
    case "百分比线": cx.fillText("%", 8, 10); cx.strokeStyle = "#4f8cf0"; line(4, 16, 22, 16); line(4, 20, 22, 20); break;
    case "波浪尺": cx.beginPath(); cx.moveTo(4, 10); cx.lineTo(10, 16); cx.lineTo(14, 8); cx.lineTo(22, 18); cx.stroke(); break;
    case "量度目标": cx.strokeStyle = "#1f9d55"; line(13, 5, 13, 21); line(6, 9, 20, 9); line(6, 17, 20, 17); break;
    case "周期线": line(5, 6, 5, 20); line(9, 6, 9, 20); line(13, 6, 13, 20); line(17, 6, 17, 20); break;
    case "斐波那契时间序列": line(5, 6, 5, 20); line(11, 6, 11, 20); line(19, 6, 19, 20); break;
    case "斐波那契时间扩展": cx.strokeStyle = "#4f8cf0"; line(5, 6, 5, 20); line(11, 6, 11, 20); line(19, 6, 19, 20); break;
    case "符号": arrow(13, 20, 13, 5); break;
    case "时间尺": line(4, 20, 22, 20); line(4, 20, 4, 15); line(8, 20, 8, 17); line(12, 20, 12, 15); line(16, 20, 16, 17); line(20, 20, 20, 15); break;
    case "价差尺": line(7, 6, 7, 21); line(7, 6, 19, 6); line(7, 11, 16, 11); line(7, 16, 19, 16); line(7, 21, 16, 21); break;
    case "标注、标价": cx.font = "9px sans-serif"; cx.fillText("ABC", 3, 17); break;
    case "删除": cx.strokeRect(5, 12, 16, 8); line(5, 12, 9, 8); line(9, 8, 21, 8); line(21, 8, 21, 12); break;
    case "画线管理": cx.beginPath(); cx.arc(13, 13, 4, 0, Math.PI * 2); cx.stroke(); for (let i = 0; i < 8; i += 1) { const a = i * Math.PI / 4; line(13 + Math.cos(a) * 6, 13 + Math.sin(a) * 6, 13 + Math.cos(a) * 9, 13 + Math.sin(a) * 9); } break;
    default: line(5, 20, 20, 5); break;
  }
}

function ToolGlyph(props: { name: string; ink: string }) {
  return (
    <Canvas
      style={{ width: 26, height: 26, pointerEvents: "none" }}
      draw={(cx) => {
        if (props.name !== "默认颜色/线型/粗细") {
          paintGlyph(cx, props.name, props.ink);
          return;
        }
        cx.fillStyle = parseDrawStyle(klineDrawColor()).color;
        cx.fillRect(4, 4, 18, 18);
        cx.strokeStyle = "#909090";
        cx.strokeRect(4.5, 4.5, 17, 17);
      }}
    />
  );
}

/** The ticked tools on the main toolbar, before its `…` button. */
export function DrawToolbarIcons() {
  return (
    <>
      {DRAWBAR_GROUPS.flatMap((group) => group.items).filter((name) => drawTools.get().includes(name)).map((name) => (
        <View
          class={`h-8 w-[30px] items-center justify-center active:bg-[#4a525c] ${chosenTool(name) || (name === "符号" && symbolPickerOpen()) ? "bg-[#3a4048]" : "hover:bg-[#32363c]"}`}
          accessibilityLabel={`画线工具 ${name}`}
          onPress={() => pickCell(name)}
          tooltip={
            <Tooltip class="border border-[#a0a0a0] bg-[#f0f0f0] px-2 py-1" delay={400}>
              <Text class="text-xs text-black">{name}</Text>
            </Tooltip>
          }
        >
          <ToolGlyph name={name} ink="#d8d8d8" />
        </View>
      ))}
    </>
  );
}

export function DrawToolbox() {
  if (!klineChartToolsOpen()) return null;
  const close = () => klineChartToolsOpen.set(false);
  const toggle = (name: string) => {
    const current = drawTools.get();
    const on = current.includes(name);
    drawTools.set(on ? current.filter((item) => item !== name) : [...current, name]);
    if (on && chosenTool(name)) setDrawTool("选择");
  };
  return (
    <LightFrame title="画线工具箱" width={244} height={530} right={12} top={6} onClose={close}>
      <View class="flex-1 px-3 pb-2">
        {DRAWBAR_GROUPS.map((group) => (
          <View>
            <View class="h-5 flex-row items-center gap-2">
              <View class="h-px flex-1 bg-[#c8c8c8]" />
              <Text class="text-xs text-black">{group.title}</Text>
              <View class="h-px flex-1 bg-[#c8c8c8]" />
            </View>
            <View class="flex-row flex-wrap">
              {group.items.map((name) => {
                const on = () => drawTools.get().includes(name);
                return (
                  <View
                    class="flex-row items-center hover:bg-[#dbe9f6] active:bg-[#c2daf0]"
                    style={{ width: 54, height: 28 }}
                    accessibilityLabel={`勾选画线工具 ${name}`}
                    onPress={() => toggle(name)}
                    tooltip={
                      <Tooltip class="border border-[#a0a0a0] bg-white px-2 py-1" delay={300}>
                        <Text class="text-xs text-black">{name}</Text>
                      </Tooltip>
                    }
                  >
                    <View class={`items-center justify-center border ${on() ? "border-[#0078d4] bg-[#0078d4]" : "border-[#606060] bg-white"}`} style={{ width: 14, height: 14 }}>
                      {on() ? <Text class="text-[11px] leading-none text-white">✓</Text> : null}
                    </View>
                    <ToolGlyph name={name} ink="#101010" />
                  </View>
                );
              })}
            </View>
          </View>
        ))}
        <View class="flex-1" />
        <View class="flex-row items-center justify-between">
          <Text class="text-xs text-[#1f4fd0]" onPress={() => setNotice("在工具栏点选画线工具，再到K线图上依次点选位置。单击画线可选中，拖动可移动，右键可修改或删除。")}>
            画线工具的使用技巧
          </Text>
          <DialogButton label="确定" primary onPress={close} />
        </View>
      </View>
    </LightFrame>
  );
}

/** Symbol sub-palette opened by the 符号 tool. */
export function SymbolPicker() {
  if (!symbolPickerOpen()) return null;
  return (
    <View class="absolute z-50 border border-[#c0a040] bg-[#f0f0f0] px-1" style={{ right: 60, top: 6 }} accessibilityLabel="符号工具">
      <Text class="text-xs text-[#202020]">符号工具</Text>
      <View class="flex-row gap-1 py-1">
        {SYMBOL_TOOLS.map((tool) => (
          <View
            class="h-6 w-6 items-center justify-center border"
            style={{ borderColor: klineDrawTool() === tool ? "#0078d4" : "transparent", backgroundColor: klineDrawTool() === tool ? "#c8ddf0" : "transparent" }}
            accessibilityLabel={`符号 ${tool}`}
            onPress={() => {
              symbolPickerOpen.set(false);
              setDrawTool(tool);
            }}
          >
            <Text class="text-xs text-black">
              {tool === "上箭头" ? "↑" : tool === "下箭头" ? "↓" : tool === "左上箭头" ? "↖" : tool === "右上箭头" ? "↗" : tool === "左下箭头" ? "↙" : tool === "右下箭头" ? "↘" : tool === "圆" ? "○" : tool === "红色实心圆圈" ? "●" : "◎"}
            </Text>
          </View>
        ))}
      </View>
    </View>
  );
}

const OPTITLE_H = 26;

function LightFrame(props: { title: string; width: number; height: number; left?: number; right?: number; top: number; onClose: () => void; children: any }) {
  return (
    <View class="absolute z-50 border border-[#808080] bg-[#f0f0f0]" accessibilityLabel={props.title} style={{ left: props.left, right: props.right, top: props.top, width: props.width, height: props.height }}>
      <View class="flex-row items-center justify-between bg-[#f0f0f0] px-2" style={{ height: OPTITLE_H }}>
        <Text class="text-sm text-black">{props.title}</Text>
        <View
          class="items-center justify-center hover:bg-[#e04040] active:bg-[#b03030]"
          style={{ width: 22, height: 22 }}
          accessibilityLabel={`关闭${props.title}`}
          onPress={props.onClose}
        >
          <Text class="text-sm text-black">×</Text>
        </View>
      </View>
      <View class="min-h-0 flex-1" style={{ height: props.height - OPTITLE_H }}>{props.children}</View>
    </View>
  );
}

function DialogButton(props: { label: string; primary?: boolean; onPress: () => void }) {
  return (
    <View
      class={`items-center justify-center border px-5 py-0.5 hover:bg-[#e5f1fb] active:bg-[#cce4f7] ${props.primary ? "border-[#0078d4] bg-[#e5f1fb]" : "border-[#a0a0a0] bg-[#e1e1e1]"}`}
      accessibilityLabel={props.label}
      onPress={props.onPress}
    >
      <Text class="text-sm text-black">{props.label}</Text>
    </View>
  );
}

/** Colour, line type and width. */
function StyleFields(props: { value: () => DrawStyle; onChange: (next: DrawStyle) => void }) {
  const box = (on: boolean) => `items-center justify-center border hover:border-[#0078d4] ${on ? "border-[#0078d4] bg-[#cde3f7]" : "border-[#a0a0a0] bg-white"}`;
  const sample = (type: DrawStyle["type"], width: number) => (
    <Canvas
      style={{ width: 52, height: 16, pointerEvents: "none" }}
      draw={(cx) => {
        cx.strokeStyle = "#101010";
        cx.lineWidth = width;
        cx.setLineDash(LINE_DASH[type]);
        cx.beginPath();
        cx.moveTo(4, 8);
        cx.lineTo(48, 8);
        cx.stroke();
      }}
    />
  );
  return (
    <View class="gap-3">
      <View class="flex-row items-center gap-2">
        <Text class="w-10 text-sm text-black">颜色</Text>
        {COLOR_SWATCHES.map((color) => (
          <View
            class="h-5 w-7"
            style={{ backgroundColor: color, borderColor: props.value().color === color ? "#0078d4" : "#a0a0a0", borderWidth: props.value().color === color ? 2 : 1 }}
            accessibilityLabel={`画线颜色 ${color}`}
            onPress={() => props.onChange({ ...props.value(), color })}
          />
        ))}
      </View>
      <View class="flex-row items-center gap-2">
        <Text class="w-10 text-sm text-black">线型</Text>
        {LINE_TYPES.map((type) => (
          <View class={box(props.value().type === type)} accessibilityLabel={`线型 ${type}`} onPress={() => props.onChange({ ...props.value(), type })}>
            {sample(type, 1)}
          </View>
        ))}
      </View>
      <View class="flex-row items-center gap-2">
        <Text class="w-10 text-sm text-black">粗细</Text>
        {LINE_WIDTHS.map((width) => (
          <View class={box(props.value().width === width)} accessibilityLabel={`粗细 ${width}`} onPress={() => props.onChange({ ...props.value(), width })}>
            {sample("实线", width)}
          </View>
        ))}
      </View>
    </View>
  );
}

/** 默认颜色/线型/粗细: what the next drawings start with. */
export function DrawColorDialog() {
  if (!klineDrawColorDialogOpen()) return null;
  const close = () => klineDrawColorDialogOpen.set(false);
  const draft = signal(parseDrawStyle(klineDrawColor()));
  return (
    <LightFrame title="默认颜色/线型/粗细" width={380} height={190} left={360} top={140} onClose={close}>
      <View class="flex-1 px-4 py-3">
        <StyleFields value={draft} onChange={(next) => draft.set(next)} />
        <View class="flex-1" />
        <View class="flex-row justify-end gap-2">
          <DialogButton
            label="确定"
            primary
            onPress={() => {
              setDrawColor(formatDrawStyle(draft()));
              close();
            }}
          />
          <DialogButton label="取消" onPress={close} />
        </View>
      </View>
    </LightFrame>
  );
}

/** 画线属性: changes one drawing only. */
export function DrawPropsDialog() {
  const id = klineDrawPropsId();
  const drawing = klineDrawings().find((row) => row.id === id);
  if (id == null || !drawing) return null;
  return <DrawPropsBody drawing={drawing} />;
}

function DrawPropsBody(props: { drawing: ReturnType<typeof klineDrawings>[number] }) {
  const { drawing } = props;
  const isText = drawing.kind === "note" || drawing.kind === "pricenote";
  const tab = signal<"颜色" | "参数">(drawing.kind === "note" ? "参数" : "颜色");
  const style = signal(parseDrawStyle(drawing.color));
  const text = signal(drawing.text);
  const oneAnchor = drawing.kind === "hline" || drawing.price === drawing.price2;
  const prices = signal([drawing.price, ...(oneAnchor ? [] : [drawing.price2]), ...(drawing.timeUnix3 !== 0 ? [drawing.price3] : [])].map(String));
  const close = () => klineDrawPropsId.set(null);
  const apply = async () => {
    const values = prices().map(Number);
    if (values.some((value) => !Number.isFinite(value) || value <= 0)) {
      setNotice("价格必须是大于 0 的数字。");
      return false;
    }
    const [price, second = price, third = drawing.price3] = values;
    const moved = price !== drawing.price || second !== drawing.price2 || third !== drawing.price3;
    if (moved && drawing.kind !== "fold") await commitDrawingMove({ ...drawing, price, price2: second, price3: third });
    await setDrawingProps(drawing.id, formatDrawStyle(style()), isText ? text().trim() || drawing.text : drawing.text);
    return true;
  };
  return (
    <LightFrame title={`画线属性 - ${activeHyperToolbar()?.interval() ?? klineHistoryPeriod()}`} width={380} height={280} left={320} top={120} onClose={close}>
      <View class="flex-1 px-3 pb-3">
        <View class="flex-row">
          {(["颜色", "参数"] as const).map((name) => (
            <View class={`border border-b-0 border-[#c0c0c0] px-4 py-1 ${tab() === name ? "bg-white" : "bg-[#e6e6e6] hover:bg-[#f4f4f4]"}`} accessibilityLabel={`画线属性页 ${name}`} onPress={() => tab.set(name)}>
              <Text class="text-sm text-black">{name}</Text>
            </View>
          ))}
        </View>
        <View class="flex-1 border border-[#c0c0c0] bg-white p-3">
          {tab() === "颜色" ? (
            <>
              <StyleFields value={style} onChange={(next) => style.set(next)} />
              <View class="flex-1" />
              <Text class="text-xs text-[#606060]">提示：修改只对当前画线生效</Text>
            </>
          ) : (
            <View class="gap-2">
              {isText ? (
                <View class="flex-row items-center gap-2">
                  <Text class="w-20 text-sm text-black">文字标注</Text>
                  <View class="w-56 flex-row"><Input plain accessibilityLabel="画线文字" value={text()} onChange={(value) => text.set(value)} /></View>
                </View>
              ) : null}
              {drawing.kind === "fold" ? null : prices().map((value, index) => (
                <View class="flex-row items-center gap-2">
                  <Text class="w-20 text-sm text-black">{prices().length > 1 ? `定位点${index + 1}` : "价格"}</Text>
                  <View class="w-32 flex-row">
                    <Input plain accessibilityLabel={`画线价格${index + 1}`} value={value} onChange={(next) => prices.set(withPrice(prices(), index, next))} />
                  </View>
                </View>
              ))}
              <Text class="text-xs text-[#606060]">提示：选中画线后拖动端点也可以调整位置</Text>
            </View>
          )}
        </View>
        <View class="mt-2 flex-row justify-end gap-2">
          <DialogButton label="确定" primary onPress={() => void apply().then((done) => done && close())} />
          <DialogButton label="取消" onPress={close} />
          <DialogButton label="应用" onPress={() => void apply()} />
        </View>
      </View>
    </LightFrame>
  );
}

const withPrice = (list: string[], index: number, value: string) => list.map((item, at) => (at === index ? value : item));

/** 画线管理 [合约 - 周期]: local drawings of the chart on screen. */
export function DrawManagerDialog() {
  if (!klineDrawManagerOpen()) return null;
  const rows = () => klineDrawings();
  const contractName = () => {
    const hyper = activeHyperToolbar();
    if (hyper) return `${hyper.symbol()} (Hyperliquid)`;
    try {
      return Core.lookupContract(klineSymbol()).name || klineSymbol();
    } catch {
      return klineSymbol();
    }
  };
  const title = () => `画线管理 [${contractName()} - ${activeHyperToolbar()?.interval() ?? klineHistoryPeriod()}]`;
  const anchorText = (drawing: ReturnType<typeof klineDrawings>[number]) => {
    if (drawing.kind === "hline") return `${drawing.price}`;
    return `${drawing.timeUnix} / ${drawing.price}`;
  };
  return (
    <LightFrame title={title()} width={720} height={480} left={170} top={60} onClose={() => klineDrawManagerOpen.set(false)}>
      <View class="min-h-0 flex-1 px-3 py-2">
        <View class="flex-row border border-[#c0c0c0] bg-white">
          {[
            ["序号", 50],
            ["合约", 90],
            ["周期", 70],
            ["线型", 110],
            ["定位点", 260],
          ].map(([label, width]) => (
            <Text class="border-r border-[#c0c0c0] px-1 py-0.5 text-xs text-black" style={{ width: width as number }}>{label}</Text>
          ))}
        </View>
        <View class="min-h-0 flex-1 border border-t-0 border-[#c0c0c0] bg-white">
          {rows().map((drawing, index) => (
            <View
              class="flex-row border-b border-[#e0e0e0]"
              style={{ backgroundColor: klineSelectedDrawingId() === drawing.id ? "#cde3f7" : "#ffffff" }}
              onPress={() => selectDrawing(drawing.id)}
            >
              <Text class="px-1 py-0.5 text-xs text-black" style={{ width: 50 }}>{String(index + 1)}</Text>
              <Text class="px-1 py-0.5 text-xs text-black" style={{ width: 90 }}>{activeHyperToolbar()?.symbol() ?? klineSymbol().toUpperCase()}</Text>
              <Text class="px-1 py-0.5 text-xs text-black" style={{ width: 70 }}>{activeHyperToolbar()?.interval() ?? klineHistoryPeriod()}</Text>
              <Text class="px-1 py-0.5 text-xs text-black" style={{ width: 110 }}>{(drawing.label || drawing.kind).split(" ")[0]}</Text>
              <Text class="px-1 py-0.5 text-xs text-black" style={{ width: 260 }}>{anchorText(drawing)}</Text>
            </View>
          ))}
        </View>
        <View class="mt-2 flex-row items-center gap-2">
          <View class="border border-[#a0a0a0] bg-[#e1e1e1] px-3 py-1" accessibilityLabel="删除" onPress={() => void removeSelectedDrawing()}>
            <Text class="text-xs text-black">删除</Text>
          </View>
          <View class="border border-[#a0a0a0] bg-[#e1e1e1] px-3 py-1" accessibilityLabel="删除全部" onPress={() => void clearLocalDrawings()}>
            <Text class="text-xs text-black">删除全部</Text>
          </View>
          <View class="flex-1" />
          <View class="border border-[#a0a0a0] bg-[#e1e1e1] px-4 py-1" accessibilityLabel="关闭" onPress={() => klineDrawManagerOpen.set(false)}>
            <Text class="text-xs text-black">关闭</Text>
          </View>
        </View>
      </View>
    </LightFrame>
  );
}
