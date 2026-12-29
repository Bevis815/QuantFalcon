// SPDX-License-Identifier: GPL-3.0-only
import { tr } from "../i18n";
import { Input as BaseInput } from "nsh/base";

export function Input(props: {
  value: string;
  placeholder?: string;
  accessibilityLabel: string;
  onChange: (value: string) => void;
  masked?: boolean;
  plain?: boolean;
}) {
  return (
    <BaseInput
      value={props.value}
      masked={props.masked ?? false}
      placeholder={tr(props.placeholder)}
      accessibilityLabel={props.accessibilityLabel}
      onChange={({ value }) => props.onChange(value)}
      class={
        props.plain
          ? "h-7 flex-1 border border-[#808080] bg-white px-1 text-xs text-black"
          : "h-8 flex-1 rounded-(--radius) border border-input bg-card px-2 text-sm text-foreground focus-visible:border-ring"
      }
    />
  );
}
