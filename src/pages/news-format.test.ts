// SPDX-License-Identifier: GPL-3.0-only
import { expect, test } from "nsh/test";
import { articleDocument, consensusColor, htmlToText, newsDate, ringHit, seatSplit, symbolCode, volumeText } from "./news-format";

test("资讯链文字格式正确", () => {
  expect(newsDate("1798128000")).toBe("2026-12-25");
  expect(newsDate("0")).toBe("----");
  expect(volumeText(78600)).toBe("7.86万");
  expect(volumeText(9999)).toBe("9999");
  expect(symbolCode("NI2702", "SHFE")).toBe("ni2702");
  expect(symbolCode("SA705", "CZCE")).toBe("SA705");
});

test("席位环形图按空单顺时针、多单在左命中", () => {
  const split = seatSplit([{ top: 5, long: 25, short: 75 }], 5);
  expect(split?.shortShare).toBe(0.75);
  expect(seatSplit([{ top: 5, long: 0, short: 0 }], 5)).toBe(null);
  expect(seatSplit([], 10)).toBe(null);
  const ring = { x: 100, y: 100, outer: 80, inner: 40 };
  expect(ringHit({ x: 160, y: 100 }, ring, 0.5)).toBe("short");
  expect(ringHit({ x: 40, y: 100 }, ring, 0.5)).toBe("long");
  expect(ringHit({ x: 100, y: 100 }, ring, 0.5)).toBe(null);
  expect(ringHit({ x: 190, y: 100 }, ring, 0.5)).toBe(null);
});

test("仪表渐变使用指定采样点", () => {
  expect(consensusColor(0)).toBe("#4c9949");
  expect(consensusColor(0.5)).toBe("#997a46");
  expect(consensusColor(1)).toBe("#e45a43");
  expect(consensusColor(2)).toBe("#e45a43");
});

test("正文转换去掉样式并转义标题", () => {
  expect(htmlToText("<style>a{}</style><p>镍&amp;铜</p>下一行<br>末行")).toBe("镍&铜\n下一行\n末行");
  expect(articleDocument("<b>", "0", "正文").includes("<h1>&lt;b&gt;</h1>")).toBe(true);
});
