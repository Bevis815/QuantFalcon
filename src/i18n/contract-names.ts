// SPDX-License-Identifier: GPL-3.0-only

/** Futures product and contract names stay in the source language. */
export const CONTRACT_NAMES = new Set([
  "铝合金",
  "螺纹钢",
  "热卷",
  "热轧卷板",
  "铁矿石",
  "焦炭",
  "焦煤",
  "动力煤",
  "沪金",
  "沪银",
  "沪铜",
  "沪铝",
  "沪锌",
  "沪铅",
  "沪镍",
  "沪锡",
  "氧化铝",
  "不锈钢",
  "国际铜",
  "原油",
  "燃料油",
  "低硫燃料油",
  "LU燃油",
  "沥青",
  "天然橡胶",
  "橡胶",
  "纸浆",
  "线材",
  "豆一",
  "豆二",
  "豆粕",
  "豆油",
  "棕榈油",
  "棕榈",
  "玉米",
  "玉米淀粉",
  "鸡蛋",
  "生猪",
  "聚乙烯",
  "塑料",
  "聚丙烯",
  "PVC",
  "聚氯乙烯",
  "乙二醇",
  "苯乙烯",
  "液化气",
  "液化石油气",
  "粳米",
  "原木",
  "白糖",
  "棉花",
  "棉纱",
  "菜油",
  "菜粕",
  "菜籽",
  "花生",
  "苹果",
  "红枣",
  "玻璃",
  "纯碱",
  "尿素",
  "甲醇",
  "短纤",
  "对二甲苯",
  "烧碱",
  "硅铁",
  "锰硅",
  "工业硅",
  "碳酸锂",
  "多晶硅",
  "铂",
  "钯",
  "氢氧化锂",
  "集运指数",
  "集运欧线",
  "300股指",
  "50股指",
  "500股指",
  "1000股指",
  "中证1000股指",
  "二年债",
  "二年期国债",
  "五年债",
  "五年期国债",
  "十年债",
  "十年期国债",
  "三十年债",
  "三十年期国债",
  "20号胶",
  "丁二烯橡胶",
  "合成橡胶",
  "强麦",
  "普麦",
  "早籼稻",
  "粳稻",
  "晚籼稻",
  "粳糯",
  "纤维板",
  "胶合板",
  "铸造铝合金",
  "瓶片",
  "丙烯",
  "石油",
  "双胶纸",
  "瓦楞原纸",
  "纯苯",
  "BR橡胶",
  "菜籽油",
  "菜籽粕",
  "葵花籽油",
  "淀粉",
  "PTA",
]);

export const CONTRACT_NAME_LISTS = new Set([
  "300股指|50股指|500股指|1000股指",
  "二年债|五年债|十年债|三十年债",
  "沪金|沪银|铂|钯",
  "沪铝|沪铜|沪锌|沪铅|沪镍|沪锡|氧化铝|铝合金|国际铜|工业硅|多晶硅|碳酸锂|氢氧化锂",
  "螺纹钢|铁矿石|热卷|不锈钢|线材|硅铁|锰硅",
  "焦煤|焦炭|动力煤",
  "玻璃|纸浆|双胶纸|瓦楞原纸|原木|纤维板|胶合板",
  "原油|燃料油|LU燃油|沥青|液化气",
  "PTA|短纤|瓶片|甲醇|尿素|纯碱|对二甲苯|烧碱|聚乙烯|PVC|乙二醇|丙烯|聚丙烯|纯苯|苯乙烯|BR橡胶|橡胶|20号胶",
  "豆二|豆粕|豆油|菜籽油|菜籽粕|豆一|棕榈油|葵花籽油|花生",
  "玉米|豆一|淀粉|强麦|普麦|粳米|早籼稻|粳稻|晚籼稻",
  "棉花|白糖|棉纱",
  "生猪|鸡蛋|苹果|红枣",
]);

const SERIES = /(加权|主连|连续|指数|主力)$/;
const MONTH = /^(\d*)(.+?)(\d{3,4}(?:[-CP].*)?)$/;

function contractPrefix(text: string): { prefix: string; rest: string } | null {
  if (CONTRACT_NAMES.has(text) || CONTRACT_NAME_LISTS.has(text)) return { prefix: text, rest: "" };
  const series = SERIES.exec(text);
  if (series) {
    const prefix = text.slice(0, -series[1].length);
    if (CONTRACT_NAMES.has(prefix)) return { prefix, rest: series[1] };
  }
  const month = MONTH.exec(text);
  if (month && CONTRACT_NAMES.has(month[2])) return { prefix: `${month[1]}${month[2]}`, rest: month[3] };
  return null;
}

export function isContractNameText(text: string): boolean {
  return contractPrefix(text) !== null;
}

/** Traditional Chinese may convert characters; other languages keep the source name. */
export function keepContractName(text: string, lang: string, lookup: (key: string) => string | undefined): string | null {
  const parts = contractPrefix(text);
  if (!parts) return null;
  if (lang !== "zh-TW") return text;
  if (CONTRACT_NAME_LISTS.has(text)) {
    return text.split("|").map((item) => lookup(item) ?? item).join("|");
  }
  const converted = lookup(parts.prefix) ?? parts.prefix;
  return `${converted}${parts.rest}`;
}
