// SPDX-License-Identifier: GPL-3.0-only
import { View } from "nsh";
import { Text } from "./localized";

export function ToolbarLabel(props: {
  label: string;
  class?: string;
  accessibilityLabel?: string;
  onPress?: () => void;
}) {
  return (
    <View
      class="h-6 flex-row items-center justify-center px-1"
      accessibilityLabel={props.accessibilityLabel}
      onPress={props.onPress}
    >
      <Text class={props.class ?? "text-xs text-foreground"}>{props.label}</Text>
    </View>
  );
}
