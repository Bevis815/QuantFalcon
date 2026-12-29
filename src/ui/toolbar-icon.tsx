// SPDX-License-Identifier: GPL-3.0-only
import { Image, View } from "nsh";
import { Text } from "./localized";
import type { ImageAsset } from "nsh";
import { Tooltip } from "nsh/base";

export function ToolbarIcon(props: {
  src: ImageAsset;
  tip: string;
  accessibilityLabel?: string;
  selected?: boolean;
  wide?: boolean;
  onPress: () => void;
}) {
  return (
    <View
      class={`h-8 items-center justify-center ${props.wide ? "min-w-[30px] px-0.5" : "w-[30px]"} ${props.selected ? "bg-[#3a4048]" : "bg-transparent hover:bg-[#32363c]"} active:bg-[#4a525c]`}
      accessibilityLabel={props.accessibilityLabel ?? props.tip}
      tooltip={
        <Tooltip class="border border-[#a0a0a0] bg-[#f0f0f0] px-2 py-1" delay={400}>
          <Text class="text-xs text-black">{props.tip}</Text>
        </Tooltip>
      }
      onPress={props.onPress}
    >
      <Image src={props.src} />
    </View>
  );
}

export function ToolbarGlyph(props: {
  label: string;
  tip: string;
  accessibilityLabel?: string;
  selected?: boolean;
  onPress: () => void;
}) {
  return (
    <View
      class={`h-8 min-w-7 flex-row items-center justify-center px-1 ${props.selected ? "bg-[#3a4048]" : "bg-transparent hover:bg-[#32363c]"} active:bg-[#4a525c]`}
      accessibilityLabel={props.accessibilityLabel ?? props.tip}
      tooltip={
        <Tooltip class="border border-[#a0a0a0] bg-[#f0f0f0] px-2 py-1" delay={400}>
          <Text class="text-xs text-black">{props.tip}</Text>
        </Tooltip>
      }
      onPress={props.onPress}
    >
      <Text class="text-xs text-[#cccccc]">{props.label}</Text>
    </View>
  );
}
