// SPDX-License-Identifier: GPL-3.0-only
import { Text } from "./localized";
import { Button as BaseButton } from "nsh/base";

export function Button(props: {
  label: string;
  onPress: () => void;
  variant?: "primary" | "secondary" | "ghost";
  size?: "sm" | "md";
  disabled?: boolean;
  selected?: boolean;
  align?: "start" | "center";
  accessibilityLabel?: string;
}) {
  const variant = () => props.variant ?? "secondary";
  const size = () => props.size ?? "md";
  const align = () => props.align ?? "center";
  return (
    <BaseButton
      onPress={props.onPress}
      disabled={props.disabled}
      selected={props.selected}
      accessibilityLabel={props.accessibilityLabel ?? props.label}
      class={`rounded-(--radius) focus-visible:ring-2 focus-visible:ring-ring disabled:opacity-50 ${
        align() === "start" ? "w-full items-start justify-center" : "flex-row items-center justify-center"
      } ${
        size() === "sm" ? "h-6 px-2" : "h-8 px-3"
      } ${
        variant() === "primary"
          ? "bg-primary hover:bg-primary/90 active:bg-primary/80"
          : variant() === "ghost"
            ? "bg-transparent hover:bg-accent active:bg-accent"
            : "bg-secondary hover:bg-accent active:bg-muted"
      } ${props.selected ? "bg-accent" : ""}`}
    >
      <Text
        class={`text-xs ${
          variant() === "primary" ? "text-primary-foreground" : "text-foreground"
        }`}
      >
        {props.label}
      </Text>
    </BaseButton>
  );
}
