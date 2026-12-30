// SPDX-License-Identifier: GPL-3.0-only
import type { JSX } from "nsh";
import { language, tr } from "../i18n";
import { brandText } from "../i18n/brand";
import { DataTable, type DataTableColumn } from "nsh/base";

export type { DataTableColumn };

export function QuoteTable(props: {
  columns: DataTableColumn[];
  rows: Record<string, string>[];
  empty: JSX.Element;
  label?: string;
}) {
  return (
    <DataTable
      class="flex-1"
      accessibilityLabel={tr(props.label ?? "行情列表")}
      columns={language() === "zh-CN"
        ? props.columns.map((column) => {
            const title = brandText(column.title);
            return title === column.title ? column : { ...column, title };
          })
        : props.columns.map((column) => ({ ...column, title: tr(column.title) }))}
      data={language() === "zh-CN"
        ? props.rows.map((row) => {
            if (!Object.values(row).some((value) => brandText(value) !== value)) return row;
            return Object.fromEntries(Object.entries(row).map(([key, value]) => [key, brandText(value)]));
          })
        : props.rows.map((row) => Object.fromEntries(Object.entries(row).map(([key, value]) => [key, key === "name" || key === "nameId" ? value : tr(value)])))}
      rowHeight={24}
      headerHeight={24}
      empty={props.empty}
      classes={{
        root: "bg-background",
        header: "bg-background",
        headerCell: "px-2 text-muted-foreground",
        row: "bg-background",
        rowOdd: "bg-background",
        rowHover: "bg-accent",
        rowSelected: "bg-accent",
        cell: "px-2 text-foreground",
      }}
    />
  );
}
