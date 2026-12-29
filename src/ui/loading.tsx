// SPDX-License-Identifier: GPL-3.0-only
import { View } from "nsh";
import { Canvas, Text } from "./localized";

const SIZE = 32;

/** A turning ring with a line of text, centred in the free space. */
export function Loading(props: { text: string }) {
  return (
    <View class="flex-1 items-center justify-center gap-3 p-6" accessibilityLabel="正在加载">
      <View
        style={{
          width: SIZE,
          height: SIZE,
          animationName: "spin",
          animationDuration: 900,
          animationTimingFunction: "linear",
          animationIterationCount: "infinite",
        }}
      >
        <Canvas
          class="h-full w-full"
          draw={(cx) => {
            const middle = SIZE / 2;
            cx.lineWidth = 3;
            cx.strokeStyle = "#3a3a3a";
            cx.beginPath();
            cx.arc(middle, middle, middle - 3, 0, Math.PI * 2);
            cx.stroke();
            cx.strokeStyle = "#dcdc0a";
            cx.beginPath();
            cx.arc(middle, middle, middle - 3, -Math.PI / 2, 0);
            cx.stroke();
          }}
        />
      </View>
      <Text class="text-sm text-muted-foreground">{props.text}</Text>
    </View>
  );
}
