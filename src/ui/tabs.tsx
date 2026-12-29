// SPDX-License-Identifier: GPL-3.0-only
import { Text } from "./localized";
import { Tab, Tabs as BaseTabs } from "nsh/base";

export function Tabs(props: {
  label: string;
  value: string;
  items: { value: string; label: string }[];
  onChange: (value: string) => void;
}) {
  return (
    <BaseTabs
      orientation="horizontal"
      accessibilityLabel={props.label}
      indicatorClass="bottom-0 h-0.5 bg-primary"
      class="flex-row gap-1 border-b border-border px-2"
    >
      {props.items.map((item) => (
        <Tab
          selected={props.value === item.value}
          onPress={() => props.onChange(item.value)}
          class="group px-3 py-2 hover:bg-accent focus-visible:ring-2 focus-visible:ring-ring"
        >
          <Text class="text-sm text-muted-foreground group-selected:text-foreground">
            {item.label}
          </Text>
        </Tab>
      ))}
    </BaseTabs>
  );
}
