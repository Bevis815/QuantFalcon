// SPDX-License-Identifier: GPL-3.0-only
import { tr } from "../i18n";
import { Input as BaseInput } from "nsh/base";

export function TextArea(props: {
  value: string;
  placeholder?: string;
  accessibilityLabel: string;
  onChange: (value: string) => void;
}) {
  return (
    <BaseInput
      multiline
      value={props.value}
      placeholder={tr(props.placeholder)}
      accessibilityLabel={props.accessibilityLabel}
      onChange={({ value }) => props.onChange(value)}
      class="min-h-36 flex-1 border border-[#808080] bg-white px-2 py-1 text-xs text-black"
    />
  );
}
