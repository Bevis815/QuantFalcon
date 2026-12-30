// SPDX-License-Identifier: GPL-3.0-only
import { expect, open, test } from "nsh/test";

// Headless runs have no data directory, so Core's writes are stood in for here;
// what they do to the files is covered by the Rust tests of formula_library and formula_archive.
const GROUPS = ["K线形态", "趋势分析", "摆动分析", "量仓分析", "编写示例", "其他", "自编", "波段", "空组"];
const entry = (category: string, name: string) => ({
  category, name, file: `${name}.XTRD`, description: "", params: [], version: "", editTime: "", encrypted: true, codeLen: 0, property: 0,
});

type Args = unknown[];

async function openManager(core: Record<string, (...args: any[]) => unknown> = {}, savePath: string | null = null) {
  const app = await open("./App.tsx", {
    width: 1280,
    height: 900,
    platform: "windows",
    locale: "zh-CN",
    modules: {
      "quantfalcon-native": {
        "Core.formulaGroups": GROUPS,
        "Core.formulaLibrary": [entry("趋势分析", "均线甲"), entry("波段", "波段甲")],
        "Core.deleteFormulaEntry": true,
        ...Object.fromEntries(Object.entries(core).map(([name, run]) => [`Core.${name}`, run])),
      },
      "nsh/desktop": { pickSavePath: () => savePath },
    },
  });
  await app.press("系统工具");
  await app.press("指标管理器");
  await app.waitFor("选择一个指标查看说明。");
  return app;
}

type App = Awaited<ReturnType<typeof openManager>>;

async function choose(app: App, menu: string, item: string) {
  await app.press(`label:${menu}`);
  await app.press(`label:${item}`);
}

const pressGroup = (app: App, name: string) =>
  app.press(`text:${app.texts().find((text) => text === `⊟ ${name}` || text === `⊞ ${name}`)}`);

test("the group menu creates, renames and deletes the selected group", async () => {
  const calls: Args[] = [];
  const app = await openManager({
    createFormulaGroup: (name: string) => {
      calls.push(["create", name]);
      if (name === "波段") throw new Error("formula: 指标分组名称重复，请重新输入！");
      return name;
    },
    renameFormulaGroup: (from: string, to: string) => {
      calls.push(["rename", from, to]);
      return to;
    },
    deleteFormulaGroup: (name: string) => {
      calls.push(["delete", name]);
      return null;
    },
  });
  expect(app.shows("text:⊞ 空组")).toBe(true);

  await choose(app, "分组管理", "新建分组");
  await app.type("label:指标分组名称", "波段");
  await app.press("确定");
  await app.waitFor("指标分组名称重复，请重新输入！");
  await app.clear("label:指标分组名称");
  await app.type("label:指标分组名称", "空组");
  await app.press("确定");
  await app.waitFor("已新建分组 空组");
  expect(app.shows("text:⊟ 空组")).toBe(true);

  await choose(app, "分组管理", "修改分组名称");
  expect(app.value("label:指标分组名称")).toBe("空组");
  await app.clear("label:指标分组名称");
  await app.type("label:指标分组名称", "波段");
  await app.press("确定");
  await app.waitFor("分组已改名为 波段");

  await choose(app, "分组管理", "删除分组");
  await app.waitFor("确定删除该分类下所有模型？");
  await app.press("否");
  expect(calls.length).toBe(3);
  await choose(app, "分组管理", "删除分组");
  await app.press("是");
  await app.waitFor("已删除分组 波段");
  expect(app.shows("text:⊟ 自编")).toBe(true);

  await pressGroup(app, "趋势分析");
  await choose(app, "分组管理", "删除分组");
  await app.waitFor("系统分组不能修改或删除。");
  await app.press("均线甲");
  await choose(app, "分组管理", "修改分组名称");
  await app.waitFor("请选择要修改的指标分组！");
  expect(calls).toEqual([["create", "波段"], ["create", "空组"], ["rename", "空组", "波段"], ["delete", "波段"]]);
});

test("the group order is saved only when confirmed", async () => {
  const saved: string[][] = [];
  const app = await openManager({
    saveFormulaGroupOrder: (names: string[]) => {
      saved.push(names);
      return null;
    },
  });
  await choose(app, "分组管理", "调整分组顺序");
  await app.press("label:分组顺序 空组");
  await app.press("上移");
  await app.press("取消");
  expect(saved).toEqual([]);

  await choose(app, "分组管理", "调整分组顺序");
  await app.press("label:分组顺序 空组");
  await app.press("下移");
  await app.press("上移");
  await app.press("确定");
  await app.waitFor("label:调整分组顺序", { state: "gone" });
  expect(saved).toEqual([[...GROUPS.slice(0, 7), "空组", "波段"]]);
});

test("imports ask before replacing, and restoring takes archives only", async () => {
  const calls: Args[] = [];
  const app = await openManager({
    importFormulaArchive: (group: string, name: string, payload: string, existing: string, restore: boolean) => {
      calls.push([group, name, payload, existing, restore]);
      const conflicts = existing === "replace" ? [] : ["自编\\A.XTRD"];
      return { written: existing === "replace" ? 1 : 0, unchanged: 0, unreadable: 0, conflicts };
    },
  });
  await choose(app, "导入导出", "导入");
  expect(calls).toEqual([]);
  app.onPick(() => [{ name: "A.XTRD", data: Uint8Array.from([1, 2, 3]) }]);
  await choose(app, "导入导出", "导入");
  await app.waitFor("自编\\A.XTRD 文件已存在，是否替换？");
  await app.press("否");
  await app.waitFor("导入成功：写入 0 个，保留原有 1 个，无法识别 0 个");
  await choose(app, "导入导出", "恢复指标公式");
  await app.press("是");
  await app.waitFor("恢复成功：写入 1 个，保留原有 0 个，无法识别 0 个");
  expect(calls).toEqual([
    ["自编", "A.XTRD", "AQID", "ask", false],
    ["自编", "A.XTRD", "AQID", "keep", false],
    ["自编", "A.XTRD", "AQID", "ask", true],
    ["自编", "A.XTRD", "AQID", "replace", true],
  ]);
  expect(app.picks().map((pick) => pick.filters[0].extensions)).toEqual([["xtrd", "zip"], ["xtrd", "zip"], ["zip"]]);
});

test("exports take the selected formula or its whole group", async () => {
  const calls: Args[] = [];
  const app = await openManager({
    exportFormulaArchive: (...args: Args) => {
      calls.push(args);
      return 1;
    },
    backupFormulaArchive: (...args: Args) => {
      calls.push(args);
      return 2;
    },
  }, "D:\\out.zip");
  await pressGroup(app, "波段");
  await choose(app, "导入导出", "导出");
  await app.waitFor("导出成功：1 个指标，D:\\out.zip");
  await app.press("波段甲");
  await choose(app, "导入导出", "导出");
  await choose(app, "导入导出", "备份指标公式");
  await app.waitFor("备份成功：2 个指标，D:\\out.zip");
  expect(calls).toEqual([["波段", "", "D:\\out.zip"], ["波段", "波段甲.XTRD", "D:\\out.zip"], ["D:\\out.zip"]]);
  await choose(app, "导入导出", "云备份指标公式");
  await app.waitFor("云备份指标公式未接入。");

  await app.press("删除");
  await app.waitFor("确定删除吗？");
  await app.press("是");
  await app.waitFor("已删除本机公式 波段甲");
});
