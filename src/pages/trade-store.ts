// SPDX-License-Identifier: GPL-3.0-only
import { signal } from "nsh";

const noticeSignal = signal("交易默认处于模拟环境，真实交易需要明确授权。");

export const notice = () => noticeSignal();

const FLASH_MS = 5000;
const flashSignal = signal("");
let flashTimer: ReturnType<typeof setTimeout> | undefined;
/** The latest notice for a few seconds: the main window shows it over any page. */
export const flashNotice = () => flashSignal();

export function setNotice(next: string) {
  flashSignal.set(next);
  clearTimeout(flashTimer);
  flashTimer = setTimeout(() => flashSignal.set(""), FLASH_MS);
  noticeSignal.set(next);
}
