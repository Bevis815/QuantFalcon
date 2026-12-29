// SPDX-License-Identifier: GPL-3.0-only
import { signal, View } from "nsh";
import { Canvas, Text } from "../ui/localized";
import { klineHistoryPeriod, loadLocalHistory, setHistoryPeriod } from "../store";
import { klineChartPage } from "./kline-chart-state";
import { CHART } from "./kline-paint";

export type TitlePart = { text: string; color: string };

type TitleQuote = { name: string; nameId: string; market: string } | null;

/** A contract's code in its exchange's own case. Contracts from abroad go by their 合约代码. */
export function contractCode(quote: TitleQuote, symbol: string): string {
  const market = (quote?.market ?? "").toUpperCase();
  if (["DCE", "SHFE", "INE", "GFEX"].includes(market)) return symbol.toLowerCase();
  if (["", "CZCE", "CFFEX", "SHSE", "SZSE"].includes(market)) return symbol.toUpperCase();
  return quote?.nameId || symbol.toUpperCase();
}

export function chartTitleText(quote: TitleQuote, code: string): string {
  return `${quote?.name ?? ""}(${quote?.market ?? ""} ${code})`;
}

/** The red mark of a contract whose quotes come late. */
export function DelayBadge() {
  return <Text class="bg-[#d02020] px-1 text-[10px] text-white">延时</Text>;
}

/** An indicator's name and the thin chevron that opens its menu. */
export function MenuName(props: { text: () => string }) {
  return (
    <View class="flex-row items-center gap-0.5">
      <Text class="text-xs" style={{ color: CHART.yellow }}>{props.text()}</Text>
      <Canvas
        style={{ width: 9, height: 6, pointerEvents: "none" }}
        draw={(cx) => {
          cx.strokeStyle = CHART.yellow;
          cx.lineWidth = 1;
          cx.beginPath();
          cx.moveTo(0.5, 1);
          cx.lineTo(4.5, 5);
          cx.lineTo(8.5, 1);
          cx.stroke();
        }}
      />
    </View>
  );
}

export function TitleParts(props: { parts: () => TitlePart[] }) {
  return (
    <>
      {props.parts().map((part) => (
        <Text class="text-xs" style={{ color: part.color }}>{part.text}</Text>
      ))}
    </>
  );
}

export const POPUP_ROW_H = 18;
const POPUP_ROWS = 8;

export function popupColumns(items: string[]): string[][] {
  return Array.from({ length: Math.ceil(items.length / POPUP_ROWS) }, (_, column) =>
    items.slice(column * POPUP_ROWS, (column + 1) * POPUP_ROWS),
  );
}

export function popupHeight(items: string[]): number {
  return Math.min(items.length, POPUP_ROWS) * POPUP_ROW_H + 6;
}

/** The light popup of the chart titles: columns of names beside a blue strip. A press beside it closes it. */
export function TitlePopup(props: {
  name: string;
  columns: string[][];
  left: number;
  top: number;
  on: (item: string) => boolean;
  label: (item: string) => string;
  text?: (item: string) => string;
  onChoose: (item: string) => void;
  onClose: () => void;
}) {
  return (
    <View class="absolute inset-0 z-50" accessibilityLabel={`关闭${props.name}`} onPress={props.onClose}>
      <View class="absolute flex-row border border-[#a0a0a0] bg-[#f0f0f0]" style={{ left: props.left, top: props.top }}>
        <View class="w-4 bg-[#a8c4e0]" />
        {props.columns.map((column) => (
          <View class="min-w-24 py-0.5">
            {column.map((item) => (
              <View
                class="justify-center px-2 hover:bg-[#c4dcf4] active:bg-[#9cc4ec]"
                style={{ height: POPUP_ROW_H }}
                accessibilityLabel={props.label(item)}
                onPress={() => props.onChoose(item)}
              >
                <Text class={`text-xs ${props.on(item) ? "text-[#0050c0]" : "text-black"}`}>{props.text ? props.text(item) : item}</Text>
              </View>
            ))}
          </View>
        ))}
      </View>
    </View>
  );
}

const PERIOD_COLUMNS = [
  ["1分钟", "3分钟", "5分钟", "10分钟", "15分钟", "30分钟", "1小时", "2小时"],
  ["3小时", "4小时", "日线", "周线", "月线"],
];
const periodOf = (item: string) => (item === "1小时" ? "60分钟" : item);

const periodMenuLeft = signal<number | null>(null);

export function TitlePeriod() {
  const at = signal(0);
  return (
    <View
      accessibilityLabel="切换周期"
      class="px-1 hover:bg-[#303030] active:bg-[#505050]"
      onLayout={(event) => at.set(event.bounds.origin.x)}
      onPress={() => periodMenuLeft.set(periodMenuLeft() == null ? at() : null)}
    >
      <Text class="text-xs text-[#d0d0d0]">{klineHistoryPeriod() === "Tick" ? "TICK" : klineHistoryPeriod()}</Text>
    </View>
  );
}

/** The pane of the Tick chart whose indicator popup is open. */
export const tickMenu = signal<"main" | "sub" | null>(null);

/** Closes the popups of the chart titles. True when one was open. */
export function closeTitlePopups(): boolean {
  if (periodMenuLeft() == null && tickMenu() == null) return false;
  periodMenuLeft.set(null);
  tickMenu.set(null);
  return true;
}

/** The popup of `TitlePeriod`. It lies over the whole chart, so the chart mounts it. */
export function PeriodMenu(props: { top: number }) {
  return (
    <>
      {periodMenuLeft() != null ? (
        <TitlePopup
          name="周期菜单"
          columns={PERIOD_COLUMNS}
          left={periodMenuLeft() ?? 0}
          top={props.top}
          on={(item) => klineHistoryPeriod() === periodOf(item)}
          label={(item) => `切换到${item}`}
          onChoose={(item) => {
            periodMenuLeft.set(null);
            setHistoryPeriod(periodOf(item));
            klineChartPage.set("K线图");
            void loadLocalHistory();
          }}
          onClose={() => periodMenuLeft.set(null)}
        />
      ) : null}
    </>
  );
}
