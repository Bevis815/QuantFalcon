// SPDX-License-Identifier: GPL-3.0-only
import { View } from "nsh";
import { Text } from "./localized";

export function Empty(props: { title: string; detail: string }) {
  return (
    <View class="flex-1 items-center justify-center gap-2 p-6">
      <Text class="text-base text-foreground">{props.title}</Text>
      <Text class="text-sm text-muted-foreground">{props.detail}</Text>
    </View>
  );
}
