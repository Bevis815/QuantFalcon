// SPDX-License-Identifier: GPL-3.0-only
﻿import { Image, Scroll, View } from "nsh";
import brandLogo from "../assets/brand/quantfalcon-mark.png";
import { Text } from "./localized";
import { tr } from "../i18n";
import { Menu, MenuItem, MenuSeparator, Submenu } from "nsh/base";

export interface TopMenuEntry {
  label: string;
  shortcut?: string;
  isNew?: boolean;
  checked?: boolean;
  onSelect?: () => void;
  separator?: boolean;
  disabled?: boolean;
  /** Read each time the submenu opens. */
  items?: () => TopMenuEntry[];
}

const LONG = 26;

function Row(props: { entry: TopMenuEntry; deep: boolean }) {
  return (
    <View class={`min-w-0 flex-1 flex-row items-center pr-2 ${props.deep ? "pl-4" : "pl-8"}`}>
      {props.entry.checked !== undefined ? (
        <Text class="w-5 shrink-0 text-[13px] text-black">{props.entry.checked ? "✓" : ""}</Text>
      ) : null}
      <Text class={`shrink-0 text-[13px] ${props.entry.disabled ? "text-[#9a9a9a]" : "text-black"}`}>{props.entry.label}</Text>
      {props.entry.isNew ? <Text class="ml-1 shrink-0 bg-[#e03030] px-1 text-[9px] text-white">NEW</Text> : null}
      <View class="min-w-[24px] flex-1" />
      {props.entry.shortcut ? <Text class="shrink-0 text-[13px] text-[#404040]">{props.entry.shortcut}</Text> : null}
      {props.entry.items ? <Text class="shrink-0 text-[10px] text-black">▶</Text> : null}
    </View>
  );
}

const ROW = "h-[23px] flex-row items-center hover:bg-[#c4dcf4] focus:bg-[#c4dcf4] active:bg-[#9cc4ec]";

function Entries(props: { items: TopMenuEntry[]; deep: boolean }) {
  return (
    <>
      {props.items.map((entry) =>
        entry.separator ? (
          <MenuSeparator class={`my-[3px] h-px bg-[#d0d0d0] ${props.deep ? "" : "ml-7"}`} />
        ) : entry.items ? (
          <Submenu trigger={<MenuItem class={ROW}><Row entry={entry} deep={props.deep} /></MenuItem>}>
            <SubEntries read={entry.items} />
          </Submenu>
        ) : (
          <MenuItem class={ROW} disabled={entry.disabled ?? false} accessibilityLabel={tr(entry.label)} onSelect={entry.onSelect}>
            <Row entry={entry} deep={props.deep} />
          </MenuItem>
        ),
      )}
    </>
  );
}

function SubEntries(props: { read: () => TopMenuEntry[] }) {
  const items = props.read();
  return items.length > LONG ? (
    <Scroll style={{ height: LONG * 23 }}>
      <View><Entries items={items} deep /></View>
    </Scroll>
  ) : (
    <Entries items={items} deep />
  );
}

/** Top-right menu button in the QuantFalcon shell (板块 / 账户 / 资讯 / 个性化 / 系统工具 / 帮助). */
export function TopMenu(props: { label: string; items: TopMenuEntry[] }) {
  return (
    <Menu
      trigger={
        <Text
          class="px-[6px] py-1 text-[13px] text-[#d2d5d9] hover:bg-[#32363c] hover:text-[#f0f0f0] active:bg-[#4a525c]"
          accessibilityLabel={props.label}
        >
          {props.label}
        </Text>
      }
      popupClass="min-w-[190px] border border-[#a0a0a0] bg-[#f0f0f0]"
    >
      <View class="relative py-[2px]">
        <View class="absolute inset-y-0 left-0 w-[24px] items-center justify-end bg-[#a8c6ea] pb-2">
          <Image src={brandLogo} style={{ width: 20, height: 20 }} />
        </View>
        <Entries items={props.items} deep={false} />
      </View>
    </Menu>
  );
}
