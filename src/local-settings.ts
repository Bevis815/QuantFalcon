// SPDX-License-Identifier: GPL-3.0-only
import { Core } from "quantfalcon-native";

type LocalSetting =
  | "VALUE_EMA_EXTENDED"
  | "VALUE_REF_EXTENDED"
  | "VALUE_2"
  | "VALUE_3"
  | "VALUE_4"
  | "EMA_DESCRIPTION_0"
  | "EMA_DESCRIPTION_1"
  | "REF_DESCRIPTION_0"
  | "REF_DESCRIPTION_1"
  | "URL_2"
  | "URL_3"
  | "URL_4"
  | "URL_5"
  | "URL_6"
  | "URL_7"
  | "URL_8"
  | "URL_9"
  | "URL_10"
  | "URL_11"
  | "URL_12"
  | "URL_13"
  | "WEB_NAVIGATION"
  | "URL_14"
  | "URL_15"
  | "URL_16"
  | "STATUS_SUFFIX"
  | "BRIDGE_OBJECT"
  | "BRIDGE_RECENT_PREFIX"
  | "BRAND_RULES"
  | "BRAND_TEST_DATA";

let cached: Record<string, string> | undefined;

export function localSetting(key: LocalSetting): string {
  if (!cached) cached = JSON.parse(Core.localSettings()) as Record<string, string>;
  return cached[key] ?? "";
}

export function localNavigation(): string[] {
  const value = localSetting("WEB_NAVIGATION");
  return value ? [value] : [];
}
