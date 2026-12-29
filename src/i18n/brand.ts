// SPDX-License-Identifier: GPL-3.0-only
import { localSetting } from "../local-settings";

type BrandConfig = {
  detect: [string, string];
  code: [string, string];
  rules: [string, string, string][];
};

const configText = localSetting("BRAND_RULES");
const config: BrandConfig | null = configText ? JSON.parse(configText) : null;
const LEGACY = config ? new RegExp(...config.detect) : null;

export function brandText<T>(value: T): T {
  if (typeof value !== "string" || !config || !LEGACY || !LEGACY.test(value)) return value;
  let result: string = value.replace(new RegExp(config.code[0], "g"), config.code[1]);
  for (const [pattern, flags, replacement] of config.rules) {
    result = result.replace(new RegExp(pattern, flags), replacement);
  }
  return result as T;
}
