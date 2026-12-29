// SPDX-License-Identifier: GPL-3.0-only
import type { NewsItemDto } from "quantfalcon-native";

export interface NewsDesk {
  tabs: { label: string; accept: (row: NewsItemDto, className: string) => boolean }[];
  /** Asked from the server by keyword; without it the pushed titles are used. */
  search?: string;
  hint: string;
  choices: string[];
}

const all = () => true;
const kinds = (...ids: number[]) => (row: NewsItemDto) => ids.includes(row.kind);
const named = (pattern: RegExp) => (_: NewsItemDto, className: string) => pattern.test(className);

const EXCHANGES = ["上海期货交易所", "上海国际能源交易中心", "大连商品交易所", "郑州商品交易所", "广州期货交易所", "中国金融期货交易所"];

export const NEWS_DESKS: Record<string, NewsDesk> = {
  "24小时实时资讯": {
    hint: "请选择关键字",
    choices: ["交易所", "库存", "产量", "进口", "出口", "价格", "政策"],
    tabs: [
      { label: "推荐", accept: all },
      { label: "黑色金属", accept: named(/钢材|铁矿|铁合金|板材/) },
      { label: "煤炭", accept: named(/焦炭|焦煤|动力煤/) },
      { label: "轻工", accept: named(/浆纸|原木|造纸|玻璃|纯碱/) },
      { label: "原油", accept: named(/原油|沥青/) },
      { label: "化工", accept: named(/PTA|PX|PVC|塑料|聚丙烯|甲醇|尿素|乙二醇|苯|烧碱|瓶片|橡胶/) },
      { label: "有色金属", accept: named(/金属|工业硅|碳酸锂|多晶硅/) },
      { label: "贵金属", accept: named(/黄金|白银/) },
      { label: "油脂油料", accept: named(/大豆|棕榈油|油菜籽|花生|葵油/) },
      { label: "谷物", accept: named(/玉米|小麦|稻谷|谷物|淀粉/) },
      { label: "农副", accept: named(/鸡蛋|生猪|苹果|红枣/) },
      { label: "软商品", accept: named(/棉花|白糖|软商品/) },
      { label: "航运", accept: named(/集运|船运|航运/) },
      { label: "股指", accept: named(/期指/) },
      { label: "国债", accept: named(/国债|债券/) },
      { label: "沪深股市", accept: named(/股市|个股|证券|上市公司|龙虎榜/) },
      { label: "全球股市", accept: named(/全球股市|香港股市/) },
      { label: "外汇", accept: named(/外汇/) },
      { label: "经济数据", accept: named(/经济数据|经济指标|经济预测/) },
      { label: "资金面", accept: kinds(95) },
      { label: "政策面", accept: kinds(97) },
      { label: "期货业", accept: kinds(134) },
    ],
  },
  最新公告信息: {
    hint: "请选择交易所或输入股票代码",
    choices: EXCHANGES,
    tabs: [
      { label: "全部", accept: kinds(136, 139) },
      { label: "股票公告", accept: kinds(136) },
      { label: "期货公告", accept: kinds(139) },
    ],
  },
  大商所仓单交易报告: {
    hint: "请选择关键字",
    choices: [],
    search: "仓单交易报告",
    tabs: [{ label: "全部", accept: kinds(235) }],
  },
  大商所基差交易报告: {
    hint: "请选择关键字",
    choices: [],
    search: "基差交易报告",
    tabs: [{ label: "全部", accept: kinds(120) }],
  },
};

/** The exchange names as they appear at the start of a notice title. */
export function noticeKeywords(text: string): string[] {
  const short: Record<string, string[]> = {
    上海期货交易所: ["上海期货交易所", "上期所"],
    上海国际能源交易中心: ["上海国际能源交易中心", "上期能源", "能源中心"],
    大连商品交易所: ["大连商品交易所", "大商所"],
    郑州商品交易所: ["郑州商品交易所", "郑商所"],
    广州期货交易所: ["广州期货交易所", "广期所"],
    中国金融期货交易所: ["中国金融期货交易所", "中金所"],
  };
  return short[text] ?? [text];
}

export function filterNews(
  rows: NewsItemDto[],
  accept: (row: NewsItemDto, className: string) => boolean,
  className: (kind: number) => string,
  keyword: string,
): NewsItemDto[] {
  const words = keyword.trim() ? noticeKeywords(keyword.trim()) : [];
  return rows.filter((row) => accept(row, className(row.kind)) && (!words.length || words.some((word) => row.title.includes(word))));
}

export function newsTime(unix: string, now: number): string {
  const seconds = Number(unix);
  if (!Number.isFinite(seconds) || seconds <= 0) return "----";
  const local = (value: number) => new Date((value + 8 * 3600) * 1000).toISOString();
  const text = local(seconds);
  const day = text.slice(0, 10);
  const clock = text.slice(11, 16);
  if (day === local(now).slice(0, 10)) return `今天 ${clock}`;
  if (day === local(now - 86_400).slice(0, 10)) return `昨天 ${clock}`;
  const sameYear = day.slice(0, 4) === local(now).slice(0, 4);
  return `${sameYear ? day.slice(5) : day} ${clock}`;
}
