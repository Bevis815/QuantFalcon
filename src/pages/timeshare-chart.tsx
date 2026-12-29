// SPDX-License-Identifier: GPL-3.0-only
import { computed, effect, pixelRatio, signal, View } from "nsh";
import { Canvas, Text } from "../ui/localized";
import type { CanvasRenderingContext2D } from "nsh";
import { Core } from "quantfalcon-native";
import { klineSymbol, klineTimeshareDays, refreshLatestTimeshare } from "../store";
import { CHART, clipTo, hairline, strokePoints, strokeSegment, type PaneFrame, type PlotPoint } from "./kline-paint";
import {
  beijingMinute,
  cellAt,
  cellX,
  clockText,
  inSession,
  layoutDays,
  PRICE_ROWS,
  timeMarks,
  timeshareScale,
  VOLUME_ROWS,
  volumeStep,
  type MinutePoint,
} from "./timeshare-geom";

const PAD = 52;
const TITLE_H = 18;
const AXIS_H = 24;
const PAST_DAY = "#282828";
const LABEL_DOWN = "#00dc00";
const REFRESH_MS = 10000;

const plot = signal({ width: 0, height: 0 });
const hover = signal<{ day: number; cell: number; y: number } | null>(null);
const nowMinute = signal(0);

const contract = computed(() => {
  const symbol = klineSymbol();
  if (!symbol) return null;
  try {
    return Core.lookupContract(symbol);
  } catch {
    return null;
  }
});

const decimals = () => {
  const digits = Number(contract()?.decimal);
  return Number.isFinite(digits) && digits >= 0 ? digits : 1;
};

const days = computed(() => {
  const rows = klineTimeshareDays();
  nowMinute();
  return layoutDays(rows, contract()?.market ?? "", Date.now() / 1000);
});
const scale = computed(() => timeshareScale(days()));

const areas = computed(() => {
  const width = Math.max(0, plot().width - PAD * 2);
  const height = Math.max(0, plot().height - AXIS_H);
  const split = Math.round((height * 2) / 3);
  return { width, height, split };
});

const priceY = (price: number) => {
  const { split } = areas();
  const { center, span } = scale();
  return split / 2 - ((price - center) / span) * (split / 2);
};

const volumeY = (share: number) => {
  const { height, split } = areas();
  return height - share * (height - split);
};

const interestShare = (value: number) => {
  const { interestLow, interestHigh } = scale();
  return interestHigh > interestLow ? (value - interestLow) / (interestHigh - interestLow) : 0.5;
};

function band(cx: CanvasRenderingContext2D, color: string, y: number, pixels: number, px: number) {
  cx.fillStyle = color;
  cx.fillRect(PAD, (Math.floor(y / px + 1e-6) - Math.floor(pixels / 2)) * px, areas().width, pixels * px);
}

function curves(pick: (point: MinutePoint) => number | null): PlotPoint[][] {
  const all = days();
  const { width } = areas();
  return all.map((day, index) => {
    const line: PlotPoint[] = [];
    day.points.forEach((point, cell) => {
      const y = point ? pick(point) : null;
      if (y != null) line.push({ x: PAD + cellX(all, index, cell, width), y });
    });
    return line;
  });
}

function paint(cx: CanvasRenderingContext2D) {
  const { width, height, split } = areas();
  const all = days();
  if (width <= 0 || height <= 0 || all.length === 0) return;
  const px = 1 / (pixelRatio() || 1);
  const right = PAD + width;
  const past = (width * (all.length - 1)) / all.length;
  if (past > 0) {
    cx.fillStyle = PAST_DAY;
    cx.fillRect(PAD, 0, past, height);
  }

  for (let row = 1; row < PRICE_ROWS; row += 1) {
    if (row === PRICE_ROWS / 2) continue;
    const y = hairline((split * row) / PRICE_ROWS, px);
    strokeSegment(cx, CHART.grid, px, PAD, y, right, y);
  }
  band(cx, CHART.grid, split / 2, 3, px);
  for (let row = 1; row < VOLUME_ROWS; row += 1) {
    const y = hairline(volumeY(row / VOLUME_ROWS), px);
    strokeSegment(cx, CHART.grid, px, PAD, y, right, y);
  }
  for (const mark of timeMarks(all, width).slice(1)) {
    const x = hairline(PAD + mark.x, px);
    strokeSegment(cx, CHART.grid, px, x, 0, x, height);
  }

  const lower: PaneFrame = { left: PAD, top: split, width, height: height - split, right, px };
  clipTo(cx, lower, () => {
    const top = scale().volumeTop;
    cx.strokeStyle = CHART.yellow;
    cx.lineWidth = px;
    cx.beginPath();
    all.forEach((day, index) => day.points.forEach((point, cell) => {
      if (!point || point.volume <= 0) return;
      const x = hairline(PAD + cellX(all, index, cell, width), px);
      cx.moveTo(x, height);
      cx.lineTo(x, volumeY(point.volume / top));
    }));
    cx.stroke();
    for (const line of curves((point) => (point.interest > 0 ? volumeY(interestShare(point.interest)) : null))) {
      strokePoints(cx, line, CHART.line, px);
    }
  });

  clipTo(cx, { left: PAD, top: 0, width, height: split, right, px }, () => {
    for (const line of curves((point) => priceY(point.price))) strokePoints(cx, line, CHART.line, px);
    for (const line of curves((point) => (point.average > 0 ? priceY(point.average) : null))) {
      strokePoints(cx, line, CHART.yellow, px);
    }
  });

  band(cx, CHART.border, split, 2, px);
  const top = hairline(0, px);
  const bottom = hairline(height - px, px);
  strokeSegment(cx, CHART.border, px, 0, top, right, top);
  strokeSegment(cx, CHART.border, px, PAD, bottom, right, bottom);
  for (const edge of [PAD, right]) {
    const x = hairline(edge, px);
    strokeSegment(cx, CHART.border, px, x, 0, x, height);
  }
}

interface Label {
  y: number;
  left: string;
  right: string;
  color: string;
}

const labels = computed((): Label[] => {
  const { height, split } = areas();
  if (height <= 0 || days().length === 0) return [];
  const { center, span, volumeTop, interestLow, interestHigh } = scale();
  const rows: Label[] = [];
  for (let row = 0; row <= PRICE_ROWS; row += 1) {
    const change = span * (1 - (2 * row) / PRICE_ROWS);
    const sign = change > 0 ? "+" : change < 0 ? "-" : "";
    const middle = row === PRICE_ROWS / 2;
    rows.push({
      // The top label hangs below its line, the others are centred on theirs.
      y: row === 0 ? 7 : (split * row) / PRICE_ROWS,
      left: (middle ? center : center + change).toFixed(decimals()),
      right: middle ? "0.00%" : `${sign}${((Math.abs(change) / center) * 100).toFixed(2)}%`,
      color: middle ? "#ffffff" : change > 0 ? CHART.up : LABEL_DOWN,
    });
  }
  for (let row = 1; row < VOLUME_ROWS; row += 1) {
    const share = row / VOLUME_ROWS;
    rows.push({
      y: volumeY(share),
      left: String(Math.round(volumeStep(volumeTop) * row)),
      right: interestHigh > 0 ? String(Math.round(interestLow + (interestHigh - interestLow) * share)) : "",
      color: CHART.label,
    });
  }
  return rows;
});

const TAG = "absolute border border-[#f0f0f0] bg-[#000000] px-1 text-xs text-[#f0f0f0]";

function Cross() {
  const lines = computed(() => {
    const at = hover();
    const all = days();
    const day = at ? all[at.day] : undefined;
    if (!at || !day) return null;
    const { width, height, split } = areas();
    const { center, span, volumeTop, interestLow, interestHigh } = scale();
    const inPrice = at.y <= split;
    const change = span * (1 - (2 * at.y) / split);
    const share = (height - at.y) / Math.max(1, height - split);
    const date = day.date.slice(5).replace("-", "/");
    return {
      x: PAD + cellX(all, at.day, at.cell, width),
      y: at.y,
      left: inPrice ? (center + change).toFixed(decimals()) : String(Math.round(volumeTop * share)),
      right: inPrice
        ? `${change >= 0 ? "+" : "-"}${((Math.abs(change) / center) * 100).toFixed(2)}%`
        : interestHigh > 0 ? String(Math.round(interestLow + (interestHigh - interestLow) * share)) : "",
      time: `${date} ${clockText(day.minutes[at.cell] ?? 0)}`,
    };
  });
  return (
    <>
      <If when={lines() != null}>
        <View class="absolute inset-0" style={{ pointerEvents: "none" }}>
          <View class="absolute top-0 w-px bg-[#d0d0d0]" style={{ left: lines()?.x ?? 0, height: areas().height }} />
          <View class="absolute h-px bg-[#d0d0d0]" style={{ left: PAD, top: lines()?.y ?? 0, width: areas().width }} />
          <View class="absolute left-0 flex-row justify-end" style={{ top: (lines()?.y ?? 0) - 8, width: PAD - 1 }}>
            <Text class={TAG.replace("absolute ", "")}>{lines()?.left ?? ""}</Text>
          </View>
          {lines()?.right ? (
            <Text class={TAG} style={{ left: PAD + areas().width + 1, top: (lines()?.y ?? 0) - 8 }}>{lines()?.right ?? ""}</Text>
          ) : null}
          <Text class={TAG} style={{ left: Math.min(lines()?.x ?? 0, PAD + areas().width - 84), top: areas().height + 1 }}>
            {lines()?.time ?? ""}
          </Text>
        </View>
      </If>
    </>
  );
}

export function TimeshareChart() {
  effect(() => {
    let since = 0;
    const timer = setInterval(() => {
      const now = Date.now() / 1000;
      nowMinute.set(beijingMinute(now));
      since += 1000;
      const latest = days()[days().length - 1];
      if (since < REFRESH_MS || !latest || !inSession(latest, now)) return;
      since = 0;
      void refreshLatestTimeshare();
    }, 1000);
    return () => clearInterval(timer);
  });
  return (
    <View class="min-h-0 flex-1 flex-col bg-[#000000]">
      <View class="shrink-0 flex-row items-center overflow-hidden pl-2" style={{ height: TITLE_H }}>
        <Text class="text-xs text-[#d0d0d0]">{contract()?.name || klineSymbol().toUpperCase()}</Text>
        {contract()?.isMainContract ? <Text class="self-start text-[9px] text-[#ff3c3c]">M</Text> : null}
        <Text class="text-xs text-[#d0d0d0]">{`(${contract()?.market || ""} ${klineSymbol().toUpperCase()})   日窗`}</Text>
      </View>
      <View
        class="relative min-h-0 flex-1"
        accessibilityLabel="历史分时价格曲线"
        onLayout={(event) => plot.set({ width: event.bounds.size.width, height: event.bounds.size.height })}
        onMouseMove={(event) => {
          const at = cellAt(days(), event.position.x - PAD, areas().width);
          hover.set(at && event.position.y <= areas().height ? { ...at, y: event.position.y } : null);
        }}
        onMouseLeave={() => hover.set(null)}
      >
        <Canvas class="absolute inset-0" style={{ pointerEvents: "none" }} accessibilityLabel="历史分时画布" draw={paint} />
        {labels().map((label) => (
          <>
            <View class="absolute left-0 flex-row justify-end" style={{ top: label.y - 8, width: PAD - 3, pointerEvents: "none" }}>
              <Text class="text-xs font-bold" style={{ color: label.color }}>{label.left}</Text>
            </View>
            <Text class="absolute text-xs font-bold" style={{ left: PAD + areas().width + 3, top: label.y - 8, color: label.color, pointerEvents: "none" }}>
              {label.right}
            </Text>
          </>
        ))}
        <Text class="absolute bg-[#000000] px-0.5 text-xs text-[#dcdc0a]" style={{ left: PAD + 1, top: areas().split + 2, pointerEvents: "none" }}>CJL</Text>
        {timeMarks(days(), areas().width).map((mark) => (
          <Text class="absolute text-xs text-[#808080]" style={{ left: PAD + mark.x, top: areas().height + 2, pointerEvents: "none" }}>{mark.text}</Text>
        ))}
        <Cross />
      </View>
    </View>
  );
}
