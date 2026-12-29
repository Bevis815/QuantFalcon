// SPDX-License-Identifier: GPL-3.0-only
import { View } from "nsh";
import { Text } from "./localized";

export function Badge(props: { label: string; tone?: "muted" | "warn" }) {
  return (
    <View
      class={`h-6 flex-row items-center justify-center rounded-(--radius) px-2 ${
        props.tone === "warn" ? "bg-warn/15" : "bg-muted"
      }`}
    >
      <Text class={`text-xs ${props.tone === "warn" ? "text-warn" : "text-muted-foreground"}`}>
        {props.label}
      </Text>
    </View>
  );
}
