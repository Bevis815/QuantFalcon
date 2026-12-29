// SPDX-License-Identifier: GPL-3.0-only
import { Scroll, View, type InputRef } from "nsh";
import { Text } from "./localized";
import { Input } from "nsh/base";

const LINE = 18;
const CHAR = 13;
const PAD = 4;

/** A plain text editor with line numbers. The numbers and the text are in one scroll view, and lines do not
 *  wrap, so a number always stands beside its line. */
export function CodeArea(props: {
  value: string;
  accessibilityLabel: string;
  onChange: (value: string) => void;
  onCaret: (start: number, end: number) => void;
  inputRef: (input: InputRef | null) => void;
}) {
  const lines = () => props.value.split("\n");
  const width = () => Math.max(700, Math.max(...lines().map((line) => line.length)) * CHAR + 40);
  return (
    <Scroll class="min-h-0 flex-1 bg-white">
      <View class="flex-row" style={{ minHeight: "100%" }}>
        <View class="w-9 shrink-0 border-r border-[#d0d0d0] bg-[#f7f7f7]" style={{ paddingTop: PAD }}>
          {lines().map((_, index) => (
            <Text class="px-1 text-right text-xs text-[#606060]" style={{ height: LINE, lineHeight: LINE }}>{`${index + 1}`}</Text>
          ))}
        </View>
        <Scroll horizontal class="min-w-0 flex-1">
          <Input
            ref={props.inputRef}
            multiline
            value={props.value}
            accessibilityLabel={props.accessibilityLabel}
            autoCorrect={false}
            autoCapitalize="none"
            onChange={({ value }) => props.onChange(value)}
            onSelectionChange={(event) => props.onCaret(event.start, event.end)}
            class="border-0 bg-white px-2 text-xs text-black"
            style={{ width: width(), height: Math.max(lines().length + 1, 8) * LINE + PAD * 2, paddingTop: PAD, paddingBottom: PAD, lineHeight: LINE }}
          />
        </Scroll>
      </View>
    </Scroll>
  );
}
