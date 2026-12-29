// SPDX-License-Identifier: GPL-3.0-only
import { expect, test } from "nsh/test";
import type { NewsItemDto } from "quantfalcon-native";
import { filterNews, NEWS_DESKS, newsTime } from "./news-desk-data";

const row = (id: string, kind: number, title: string): NewsItemDto => ({
  id, kind, title, time: "0", colour: 0, org: "", author: "", shortInfo: "",
});
const names: Record<number, string> = { 124: "钢材资讯", 139: "交易所公告", 136: "个股公告", 125: "钢材评论" };
const rows = [row("a", 124, "钢厂复产"), row("b", 139, "[上期所公告]调整保证金"), row("c", 136, "[公告]某公司"), row("d", 139, "[大商所公告]休市")];
const pick = (desk: string, tab: string, keyword = "") =>
  filterNews(rows, NEWS_DESKS[desk].tabs.find((item) => item.label === tab)!.accept, (kind) => names[kind] ?? "", keyword).map((item) => item.id);

test("notice tabs follow the class numbers of newsclass.ini", () => {
  expect(pick("最新公告信息", "全部")).toEqual(["b", "c", "d"]);
  expect(pick("最新公告信息", "期货公告")).toEqual(["b", "d"]);
  expect(pick("最新公告信息", "股票公告")).toEqual(["c"]);
});

test("an exchange also matches its short name in the titles", () => {
  expect(pick("最新公告信息", "全部", "上海期货交易所")).toEqual(["b"]);
  expect(pick("最新公告信息", "全部", "休市")).toEqual(["d"]);
});

test("24 hour tabs go by the class name", () => {
  expect(pick("24小时实时资讯", "黑色金属")).toEqual(["a"]);
  expect(pick("24小时实时资讯", "推荐").length).toBe(4);
});

test("times read today and yesterday in Beijing time", () => {
  const now = Date.UTC(2026, 11, 26, 8, 0) / 1000;
  expect(newsTime(String(now - 1440), now)).toBe("今天 15:36");
  expect(newsTime(String(now - 86_400), now)).toBe("昨天 16:00");
  expect(newsTime(String(now - 5 * 86_400), now)).toBe("12-21 16:00");
  expect(newsTime(String(now - 365 * 86_400), now)).toBe("2025-12-26 16:00");
  expect(newsTime("0", now)).toBe("----");
});
