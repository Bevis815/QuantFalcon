// SPDX-License-Identifier: GPL-3.0-only
import { computed, effect, pixelRatio, signal, untracked, View } from "nsh";
import { Canvas, Text } from "../ui/localized";
import type { CanvasRenderingContext2D, CanvasSize } from "nsh";
import { Core, type FormulaLineDto, type HistoryBarDto } from "quantfalcon-native";
import { bandCenterX, priceToY } from "../chart-geom";
import { historyTickRows, klineSymbol, liveQuoteTick } from "../store";
import {
  chartTitleText,
  contractCode,
  MenuName,
  PeriodMenu,
  popupColumns,
  popupHeight,
  tickMenu,
  TitleParts,
  TitlePeriod,
  TitlePopup,
  type TitlePart,
} from "./chart-title";
import { openCommonIndex } from "./indicator-dialogs";
import {
  axisText,
  CHART,
  clipTo,
  formulaLineColor,
  formulaStick,
  hairline,
  mainPriceTicks,
  paintFormulas,
  paintGridRows,
  paintText,
  strokePoints,
  strokeSegment,
  studyTicks,
  type FormulaView,
  type PaneFrame,
  type PlotPoint,
} from "./kline-paint";
import {
  formulaParamOverrides,
  klineStudyTarget,
  reloadTickStudies,
  replaceChartStudy,
  tickMainStudy,
  tickMenuNames,
  tickStudyLines,
  tickSubStudy,
} from "./kline-studies";

const AXIS_W = 62;
const RIGHT_PAD = 8;
const AXIS_H = 20;
const SUB_TITLE_H = 18;
const TITLE_H = 20;
const STUDY_H = 18;
const AREA_FILL = "#363636";
const PRICE_LINE = "#e7e7e7";
export type TickPoint = {
  index: number;
  time: string;
  timeUnix: number;
  price: number;
  volume: number;
  openInterest: number;
  side: "上涨" | "下跌";
};

/** Cumulative totals become per-tick volumes when nearly every value only grows. */
export function tickTradeVolumes(volumes: number[]): number[] {
  if (volumes.length < 2) return volumes;
  let rising = 0;
  for (let index = 1; index < volumes.length; index += 1) {
    if (volumes[index] >= volumes[index - 1]) rising += 1;
  }
  if (rising / (volumes.length - 1) <= 0.9) return volumes;
  // The newest tick takes its total from the quote, which can be ahead of the ticks that follow it, and a total can be
  // missing. Only a total that stays far below the ones before it starts a new trading day.
  let total = volumes[0];
  return volumes.map((volume, index) => {
    if (index === 0 || !(volume > 0)) return 0;
    const next = volumes[index + 1] ?? volume;
    if (volume < total / 2 && next < total / 2) {
      total = volume;
      return volume;
    }
    const traded = Math.max(0, volume - total);
    total = Math.max(total, volume);
    return traded;
  });
}

/** Tick rows with a usable price, in time order. */
export function tickSeries(): TickPoint[] {
  const rows = historyTickRows();
  const volumes = tickTradeVolumes(rows.map((row) => Number(row.volume)));
  const points: TickPoint[] = [];
  let previous = Number.NaN;
  for (let index = 0; index < rows.length; index += 1) {
    const row = rows[index];
    const price = Number(row.price);
    if (!Number.isFinite(price) || price <= 0) continue;
    points.push({
      index: points.length,
      time: row.time || "",
      timeUnix: timeSeconds(row.time || "") || 0,
      price,
      volume: volumes[index] ?? 0,
      openInterest: Number(row.openInterest),
      side: price < previous ? "下跌" : "上涨",
    });
    previous = price;
  }
  return points;
}

function timeSeconds(text: string): number {
  const ms = Date.parse(`${text.replace(" ", "T")}+08:00`);
  return Number.isFinite(ms) ? Math.floor(ms / 1000) : Number.NaN;
}

/** The yellow time span at the bottom left of the main pane (`4分钟`). */
export function tickDurationText(points: TickPoint[]): string {
  if (points.length === 0) return "";
  const first = points[0].time;
  const last = points[points.length - 1].time;
  if (!first || !last) return "";
  if (first.slice(0, 10) === last.slice(0, 10)) {
    const start = timeSeconds(first);
    const end = timeSeconds(last);
    if (!Number.isFinite(start) || !Number.isFinite(end)) return "";
    return `${Math.max(1, Math.round((end - start) / 60))}分钟`;
  }
  const startDay = Date.parse(`${first.slice(0, 10)}T00:00:00Z`);
  const endDay = Date.parse(`${last.slice(0, 10)}T00:00:00Z`);
  if (!Number.isFinite(startDay) || !Number.isFinite(endDay)) return "";
  return `${Math.max(1, Math.round((endDay - startDay) / 86400000) + 1)}天`;
}

type TickPaint = {
  /** Decimals of the price. */
  decimals: number;
  points: TickPoint[];
  main: FormulaView[];
  sub: FormulaView[] | null;
  duration: string;
};

/** A formula's lines over every tick on screen. */
function tickViews(lines: FormulaLineDto[] | undefined): FormulaView[] {
  return (lines ?? []).map((line, index) => {
    const segments: FormulaView["segments"] = [];
    for (let at = 0; at + 3 < line.segments.length; at += 4) {
      segments.push({ x1: line.segments[at], y1: line.segments[at + 1], x2: line.segments[at + 2], y2: line.segments[at + 3] });
    }
    return {
      line,
      color: formulaLineColor(line, index),
      values: line.values,
      from: line.stickFrom,
      to: line.stickTo,
      colors: line.colors,
      texts: line.texts,
      segments,
    };
  });
}

/** Ticks as the bars the formula painter works on. */
function tickBars(points: TickPoint[]): HistoryBarDto[] {
  return points.map(({ time, timeUnix, price, volume, openInterest }) => ({
    timeUnix,
    time,
    open: "",
    high: "",
    low: "",
    close: "",
    volume: "",
    openValue: price,
    highValue: price,
    lowValue: price,
    closeValue: price,
    volumeValue: volume,
    openInterest: "",
    openInterestValue: openInterest,
    settlementValue: 0,
  }));
}

/** Lowest and highest value a pane has to show. */
function viewRange(views: FormulaView[]): [number, number] {
  let low = Number.POSITIVE_INFINITY;
  let high = Number.NEGATIVE_INFINITY;
  const add = (value: number) => {
    if (!Number.isFinite(value)) return;
    if (value < low) low = value;
    if (value > high) high = value;
  };
  for (const view of views) {
    view.segments.forEach((segment) => [segment.y1, segment.y2].forEach(add));
    if (view.line.nodraw) continue;
    view.values.forEach(add);
    if (formulaStick(view.line.style)) add(0);
  }
  return [low, high];
}

/** Top of the pane below the price, and its height. */
function subPane(height: number) {
  const subH = Math.min(180, Math.max(96, Math.round(height * 0.24)));
  return { top: height - AXIS_H - subH, height: subH };
}

function frame(px: number, left: number, top: number, width: number, height: number): PaneFrame {
  const right = left + width;
  return { left, top, width: Math.max(1, width), height: Math.max(1, height), right, px };
}

function paintTick(cx: CanvasRenderingContext2D, size: CanvasSize, data: TickPaint) {
  const { width, height } = size;
  const points = data.points;
  if (width <= 0 || height <= 0 || points.length === 0) return;
  const px = 1 / (pixelRatio() || 1);
  const plotW = Math.max(1, width - AXIS_W - RIGHT_PAD);
  const { top: subTop, height: subH } = subPane(height);
  const mainH = Math.max(40, subTop);
  const main = frame(px, AXIS_W, 0, plotW, mainH);
  const sub = frame(px, AXIS_W, subTop + SUB_TITLE_H, plotW, subH - SUB_TITLE_H);
  const count = points.length;
  const bars = tickBars(points);
  const xAt = (index: number) => main.left + bandCenterX(index, count, main.width);

  // Main pane: prices and the chosen indicator.
  let [low, high] = viewRange(data.main);
  for (let index = 0; index < count; index += 1) {
    const price = points[index].price;
    if (price < low) low = price;
    if (price > high) high = price;
  }
  const range = high - low || Math.max(1, high * 0.001);
  const domain: [number, number] = [low - range * 0.05, high + range * 0.05];
  const yOf = (value: number) => main.top + priceToY(value, main.height, domain[0], domain[1]);

  const gridValues = mainPriceTicks(low, high);
  paintGridRows(cx, main, gridValues.map(yOf));
  for (const value of gridValues) paintText(cx, value.toFixed(data.decimals), AXIS_W - 6, yOf(value), CHART.label, "right");

  clipTo(cx, main, () => {
    // Gray area under the price line.
    cx.beginPath();
    cx.moveTo(xAt(0), main.top + main.height);
    for (let index = 0; index < count; index += 1) cx.lineTo(xAt(index), yOf(points[index].price));
    cx.lineTo(xAt(count - 1), main.top + main.height);
    cx.closePath();
    cx.fillStyle = AREA_FILL;
    cx.fill();

    const priceLine: PlotPoint[] = points.map((point) => ({ x: xAt(point.index), y: yOf(point.price) }));
    strokePoints(cx, priceLine, PRICE_LINE, px * 1.2);

    paintFormulas(cx, main, data.main, bars, domain, false);
  });
  if (data.duration) paintText(cx, data.duration, main.left + 4, main.top + main.height - 10, CHART.yellow, "left");

  // Pane borders and the left axis line.
  strokeSegment(cx, CHART.border, px, 0, hairline(main.top, px), width, hairline(main.top, px));
  strokeSegment(cx, CHART.border, px, 0, hairline(subTop, px), width, hairline(subTop, px));
  strokeSegment(cx, CHART.border, px, hairline(AXIS_W, px), 0, hairline(AXIS_W, px), height);

  if (data.sub) {
    const [least, most] = viewRange(data.sub);
    const gap = (most - least) * 0.05 || 1;
    const range: [number, number] = Number.isFinite(least) ? [least - gap, most + gap] : [0, 1];
    const ticks = studyTicks(range[0], range[1]);
    const rowOf = (value: number) => sub.top + priceToY(value, sub.height, range[0], range[1]);
    paintGridRows(cx, sub, ticks.map(rowOf));
    for (const value of ticks) paintText(cx, tickAxisText(value, data.decimals), AXIS_W - 6, rowOf(value), CHART.label, "right");
    clipTo(cx, sub, () => paintFormulas(cx, sub, data.sub ?? [], bars, range, true));
  } else {
    paintVolumePane(cx, sub, points, xAt, px, data.decimals);
  }

  // Time axis: one label per minute, skipping crowded ones.
  const axisY = height - AXIS_H / 2;
  let lastX = Number.NEGATIVE_INFINITY;
  for (let index = 0; index < count; index += 1) {
    const time = points[index].time;
    if (time.length < 16) continue;
    const minute = time.slice(11, 16);
    const previousMinute = index > 0 ? points[index - 1].time.slice(11, 16) : "";
    if (minute === previousMinute) continue;
    const x = xAt(index);
    if (x - lastX < 64) continue;
    paintText(cx, minute, x, axisY, CHART.label, "center");
    lastX = x;
  }
}

/** The lower axis of the Tick chart carries the decimals of the price: whole numbers for most futures. */
function tickAxisText(value: number, decimals: number): string {
  const small = value !== 0 && Math.abs(value) < 1;
  return small || Math.abs(value) >= 100000 ? axisText(value, decimals) : value.toFixed(decimals);
}

/** CJL: volume columns and the open interest line. */
function paintVolumePane(cx: CanvasRenderingContext2D, sub: PaneFrame, points: TickPoint[], xAt: (index: number) => number, px: number, decimals: number) {
  const count = points.length;
  // Volume bars, one physical column per pixel.
  let peak = 0;
  for (const point of points) if (Number.isFinite(point.volume) && point.volume > peak) peak = point.volume;
  const top = Math.max(1, peak) * 1.08;
  const ticks = studyTicks(0, top).filter((value) => value > 0);
  const rowOf = (value: number) => sub.top + priceToY(value, sub.height, 0, top);
  paintGridRows(cx, sub, ticks.map(rowOf));
  const columns = Math.max(1, Math.floor(sub.width / px));
  const slots: { volume: number; side: string }[] = Array.from({ length: columns }, () => ({ volume: 0, side: "上涨" }));
  for (let index = 0; index < count; index += 1) {
    const point = points[index];
    if (!(point.volume > 0)) continue;
    const column = Math.min(columns - 1, Math.max(0, Math.floor(((index + 0.5) / count) * columns)));
    const slot = slots[column];
    slot.side = point.side;
    if (point.volume > slot.volume) slot.volume = point.volume;
  }
  clipTo(cx, sub, () => {
    for (let column = 0; column < columns; column += 1) {
      const slot = slots[column];
      if (!(slot.volume > 0)) continue;
      const barH = Math.max(px, (slot.volume / top) * sub.height);
      const x = sub.left + column * px;
      cx.fillStyle = slot.side === "下跌" ? CHART.down : CHART.up;
      cx.fillRect(x, sub.top + sub.height - barH, px, barH);
    }
    // Open interest line in the upper half, as the CJL pane of the K-line chart.
    const oiValues = points.map((point) => point.openInterest).filter((value) => Number.isFinite(value) && value > 0);
    if (oiValues.length >= 2) {
      const oiLow = Math.min(...oiValues);
      const oiHigh = Math.max(...oiValues);
      const upperTop = sub.top + 4;
      const upperHeight = Math.max(10, sub.height * 0.5);
      const oiY = (value: number) =>
        upperTop + priceToY(value, upperHeight, oiLow, oiHigh);
      const line: PlotPoint[] = [];
      for (let index = 0; index < count; index += 1) {
        const value = points[index].openInterest;
        if (Number.isFinite(value) && value > 0) line.push({ x: xAt(index), y: oiY(value) });
      }
      strokePoints(cx, line, CHART.line, px);
    }
  });
  for (const value of ticks) paintText(cx, tickAxisText(value, decimals), AXIS_W - 6, rowOf(value), CHART.label, "right");
  paintText(cx, "0", AXIS_W - 6, sub.top + sub.height - 7, CHART.label, "right");
}

function fixedText(value: string | undefined): string {
  const number = Number(value);
  return Number.isFinite(number) && number > 0 ? number.toFixed(2) : "----";
}

/** Values of an indicator's lines on the newest tick, as its title shows them. */
function studyParts(lines: FormulaLineDto[] | undefined, digits: number): TitlePart[] {
  return (lines ?? []).flatMap((line, index) => {
    if (!line.output || line.style.startsWith("SOUND:") || line.name === "输出") return [];
    const value = line.values[line.values.length - 1];
    return [{ text: `${line.name} ${Number.isFinite(value) ? value.toFixed(digits) : "----"}`, color: formulaLineColor(line, index) }];
  });
}

/** The Tick chart: a gray-filled price line, an indicator over it, a pane below and the time axis. */
export function TickChart() {
  const height = signal(0);
  const quote = computed(() => {
    liveQuoteTick();
    try {
      return Core.lookupContract(klineSymbol());
    } catch {
      return null;
    }
  });
  const points = computed(() => tickSeries());
  effect(() => {
    const ticks = points().map(({ timeUnix, price, volume, openInterest }) => ({ timeUnix, price, volume, openInterest, flag: 0 }));
    tickMainStudy();
    tickSubStudy();
    formulaParamOverrides();
    untracked(() => void reloadTickStudies(ticks));
  });
  const decimals = () => {
    const digits = Number(quote()?.decimal);
    return Number.isFinite(digits) && digits >= 0 ? digits : 1;
  };
  const lastPrice = () => points()[points().length - 1]?.price ?? Number.NaN;
  // Lines of the previous tick count wait for the run that is on its way.
  const linesOf = (name: string) => tickStudyLines()[name]?.filter((line) => line.values.length <= points().length);
  const paintData = (): TickPaint => ({
    points: points(),
    main: tickViews(linesOf(tickMainStudy())),
    sub: tickSubStudy() === "CJL" ? null : tickViews(linesOf(tickSubStudy())),
    duration: tickDurationText(points()),
    decimals: decimals(),
  });
  const volumeParts = (): TitlePart[] => {
    const total = points().reduce((sum, point) => sum + (Number.isFinite(point.volume) ? point.volume : 0), 0);
    const interest = [...points()].reverse().find((point) => point.openInterest > 0)?.openInterest;
    const shown = (live: string | undefined, own: number | undefined) =>
      fixedText(live) === "----" ? fixedText(String(own ?? "")) : fixedText(live);
    return [
      { text: "成交量", color: "#c0c0c0" },
      { text: shown(quote()?.volume, total), color: "#ffffff" },
      { text: "持仓量", color: "#c0c0c0" },
      { text: shown(quote()?.openInterest, interest), color: "#ffffff" },
    ];
  };
  const choose = (pane: "main" | "sub", name: string) => {
    tickMenu.set(null);
    if (name !== ">>>") {
      void replaceChartStudy(name, pane === "main" ? "main" : 0);
      return;
    }
    klineStudyTarget.set(pane === "main" ? "main" : 0);
    openCommonIndex(pane === "main" ? "趋势分析" : "摆动分析");
  };
  const menuItems = (pane: "main" | "sub") => [...tickMenuNames(pane), ">>>"];
  return (
    <View class="relative min-h-0 flex-1 flex-col bg-background">
      <View class="flex-row items-center gap-2 px-2" style={{ height: TITLE_H }}>
        <Text class="text-xs text-[#d0d0d0]">{chartTitleText(quote(), contractCode(quote(), klineSymbol()))}</Text>
        <TitlePeriod />
      </View>
      <View class="flex-row items-center gap-3 overflow-hidden px-2" style={{ height: STUDY_H }}>
        <View accessibilityLabel="Tick主图指标菜单" class="active:bg-[#303030]" onPress={() => tickMenu.set("main")}>
          <MenuName text={() => "CLOSE"} />
        </View>
        <Text class="text-xs text-[#ffffff]">{Number.isFinite(lastPrice()) ? lastPrice().toFixed(decimals()) : "----"}</Text>
        {tickMainStudy() !== "CLOSE" ? <Text class="text-xs" style={{ color: CHART.yellow }}>{tickMainStudy()}</Text> : null}
        <TitleParts parts={() => studyParts(linesOf(tickMainStudy()), Math.max(2, decimals()))} />
      </View>
      <View class="relative min-h-0 flex-1" onLayout={(event) => height.set(event.bounds.size.height)}>
        <Canvas
          class="absolute inset-0"
          accessibilityLabel="Tick图"
          draw={(cx, size) => paintTick(cx, size, paintData())}
        />
        <View class="absolute right-0 flex-row items-center gap-2 overflow-hidden" style={{ left: AXIS_W + 4, top: subPane(height()).top + 1, height: SUB_TITLE_H }}>
          <View accessibilityLabel="Tick副图指标菜单" class="active:bg-[#303030]" onPress={() => tickMenu.set("sub")}>
            <MenuName text={() => tickSubStudy()} />
          </View>
          <TitleParts parts={() => (tickSubStudy() === "CJL" ? volumeParts() : studyParts(linesOf(tickSubStudy()), 2))} />
        </View>
      </View>
      <PeriodMenu top={TITLE_H} />
      {(["main", "sub"] as const).map((pane) =>
        tickMenu() === pane ? (
          <TitlePopup
            name="指标菜单"
            columns={popupColumns(menuItems(pane))}
            left={pane === "main" ? 8 : AXIS_W}
            top={pane === "main" ? TITLE_H + STUDY_H : Math.max(0, TITLE_H + STUDY_H + subPane(height()).top - popupHeight(menuItems(pane)))}
            on={(name) => name === (pane === "main" ? tickMainStudy() : tickSubStudy())}
            label={(name) => (name === ">>>" ? "更多指标" : `切换指标 ${name}`)}
            onChoose={(name) => choose(pane, name)}
            onClose={() => tickMenu.set(null)}
          />
        ) : null,
      )}
    </View>
  );
}
