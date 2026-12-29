// SPDX-License-Identifier: GPL-3.0-only
import { tr } from "../i18n";
import { Scroll, View } from "nsh";
import { Text } from "./localized";
import { Checkbox, Input as BaseInput, Menu, MenuItem } from "nsh/base";
import { Window } from "nsh/desktop";


export function Dialog(props: { id: string; title: string; width: number; height: number; onClose: () => void; children: any }) {
  return (
    <Window
      id={props.id}
      title={tr(props.title)}
      defaultSize={{ width: props.width, height: props.height }}
      closeOnEscape
      minimizable={false}
      maximizable={false}
      onOpenChange={(event) => {
        if (!event.open) props.onClose();
      }}
    >
      <View class="min-h-0 flex-1 bg-[#f0f0f0]" accessibilityLabel={props.title}>
        {props.children}
      </View>
    </Window>
  );
}

export function Btn(props: { label: string; onPress: () => void; disabled?: boolean; primary?: boolean; width?: number }) {
  return (
    <View
      class={`h-[24px] shrink-0 items-center justify-center border bg-[#fdfdfd] px-2 ${
        props.disabled ? "border-[#cfcfcf]" : `hover:bg-[#e0eef9] active:bg-[#cce4f7] ${props.primary ? "border-[#0078d4]" : "border-[#b8b8b8]"}`
      }`}
      style={{ minWidth: props.width ?? 72 }}
      accessibilityLabel={props.label}
      onPress={() => {
        if (!props.disabled) props.onPress();
      }}
    >
      <Text class={`text-[12px] ${props.disabled ? "text-[#a0a0a0]" : "text-black"}`}>{props.label}</Text>
    </View>
  );
}

export function Label(props: { text: string; width?: number; dim?: boolean }) {
  return (
    <Text class={`shrink-0 text-[12px] ${props.dim ? "text-[#808080]" : "text-black"}`} style={props.width ? { width: props.width } : undefined}>
      {props.text}
    </Text>
  );
}

export function Check(props: { label: string; checked: boolean; onChange: (checked: boolean) => void; disabled?: boolean; width?: number }) {
  return (
    <Checkbox
      class="shrink-0 flex-row items-center gap-[6px]"
      style={props.width ? { width: props.width } : undefined}
      checked={props.checked}
      disabled={props.disabled}
      onChange={(event) => props.onChange(event.checked)}
      indicatorClass="h-[13px] w-[13px] items-center justify-center border border-[#707070] bg-white checked:border-[#0067c0] checked:bg-[#0067c0] disabled:border-[#c0c0c0] disabled:bg-[#e8e8e8]"
      indicator={<Text class="text-[10px] text-white" style={{ lineHeight: 12 }}>{props.checked ? "✓" : ""}</Text>}
    >
      <Text class={`text-[12px] ${props.disabled ? "text-[#a0a0a0]" : "text-black"}`}>{props.label}</Text>
    </Checkbox>
  );
}

export function Field(props: { value: string; label: string; onChange: (value: string) => void; width?: number; placeholder?: string; masked?: boolean; disabled?: boolean; onSubmit?: () => void }) {
  return (
    <BaseInput
      value={props.value}
      masked={props.masked ?? false}
      disabled={props.disabled}
      placeholder={tr(props.placeholder)}
      accessibilityLabel={props.label}
      onChange={({ value }) => props.onChange(value)}
      onSubmit={() => props.onSubmit?.()}
      class={`h-[22px] border border-[#a0a0a0] px-1 text-[12px] ${props.disabled ? "bg-[#ececec] text-[#a0a0a0]" : "bg-white text-black"} ${props.width ? "shrink-0" : "flex-1"}`}
      style={props.width ? { width: props.width } : undefined}
    />
  );
}

export function Choice(props: { value: string; label: string; choices: string[]; onChange: (value: string) => void; width?: number; disabled?: boolean }) {
  const face = () => (
    <View
      class={`h-[22px] flex-row items-center border border-[#a0a0a0] px-1 ${props.disabled ? "bg-[#ececec]" : "bg-white hover:border-[#0078d4]"}`}
      style={{ width: props.width ?? 170 }}
      accessibilityLabel={props.label}
    >
      <Text class={`truncate min-w-0 flex-1 text-[12px] ${props.disabled ? "text-[#a0a0a0]" : "text-black"}`}>{props.value}</Text>
      <Text class="text-[9px] text-[#606060]">▼</Text>
    </View>
  );
  return props.disabled ? (
    face()
  ) : (
    <Menu trigger={face()} popupClass="border border-[#808080] bg-white" popupStyle={{ minWidth: props.width ?? 170 }}>
      <>
        {props.choices.map((choice) => (
          <MenuItem class="px-2 py-[3px] hover:bg-[#0078d7]" onSelect={() => props.onChange(choice)}>
            <Text class="text-[12px] text-black">{choice}</Text>
          </MenuItem>
        ))}
      </>
    </Menu>
  );
}

export interface Column {
  title: string;
  width: number;
}

/** A list with a header. `selected` holds row indexes; a press replaces it, with Ctrl it adds. */
export function ListTable(props: {
  label: string;
  columns: Column[];
  rows: string[][];
  selected: number[];
  onSelect: (rows: number[]) => void;
  onOpen?: (row: number) => void;
  empty?: string;
}) {
  const width = () => props.columns.reduce((sum, column) => sum + column.width, 0);
  return (
    <View class="min-h-0 flex-1 border border-[#a0a0a0] bg-white" accessibilityLabel={props.label}>
      <Scroll horizontal class="min-h-0 flex-1">
        <View class="min-h-0" style={{ minWidth: width() }}>
          <View class="h-[22px] shrink-0 flex-row border-b border-[#d0d0d0] bg-[#fafafa]">
            {props.columns.map((column) => (
              <View class="justify-center border-r border-[#e0e0e0] px-1" style={{ width: column.width }}>
                <Text class="truncate text-[12px] text-black">{column.title}</Text>
              </View>
            ))}
          </View>
          <Scroll class="min-h-0 flex-1">
            {props.rows.length === 0 ? <Text class="px-2 py-2 text-[12px] text-[#808080]">{props.empty ?? "暂无内容"}</Text> : null}
            {props.rows.map((row, index) => (
              <View
                class={`h-[21px] shrink-0 flex-row items-center border-b border-[#f0f0f0] ${props.selected.includes(index) ? "bg-[#0078d7]" : "hover:bg-[#e5f3ff] active:bg-[#cce4f7]"}`}
                accessibilityLabel={`${props.label} ${row[0]}`}
                onPress={(event) => {
                  if (event.clickCount === 2) {
                    props.onOpen?.(index);
                    return;
                  }
                  const add = event.modifiers?.control;
                  props.onSelect(
                    !add ? [index] : props.selected.includes(index) ? props.selected.filter((item) => item !== index) : [...props.selected, index],
                  );
                }}
              >
                {props.columns.map((column, cell) => (
                  <Text class={`truncate shrink-0 px-1 text-[12px] ${props.selected.includes(index) ? "text-white" : "text-black"}`} style={{ width: column.width }}>
                    {row[cell] ?? ""}
                  </Text>
                ))}
              </View>
            ))}
          </Scroll>
        </View>
      </Scroll>
    </View>
  );
}

export function Tabs(props: { items: string[]; value: string; onChange: (value: string) => void }) {
  return (
    <View class="h-[24px] shrink-0 flex-row items-end border-b border-[#c0c0c0]">
      {props.items.map((item) => (
        <View
          class={`h-[23px] items-center justify-center border-x border-t px-3 ${props.value === item ? "border-[#c0c0c0] bg-white" : "border-transparent hover:bg-[#e4e4e4] active:bg-[#d0d0d0]"}`}
          accessibilityLabel={item}
          onPress={() => props.onChange(item)}
        >
          <Text class="text-[12px] text-black">{item}</Text>
        </View>
      ))}
    </View>
  );
}

export function Group(props: { title: string; children: any }) {
  return (
    <View class="shrink-0 gap-2 border border-[#d0d0d0] px-3 pb-3 pt-2">
      <Text class="text-[12px] text-[#404040]">{props.title}</Text>
      {props.children}
    </View>
  );
}
