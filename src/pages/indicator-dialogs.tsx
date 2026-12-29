// SPDX-License-Identifier: GPL-3.0-only
import { effect, Image, Scroll, signal, View, type InputRef } from "nsh";
import { Text } from "../ui/localized";
import { FORMULA_ICONS } from "./formula-icons";
import { Core, type FormulaLibraryDetailDto, type FormulaParamDto } from "quantfalcon-native";
import { Button } from "../ui/button";
import { Btn } from "../ui/dialog-kit";
import { CodeArea } from "../ui/code-area";
import { Input } from "../ui/input";
import { TextArea } from "../ui/textarea";
import { FORMULA_FUNCTIONS } from "./formula-functions";
import { klineMainOverlays, klineSubPanes } from "./kline-chart-state";
import {
  applyChartStudy,
  applyFormulaParams,
  boundParams,
  formulaCommonIndexes,
  formulaLibrary,
  formulasOf,
  invalidateFormulaLibrary,
  libraryEntry,
  removeChartStudy,
  tickMainStudy,
  tickSubStudy,
  userCategories,
} from "./kline-studies";
import { MA_ALGORITHMS } from "./kline-paint";
import { indicatorParams, maAlgorithm } from "../menus/state";
import { klineHistoryPeriod } from "../store";
import { setNotice } from "./trade-store";
import { activeHyperToolbar } from "./hyperliquid-toolbar";
import { hyperMainStudies, hyperStudyTarget, hyperSubStudies } from "./hyperliquid-indicators";

const OWN_CATEGORY = "自编";
const categories = () => [
  "K线形态", "趋势分析", "摆动分析", "量仓分析", "编写示例", "其他", OWN_CATEGORY,
  ...userCategories().filter((name) => name !== OWN_CATEGORY),
];
type InsertItem = [name: string, usage: string];
const COLORS: InsertItem[] = [
  ["COLORRED", "红色"], ["COLORGREEN", "绿色"], ["COLORBLUE", "蓝色"], ["COLORYELLOW", "黄色"], ["COLORMAGENTA", "紫红色"],
  ["COLORCYAN", "青色"], ["COLORWHITE", "白色"], ["COLORGRAY", "灰色"], ["COLORBLACK", "黑色"], ["COLORLIGHTGREY", "浅灰色"],
  ["COLORLIGHTRED", "浅红色"], ["COLORLIGHTGREEN", "浅绿色"], ["COLORLIGHTBLUE", "浅蓝色"],
];
const STYLES: InsertItem[] = [
  ...[1, 2, 3, 4, 5, 6, 7].map((width): InsertItem => [`LINETHICK${width}`, `实线，粗细度为 ${width}`]),
  ["DOT", "点线"], ["DASH", "虚线"], ["DASHDOT", "点划线"], ["DASHDOTDOT", "双点划线"], ["POINTDOT", "小圆点线"],
  ["CIRCLEDOT", "画圆点"], ["CROSSDOT", "画叉点"], ["STICK", "柱线"], ["COLORSTICK", "红绿柱线"], ["VOLSTICK", "成交量柱线"],
  ["OPISTICK", "画竖线，阳线为红色，阴线为青色"], ["NODRAW", "不画线"],
];
const ICON_NAMES: Record<number, string> = { 1: "笑脸", 2: "笑脸", 3: "笑脸", 4: "红色向上箭头", 5: "绿色向下箭头", 6: "红色向右箭头", 7: "绿色向左箭头", 8: "红色向上三角", 9: "绿色向下三角" };
const ICONS: InsertItem[] = FORMULA_ICONS.map((_, index): InsertItem => [`ICO${index + 1}`, ICON_NAMES[index + 1] ?? `图标 ${index + 1}`]);
const SOUNDS = Array.from({ length: 10 }, (_, index): InsertItem => [`SOUND('${String.fromCharCode(65 + index)}')`, `声音${index}`]);
type InsertKind = "函数" | "颜色" | "线型" | "图标" | "声音";
const INSERTS: Record<InsertKind, InsertItem[]> = { 函数: FORMULA_FUNCTIONS, 颜色: COLORS, 线型: STYLES, 图标: ICONS, 声音: SOUNDS };

export const indicatorManagerOpen = signal(false);
export const indicatorEditorOpen = signal(false);
export const indicatorCommonOpen = signal(false);
export const indicatorParamOpen = signal(false);
export const indicatorOverlayOpen = signal(false);
export const indicatorCommonCategory = signal("趋势分析");

const editorCategory = signal("自编");
const editorFile = signal("");
const editorName = signal("");
const editorDesc = signal("");
const editorCode = signal("");
const editorProperty = signal(0);
const editorParams = signal<FormulaParamDto[]>(
  Array.from({ length: 6 }, () => ({ name: "", min: 0, max: 0, default: 0 })),
);
const editorTab = signal<"code" | "desc">("code");
const editorNote = signal("");
const editorSystem = signal(false);
const insertKind = signal<InsertKind | "">("");
const insertFilter = signal("");
const insertPick = signal("");
let codeInput: InputRef | null = null;
let caret = { start: 0, end: 0 };

const commonDraft = signal<Record<string, string[]>>({});
const commonPick = signal("");
const commonChosen = signal("");

const paramStudy = signal("");
const paramDraft = signal<FormulaParamDto[]>([]);

const managerCategory = signal("自编");
const managerFile = signal("");
const managerExpanded = signal("自编");
const importPath = signal("");
const exportPath = signal("");
const managerNote = signal("");
const importMenuOpen = signal(false);
const managerPathMode = signal<"" | "import" | "export">("");
const propertyMenuOpen = signal(false);

function emptyParams(): FormulaParamDto[] {
  return Array.from({ length: 6 }, () => ({ name: "", min: 0, max: 0, default: 0 }));
}

function padParams(params: FormulaParamDto[]): FormulaParamDto[] {
  const rows = params.map((param) => ({ ...param }));
  while (rows.length < 6) rows.push({ name: "", min: 0, max: 0, default: 0 });
  return rows.slice(0, 6);
}

export function openIndicatorManager() {
  indicatorManagerOpen.set(true);
}

export function openCommonIndex(category: string) {
  indicatorCommonCategory.set(category);
  const draft: Record<string, string[]> = {};
  for (const row of formulaCommonIndexes()) draft[row.category] = [...row.names];
  for (const categoryName of categories()) {
    if (!draft[categoryName]) draft[categoryName] = [];
  }
  commonDraft.set(draft);
  commonPick.set("");
  commonChosen.set("");
  indicatorCommonOpen.set(true);
}

/** Studies on the chart on screen. */
function chartStudies(): string[] {
  if (activeHyperToolbar()) return [...hyperMainStudies(), ...hyperSubStudies()];
  if (klineHistoryPeriod() === "Tick") return [tickMainStudy(), tickSubStudy()].filter((name) => name !== "CLOSE");
  return [...klineMainOverlays(), ...klineSubPanes()];
}

const maDraft = signal("");
const maMenuOpen = signal(false);

/** The up and down arrows beside a parameter. */
function Stepper(props: { param: FormulaParamDto; onStep: (value: number) => void }) {
  const step = (by: number) => {
    const { min, max, default: value } = props.param;
    const next = value + by;
    props.onStep(max > min ? Math.min(max, Math.max(min, next)) : next);
  };
  const arrow = "h-3 w-4 items-center justify-center border border-[#a0a0a0] bg-[#e1e1e1] hover:bg-[#e5f1fb] active:bg-[#cce4f7]";
  return (
    <View>
      <View class={arrow} accessibilityLabel={`${props.param.name} 加1`} onPress={() => step(1)}>
        <Text class="text-[8px] text-[#606060]">▴</Text>
      </View>
      <View class={arrow} accessibilityLabel={`${props.param.name} 减1`} onPress={() => step(-1)}>
        <Text class="text-[8px] text-[#606060]">▾</Text>
      </View>
    </View>
  );
}

export function openIndicatorParams() {
  const names = chartStudies();
  maDraft.set(maAlgorithm.get());
  maMenuOpen.set(false);
  const first = names.find((name) => {
    const entry = libraryEntry(name === "均线" ? "MA组合" : name);
    return entry && entry.params.length > 0;
  });
  selectParamStudy(first === "均线" ? "MA组合" : first ?? "K线");
  indicatorParamOpen.set(true);
}

/** Shows a study's parameters: those in use, or with `system` those it was written with. */
function selectParamStudy(name: string, system = false) {
  const entry = name === "K线" ? libraryEntry("K线") : libraryEntry(name);
  paramStudy.set(name);
  if (!entry || entry.encrypted) {
    paramDraft.set([]);
    return;
  }
  try {
    const detail = Core.formulaLibraryEntry(entry.category, entry.file);
    paramDraft.set((system ? detail.params : boundParams(detail)).map((param) => ({ ...param })));
  } catch (error) {
    paramDraft.set([]);
    setNotice(String(error));
  }
}

export function openFormulaEditor(category: string, file: string) {
  editorCategory.set(category);
  editorFile.set(file);
  insertKind.set("");
  caret = { start: 0, end: 0 };
  editorTab.set("code");
  if (!file) {
    editorName.set("");
    editorDesc.set("");
    editorCode.set("");
    editorProperty.set(category === "K线形态" || category === "趋势分析" ? 1 : 0);
    editorParams.set(emptyParams());
    editorSystem.set(false);
    editorNote.set("新建公式写入本机指标库，不改动本地数据目录。");
    indicatorEditorOpen.set(true);
    return;
  }
  try {
    const detail = Core.formulaLibraryEntry(category, file);
    if (detail.encrypted) {
      setNotice(`${detail.name} 是加密公式，源码不可读。`);
      return;
    }
    editorName.set(detail.name);
    editorDesc.set(detail.description);
    editorCode.set(detail.code);
    editorProperty.set(detail.property);
    editorParams.set(padParams(detail.params));
    editorSystem.set(Core.formulaIsSystem(category, file));
    editorNote.set("");
    indicatorEditorOpen.set(true);
  } catch (error) {
    editorNote.set(String(error));
    setNotice(String(error));
  }
}

function saveEditor() {
  const name = editorName().trim();
  if (!name) {
    editorNote.set("请填写指标名称。");
    return;
  }
  try {
    Core.formulaCheck(editorCode());
    const file = editorFile() || `${name}.XTRD`;
    Core.saveFormulaEntry(
      editorCategory(),
      file,
      editorDesc(),
      editorCode(),
      editorParams().filter((param) => param.name.trim()),
      editorProperty(),
    );
    invalidateFormulaLibrary();
    indicatorEditorOpen.set(false);
    setNotice(`已保存指标 ${name}`);
  } catch (error) {
    editorNote.set(String(error));
  }
}

function restoreSystemFormula() {
  if (!editorSystem() || !editorFile()) {
    editorNote.set("当前公式没有系统原件。");
    return;
  }
  try {
    Core.deleteFormulaEntry(editorCategory(), editorFile());
    invalidateFormulaLibrary();
    openFormulaEditor(editorCategory(), editorFile());
    editorNote.set("已恢复系统指标。");
  } catch (error) {
    editorNote.set(String(error));
  }
}

/** What goes into the code: a function with its argument names, a modifier behind its comma. */
function insertText(kind: InsertKind, [name, usage]: InsertItem): string {
  if (kind === "函数") return usage.match(/^[A-Z_0-9]+\([^)]*\)/)?.[0] ?? name;
  if (kind === "图标") return `DRAWICON(CLOSE>OPEN,LOW,'${name}');`;
  const before = editorCode().slice(0, caret.start).trimEnd();
  return !before || /[,;:(]$/.test(before) ? name : `,${name}`;
}

/** Puts an entry of the insert list at the caret, in place of the selection. */
function insertAtCaret(kind: InsertKind, item: InsertItem) {
  const text = insertText(kind, item);
  if (codeInput) {
    codeInput.focus();
    codeInput.insertText(text);
  } else {
    const code = editorCode();
    editorCode.set(`${code.slice(0, caret.start)}${text}${code.slice(caret.end)}`);
  }
  insertKind.set("");
}

function openInsert(kind: InsertKind) {
  editorNote.set("");
  editorTab.set("code");
  insertFilter.set("");
  insertPick.set("");
  insertKind.set(insertKind() === kind ? "" : kind);
}

/** The list over the editor's button row: a press shows what an entry does, a double press inserts it. */
function InsertPanel(props: { kind: InsertKind }) {
  const { kind } = props;
  const rows = () => {
    const wanted = insertFilter().trim().toUpperCase();
    return INSERTS[kind].filter(([name, usage]) => !wanted || name.includes(wanted) || usage.toUpperCase().includes(wanted));
  };
  const picked = () => INSERTS[kind].find(([name]) => name === insertPick());
  return (
    <View class="absolute inset-x-3 bottom-11 z-20 border border-[#808080] bg-[#f0f0f0] p-2" style={{ height: 250 }} accessibilityLabel={`插入${kind}`}>
      <View class="mb-1 flex-row items-center gap-2">
        <Text class="text-xs text-black">{`插入${kind}`}</Text>
        {kind === "函数" ? <Input plain value={insertFilter()} placeholder="输入函数名或说明查找" accessibilityLabel="查找函数" onChange={insertFilter.set} /> : kind === "图标" ? <Input plain value={insertFilter()} placeholder="输入图标编号或说明查找" accessibilityLabel="查找图标" onChange={insertFilter.set} /> : <View class="flex-1" />}
      </View>
      {kind === "图标" ? (
        <View class="min-h-0 flex-1 flex-col gap-1">
          <Scroll class="min-h-0 flex-1 border border-[#a0a0a0] bg-white p-1">
            <View class="flex-row flex-wrap">
              {rows().map((item) => (
                <View
                  class={`h-11 w-12 items-center justify-center ${insertPick() === item[0] ? "bg-[#0078d7]" : "hover:bg-[#e5f3ff] active:bg-[#cce4f7]"}`}
                  accessibilityLabel={`图标 ${item[0]}`}
                  onPress={(event) => {
                    if (event.clickCount === 2) insertAtCaret(kind, item);
                    else insertPick.set(item[0]);
                  }}
                >
                  <Image src={FORMULA_ICONS[Number(item[0].slice(3)) - 1]} style={{ width: 20, height: 20 }} />
                  <Text class={insertPick() === item[0] ? "text-white" : "text-black"} style={{ fontSize: 10 }}>{item[0]}</Text>
                </View>
              ))}
            </View>
          </Scroll>
          <Text class="text-xs text-black">{picked() ? `${picked()![0]}  ${picked()![1]}` : `共 ${FORMULA_ICONS.length} 个图标，单击选择，双击插入到光标处。`}</Text>
        </View>
      ) : <View class="min-h-0 flex-1 flex-row gap-2">
        <Scroll class="w-56 border border-[#a0a0a0] bg-white">
          {rows().map((item) => (
            <View
              class={`h-5 justify-center px-2 ${insertPick() === item[0] ? "bg-[#0078d7]" : "hover:bg-[#e5f3ff] active:bg-[#cce4f7]"}`}
              accessibilityLabel={`${kind} ${item[0]}`}
              onPress={(event) => {
                if (event.clickCount === 2) insertAtCaret(kind, item);
                else insertPick.set(item[0]);
              }}
            >
              <Text class={`text-xs ${insertPick() === item[0] ? "text-white" : "text-black"}`}>{kind === "声音" ? item[1] : item[0]}</Text>
            </View>
          ))}
        </Scroll>
        <Scroll class="min-w-0 flex-1 border border-[#a0a0a0] bg-white p-2">
          <Text class="text-xs text-black">{picked()?.[1] ?? "单击查看说明，双击插入到光标处。"}</Text>
        </Scroll>
      </View>}
      <View class="mt-2 flex-row justify-end gap-2">
        {kind === "声音" ? <Btn label="试听" onPress={() => void Core.playSound("default.wav")} /> : null}
        <Btn
          label="插入"
          primary
          disabled={!picked()}
          onPress={() => {
            const item = picked();
            if (item) insertAtCaret(kind, item);
          }}
        />
        <Btn label="关闭" onPress={() => insertKind.set("")} />
      </View>
    </View>
  );
}

function Frame(props: { title: string; width: number; height: number; onClose: () => void; children: any }) {
  return (
    <View class="absolute inset-0 z-50 items-center justify-center" style={{ backgroundColor: "rgba(0,0,0,0.25)" }}>
      <View
        class="border border-[#808080] bg-[#f0f0f0]"
        style={{ width: props.width, height: props.height }}
        accessibilityLabel={props.title}
      >
        <View class="h-7 flex-row items-center justify-between border-b border-[#a0a0a0] bg-[#e4e4e4] px-2">
          <Text class="text-sm text-black">{props.title}</Text>
          <Text class="text-sm text-black" accessibilityLabel="关闭" onPress={props.onClose}>
            ×
          </Text>
        </View>
        <View class="relative min-h-0 flex-1">{props.children}</View>
      </View>
    </View>
  );
}

function ManagerBody() {
  const entries = () => formulasOf(managerCategory());
  const selected = () => entries().find((entry) => entry.file === managerFile());
  const detail = (): FormulaLibraryDetailDto | null => {
    const entry = selected();
    if (!entry || entry.encrypted) return null;
    try {
      return Core.formulaLibraryEntry(entry.category, entry.file);
    } catch {
      return null;
    }
  };
  return (
    <View class="relative min-h-0 flex-1 bg-[#f0f0f0]">
      <View class="h-7 flex-row items-center gap-3 border-b border-[#c0c0c0] px-2">
        <Text class="text-sm text-black" onPress={() => setNotice("分组按QuantFalcon的指标分类排列。自己新建的指标在“自编”。")}>
          分组管理
        </Text>
        <Text class="text-sm text-black" onPress={() => importMenuOpen.set(!importMenuOpen())}>
          导入导出
        </Text>
      </View>
      {importMenuOpen() ? (
        <View class="absolute left-16 top-7 z-10 w-44 border border-[#808080] bg-[#f0f0f0] py-1">
          {(
            [
              ["导入", "import"],
              ["导出", "export"],
              ["备份指标公式", "backup"],
              ["恢复指标公式", "restore"],
              ["云备份指标公式", "cloud"],
            ] as const
          ).map(([label, action]) => (
            <Text
              class="px-3 py-1 text-sm text-black"
              onPress={() => {
                importMenuOpen.set(false);
                const entry = selected();
                try {
                  if (action === "cloud") {
                    Core.cloudBackupFormulaLibrary();
                    return;
                  }
                  if (action === "backup") {
                    managerNote.set(`已备份到 ${Core.backupFormulaLibrary()}`);
                    return;
                  }
                  if (action === "restore") {
                    managerNote.set(`已恢复 ${Core.restoreFormulaLibrary()}`);
                    invalidateFormulaLibrary();
                    return;
                  }
                  if (!entry) {
                    managerNote.set("请先选择公式。");
                    return;
                  }
                  if (action === "export") {
                    const dest = exportPath().trim();
                    if (!dest) {
                      managerPathMode.set("export");
                      managerNote.set("请填写导出路径。");
                      return;
                    }
                    Core.exportFormulaEntry(entry.category, entry.file, dest);
                    managerNote.set(`已导出 ${entry.name}`);
                    return;
                  }
                  const source = importPath().trim();
                  if (!source) {
                    managerPathMode.set("import");
                    managerNote.set("请填写导入路径。");
                    return;
                  }
                  Core.importFormulaEntry(managerCategory(), source);
                  invalidateFormulaLibrary();
                  managerNote.set("已导入公式。");
                } catch (error) {
                  managerNote.set(String(error));
                }
              }}
            >
              {label}
            </Text>
          ))}
        </View>
      ) : null}
      <View class="min-h-0 flex-1 flex-row px-2 py-2">
        <Scroll class="w-64 border border-[#808080] bg-white">
          {categories().map((category) => (
            <View>
              <Text
                class={`px-1 py-0.5 text-sm ${category === managerCategory() && !managerFile() ? "bg-[#0078d7] text-white" : "text-black hover:bg-[#e5f3ff] active:bg-[#cce4f7]"}`}
                onPress={() => {
                  managerCategory.set(category);
                  managerExpanded.set(managerExpanded() === category ? "" : category);
                  managerFile.set("");
                }}
              >
                {`${managerExpanded() === category ? "⊟" : "⊞"} ${category}`}
              </Text>
              {managerExpanded() === category
                ? formulasOf(category).map((entry) => (
                    <Text
                      class={`px-4 py-0.5 text-sm ${entry.file === managerFile() ? "bg-[#0078d7] text-white" : "text-black hover:bg-[#e5f3ff] active:bg-[#cce4f7]"}`}
                      onPress={() => {
                        managerCategory.set(category);
                        managerFile.set(entry.file);
                      }}
                    >
                      {entry.name}
                    </Text>
                  ))
                : null}
            </View>
          ))}
        </Scroll>
        <View class="ml-2 min-h-0 flex-1 border border-[#808080] bg-white">
          <Scroll class="min-h-0 flex-1">
            {entries().map((entry) => (
              <Text
               
                class={`px-2 py-0.5 text-sm ${entry.file === (selected()?.file ?? "") ? "bg-[#0078d7] text-white" : "text-black hover:bg-[#e5f3ff] active:bg-[#cce4f7]"}`}
                onPress={() => managerFile.set(entry.file)}
              >
                {entry.encrypted ? `${entry.name} [加密]` : entry.name}
              </Text>
            ))}
          </Scroll>
        </View>
      </View>
      <Scroll class="mx-2 mb-1 h-24 border border-[#808080] bg-white px-2 py-1">
        <Text class="text-xs text-black">
          {selected()?.encrypted
            ? `${selected()?.name ?? ""} 是加密公式，源码不可读。`
            : detail()?.description || (selected() ? "该指标没有说明。" : "选择一个指标查看说明。")}
        </Text>
      </Scroll>
      {managerPathMode() ? (
        <View class="flex-row items-center gap-2 px-2 pb-1">
          <Input
            plain
            value={managerPathMode() === "import" ? importPath() : exportPath()}
            placeholder={managerPathMode() === "import" ? "导入路径" : "导出路径"}
            accessibilityLabel={managerPathMode() === "import" ? "导入路径" : "导出路径"}
            onChange={managerPathMode() === "import" ? importPath.set : exportPath.set}
          />
        </View>
      ) : null}
      <View class="h-10 flex-row items-center gap-2 px-2">
        <Button label="新建" size="sm" onPress={() => openFormulaEditor(userCategories().includes(managerCategory()) ? managerCategory() : OWN_CATEGORY, "")} />
        <Button
          label="修改"
          size="sm"
          onPress={() => {
            const entry = selected();
            if (!entry) return;
            openFormulaEditor(entry.category, entry.file);
          }}
        />
        <Button
          label="删除"
          size="sm"
          onPress={() => {
            const entry = selected();
            if (!entry) return;
            try {
              const removed = Core.deleteFormulaEntry(entry.category, entry.file);
              invalidateFormulaLibrary();
              managerNote.set(
                removed
                  ? `已删除本机公式 ${entry.name}`
                  : Core.formulaIsSystem(entry.category, entry.file)
                    ? `${entry.name} 是系统指标，不能删除。`
                    : "没有可删除的本机公式。",
              );
            } catch (error) {
              managerNote.set(String(error));
            }
          }}
        />
        <Button label="云分享" size="sm" onPress={() => setNotice("云分享未接入。")} />
        <View class="flex-1" />
        <Button label="关闭" size="sm" onPress={() => indicatorManagerOpen.set(false)} />
      </View>
      {managerNote() ? <Text class="px-2 pb-1 text-xs text-black">{managerNote()}</Text> : null}
    </View>
  );
}

export function FormulaManagerPage() {
  return (
    <View class="min-h-0 flex-1 bg-[#f0f0f0]">
      <ManagerBody />
    </View>
  );
}

function EditorDialog() {
  const rows = () => editorParams();
  return (
    <Frame title="麦语言公式编辑器" width={760} height={620} onClose={() => indicatorEditorOpen.set(false)}>
      <View class="min-h-0 flex-1 px-3 py-2">
        <View class="flex-row gap-3">
          <View class="min-w-0 flex-1 gap-1">
            <View class="flex-row items-center gap-2">
              <Text class="w-10 text-sm text-black">名称</Text>
              <Input plain value={editorName()} accessibilityLabel="名称" onChange={editorName.set} />
            </View>
            <View class="flex-row items-center gap-2">
              <Text class="w-10 text-sm text-black">描述</Text>
              <Input plain value={editorDesc()} accessibilityLabel="描述" onChange={editorDesc.set} />
            </View>
            <View class="flex-row items-center gap-2">
              <Text class="w-10 text-sm text-black">属性</Text>
              <View class="relative">
                <Text
                  class="border border-[#808080] bg-white px-2 py-1 text-sm text-black"
                  onPress={() => propertyMenuOpen.set(!propertyMenuOpen())}
                >
                  {`${editorProperty() === 1 ? "主图指标" : "副图指标"}  ▾`}
                </Text>
                {propertyMenuOpen() ? (
                  <View class="absolute left-0 top-7 z-10 w-28 border border-[#808080] bg-white">
                    <Text
                      class="px-2 py-1 text-sm text-black"
                      onPress={() => {
                        editorProperty.set(1);
                        propertyMenuOpen.set(false);
                      }}
                    >
                      主图指标
                    </Text>
                    <Text
                      class="px-2 py-1 text-sm text-black"
                      onPress={() => {
                        editorProperty.set(0);
                        propertyMenuOpen.set(false);
                      }}
                    >
                      副图指标
                    </Text>
                  </View>
                ) : null}
              </View>
              <Button label="恢复系统指标" size="sm" onPress={restoreSystemFormula} />
            </View>
            <Text class="text-xs text-[#404040]">如何把指标转化为量化模型，看回测报告，做自动交易</Text>
          </View>
          <View class="w-72 border border-[#808080] bg-white">
            <View class="flex-row border-b border-[#c0c0c0] bg-[#f0f0f0]">
              {["参数", "名称", "最小值", "最大值", "缺省值"].map((label) => (
                <Text class="flex-1 px-1 py-0.5 text-xs text-black">
                  {label}
                </Text>
              ))}
            </View>
            {rows().map((param, index) => (
              <View class="flex-row items-center">
                <Text class="w-8 px-1 text-xs text-black">{`${index + 1}`}</Text>
                <Input
                  plain
                  value={param.name}
                  accessibilityLabel={`参数${index + 1}名称`}
                  onChange={(value) => {
                    const next = rows().map((item, itemIndex) => (itemIndex === index ? { ...item, name: value } : item));
                    editorParams.set(next);
                  }}
                />
                <Input
                  plain
                  value={String(param.min)}
                  accessibilityLabel={`参数${index + 1}最小值`}
                  onChange={(value) => {
                    const next = rows().map((item, itemIndex) =>
                      itemIndex === index ? { ...item, min: Number(value) || 0 } : item,
                    );
                    editorParams.set(next);
                  }}
                />
                <Input
                  plain
                  value={String(param.max)}
                  accessibilityLabel={`参数${index + 1}最大值`}
                  onChange={(value) => {
                    const next = rows().map((item, itemIndex) =>
                      itemIndex === index ? { ...item, max: Number(value) || 0 } : item,
                    );
                    editorParams.set(next);
                  }}
                />
                <Input
                  plain
                  value={String(param.default)}
                  accessibilityLabel={`参数${index + 1}缺省值`}
                  onChange={(value) => {
                    const next = rows().map((item, itemIndex) =>
                      itemIndex === index ? { ...item, default: Number(value) || 0 } : item,
                    );
                    editorParams.set(next);
                  }}
                />
              </View>
            ))}
          </View>
        </View>
        <View class="mt-2 flex-row gap-2">
          <Text
            class={`px-2 py-1 text-sm ${editorTab() === "code" ? "bg-white text-black" : "text-[#404040]"}`}
            onPress={() => editorTab.set("code")}
          >
            指标公式
          </Text>
          <Text
            class={`px-2 py-1 text-sm ${editorTab() === "desc" ? "bg-white text-black" : "text-[#404040]"}`}
            onPress={() => editorTab.set("desc")}
          >
            公式说明
          </Text>
        </View>
        <View class="min-h-0 flex-1 flex-row border border-[#808080] bg-white">
          {editorTab() === "code" ? (
            <CodeArea
              value={editorCode()}
              accessibilityLabel="指标公式"
              onChange={(code) => {
                // The result of the last check no longer holds.
                if (editorNote()) editorNote.set("");
                editorCode.set(code);
              }}
              onCaret={(start, end) => {
                caret = { start, end };
              }}
              inputRef={(input) => {
                codeInput = input;
              }}
            />
          ) : (
            <TextArea value={editorDesc()} accessibilityLabel="公式说明" onChange={editorDesc.set} />
          )}
        </View>
        {editorNote() ? <Text class="text-xs text-black">{editorNote()}</Text> : null}
        <View class="mt-2 flex-row items-center gap-2">
          <Button
            label="语法检测"
            size="sm"
            onPress={() => {
              try {
                const count = Core.formulaCheck(editorCode());
                editorNote.set(`语法检测通过，${count} 条语句。`);
              } catch (error) {
                editorNote.set(String(error));
              }
            }}
          />
          <Button label="插入函数" size="sm" onPress={() => openInsert("函数")} />
          <Button label="颜色" size="sm" onPress={() => openInsert("颜色")} />
          <Button label="线型" size="sm" onPress={() => openInsert("线型")} />
          <Button label="图标" size="sm" onPress={() => openInsert("图标")} />
          <Button label="声音" size="sm" onPress={() => openInsert("声音")} />
          <View class="flex-1" />
          <Button label="确定" size="sm" variant="primary" onPress={saveEditor} />
          <Button label="取消" size="sm" onPress={() => indicatorEditorOpen.set(false)} />
        </View>
      </View>
      {insertKind() ? <InsertPanel kind={insertKind() || "函数"} /> : null}
    </Frame>
  );
}

function CommonDialog() {
  const category = () => indicatorCommonCategory();
  const right = () => commonDraft()[category()] ?? [];
  return (
    <Frame
      title={`设置常用指标 - ${category()}`}
      width={640}
      height={460}
      onClose={() => indicatorCommonOpen.set(false)}
    >
      <View class="min-h-0 flex-1 flex-row px-3 py-3">
        <Scroll class="w-52 border border-[#808080] bg-white">
          {categories().map((name) => (
            <View>
              <Text
                class={`px-1 py-0.5 text-sm ${name === category() ? "bg-[#0078d7] text-white" : "text-black hover:bg-[#e5f3ff] active:bg-[#cce4f7]"}`}
                onPress={() => indicatorCommonCategory.set(name)}
              >
                {`⊞ ${name}`}
              </Text>
              {name === category()
                ? formulasOf(name).map((entry) => (
                    <Text
                      class={`px-4 py-0.5 text-sm ${entry.name === commonPick() ? "bg-[#0078d7] text-white" : "text-black hover:bg-[#e5f3ff] active:bg-[#cce4f7]"}`}
                      onPress={() => commonPick.set(entry.name)}
                    >
                      {entry.name}
                    </Text>
                  ))
                : null}
            </View>
          ))}
        </Scroll>
        <View class="w-24 items-center justify-center gap-2">
          <Button
            label="选入 >>"
            size="sm"
            onPress={() => {
              const name = commonPick();
              if (!name || right().includes(name)) return;
              commonDraft.set({ ...commonDraft(), [category()]: [...right(), name] });
            }}
          />
          <Button
            label="<< 选出"
            size="sm"
            onPress={() => {
              const name = commonChosen();
              commonDraft.set({
                ...commonDraft(),
                [category()]: right().filter((item) => item !== name),
              });
            }}
          />
          <View class="h-6" />
          <Button
            label="上移"
            size="sm"
            onPress={() => {
              const index = right().indexOf(commonChosen());
              if (index <= 0) return;
              const next = [...right()];
              [next[index - 1], next[index]] = [next[index], next[index - 1]];
              commonDraft.set({ ...commonDraft(), [category()]: next });
            }}
          />
          <Button
            label="下移"
            size="sm"
            onPress={() => {
              const index = right().indexOf(commonChosen());
              if (index < 0 || index >= right().length - 1) return;
              const next = [...right()];
              [next[index + 1], next[index]] = [next[index], next[index + 1]];
              commonDraft.set({ ...commonDraft(), [category()]: next });
            }}
          />
        </View>
        <Scroll class="min-h-0 flex-1 border border-[#808080] bg-white">
          {right().map((item) => (
            <Text
             
              class={`px-2 py-0.5 text-sm ${item === commonChosen() ? "bg-[#0078d7] text-white" : "text-black hover:bg-[#e5f3ff] active:bg-[#cce4f7]"}`}
              onPress={() => commonChosen.set(item)}
            >
              {item}
            </Text>
          ))}
        </Scroll>
      </View>
      <View class="h-10 flex-row items-center justify-end gap-2 px-3">
        <Button
          label="确定"
          size="sm"
          onPress={() => {
            try {
              Core.saveFormulaCommonIndexes(
                categories().map((name) => ({ category: name, names: commonDraft()[name] ?? [] })),
              );
              invalidateFormulaLibrary();
              indicatorCommonOpen.set(false);
              setNotice("已保存常用指标。");
            } catch (error) {
              setNotice(String(error));
            }
          }}
        />
        <Button label="取消" size="sm" onPress={() => indicatorCommonOpen.set(false)} />
      </View>
    </Frame>
  );
}

function ParamDialog() {
  const studies = () =>
    ["K线", ...new Set(chartStudies())].map((name) => (name === "均线" ? "MA组合" : name));
  const rows = () => {
    const padded = paramDraft().map((param) => ({ ...param }));
    while (padded.length < 6) padded.push({ name: "", min: 0, max: 0, default: 0 });
    return padded.slice(0, 6);
  };
  const selectedEntry = () => {
    const name = paramStudy();
    const entry = name === "K线" ? libraryEntry("K线") : libraryEntry(name);
    return entry && !entry.encrypted ? entry : null;
  };
  const showDescription = () => {
    const entry = selectedEntry();
    if (!entry) {
      setNotice("当前指标没有说明。");
      return;
    }
    try {
      const detail = Core.formulaLibraryEntry(entry.category, entry.file);
      setNotice(detail.description || `${entry.name} 没有说明。`);
    } catch (error) {
      setNotice(String(error));
    }
  };
  const editFormula = () => {
    const entry = selectedEntry();
    if (entry) openFormulaEditor(entry.category, entry.file);
  };
  return (
    <Frame title="指标参数修改" width={593} height={384} onClose={() => indicatorParamOpen.set(false)}>
      <View class="min-h-0 flex-1 flex-row gap-2 px-3 py-2">
        <Scroll class="w-40 border border-[#a0a0a0] bg-white">
          {studies().map((name) => (
            <Text
              class={`px-2 py-0.5 text-sm ${name === paramStudy() ? "bg-[#0078d7] text-white" : "text-black hover:bg-[#e5f3ff] active:bg-[#cce4f7]"}`}
              onPress={() => selectParamStudy(name)}
            >
              {name}
            </Text>
          ))}
        </Scroll>
        <View class="min-w-0 flex-1">
          <View class="border border-[#c0c0c0] px-2 pb-2 pt-1" style={{ borderRadius: 3 }}>
            <Text class="mb-1 text-xs text-black">参数</Text>
            <View class="flex-row px-1 pb-1">
              <Text class="w-24 text-sm text-black">名称</Text>
              <Text class="flex-1 text-sm text-black">当前值</Text>
            </View>
            <View class="gap-0.5">
              {rows().map((param, index) => (
                <View class="flex-row items-center gap-1">
                  <View class="h-6 w-24 justify-center border border-[#a0a0a0] bg-white px-1">
                    <Text class="text-sm text-black">{param.name}</Text>
                  </View>
                  <View class="h-6 flex-1 flex-row items-center">
                    <Input
                      plain
                      value={String(param.default)}
                      accessibilityLabel={param.name || `参数${index + 1}`}
                      onChange={(value) => {
                        const next = paramDraft().map((item, itemIndex) =>
                          itemIndex === index ? { ...item, default: Number(value) || 0 } : item,
                        );
                        paramDraft.set(next);
                      }}
                    />
                  </View>
                  {param.name ? (
                    <Stepper
                      param={param}
                      onStep={(value) => paramDraft.set(paramDraft().map((item, at) => (at === index ? { ...item, default: value } : item)))}
                    />
                  ) : null}
                </View>
              ))}
            </View>
          </View>
        </View>
        <View class="w-44 gap-2">
          <View class="border border-[#c0c0c0] px-2 py-1" style={{ borderRadius: 3 }}>
            <Text class="text-xs text-black">MA组合的算法</Text>
            <View
              class="mt-1 h-6 justify-center border border-[#a0a0a0] bg-white px-1 hover:bg-[#e5f1fb] active:bg-[#cce4f7]"
              accessibilityLabel="选择MA组合的算法"
              onPress={() => maMenuOpen.set(!maMenuOpen())}
            >
              <Text class="text-sm text-[#404040]">{`${maDraft()} ▾`}</Text>
            </View>
            {maMenuOpen() ? (
              <View class="border border-[#a0a0a0] bg-white">
                {MA_ALGORITHMS.map((name) => (
                  <Text
                    class={`px-1 py-0.5 text-sm ${name === maDraft() ? "bg-[#0078d7] text-white" : "text-black hover:bg-[#e5f3ff] active:bg-[#cce4f7]"}`}
                    accessibilityLabel={`算法 ${name}`}
                    onPress={() => {
                      maDraft.set(name);
                      maMenuOpen.set(false);
                    }}
                  >
                    {name}
                  </Text>
                ))}
              </View>
            ) : null}
          </View>
          <View class="border border-[#a0a0a0] bg-[#e1e1e1] hover:bg-[#e5f1fb] active:bg-[#cce4f7] py-1" accessibilityLabel="指标说明" onPress={showDescription}>
            <Text class="text-center text-sm text-black">指标说明</Text>
          </View>
          <View class="border border-[#a0a0a0] bg-[#e1e1e1] hover:bg-[#e5f1fb] active:bg-[#cce4f7] py-1" accessibilityLabel="编辑指标公式" onPress={editFormula}>
            <Text class="text-center text-sm text-black">编辑指标公式</Text>
          </View>
          <View
            class="border border-[#a0a0a0] bg-[#e1e1e1] hover:bg-[#e5f1fb] active:bg-[#cce4f7] py-1"
            accessibilityLabel="引用系统参数"
            onPress={() => selectParamStudy(paramStudy(), true)}
          >
            <Text class="text-center text-sm text-black">引用系统参数</Text>
          </View>
        </View>
      </View>
      <View class="h-10 flex-row items-center justify-end gap-3 px-4">
        <View
          class="border border-[#0078d4] bg-[#e5f1fb] active:bg-[#cce4f7] px-6 py-0.5"
          accessibilityLabel="确定"
          onPress={() => {
            if (maDraft() !== maAlgorithm.get()) maAlgorithm.set(maDraft());
            if (paramDraft().length > 0) void applyFormulaParams(paramStudy(), paramDraft());
            indicatorParamOpen.set(false);
          }}
        >
          <Text class="text-sm text-black">确定</Text>
        </View>
        <View class="border border-[#a0a0a0] bg-[#e1e1e1] hover:bg-[#e5f1fb] active:bg-[#cce4f7] px-6 py-0.5" accessibilityLabel="取消" onPress={() => indicatorParamOpen.set(false)}>
          <Text class="text-sm text-black">取消</Text>
        </View>
      </View>
    </Frame>
  );
}

const overlayCategory = signal("K线形态");
const overlayExpanded = signal("K线形态");
const overlayPick = signal("");
const overlayChosen = signal("");
const overlayDraft = signal<FormulaParamDto[]>([]);
let overlayChanged = false;

function OverlayDialog() {
  const treeCategories = categories();
  const overlays = () => ["K线", ...(activeHyperToolbar() ? hyperMainStudies() : klineMainOverlays()).map((name) => (name === "均线" ? "MA组合" : name))];
  const pickedEntry = () => {
    const name = overlayPick();
    return name ? libraryEntry(name) : undefined;
  };
  const pick = (name: string) => {
    overlayPick.set(name);
    const entry = pickedEntry();
    try {
      overlayDraft.set(entry && !entry.encrypted ? boundParams(Core.formulaLibraryEntry(entry.category, entry.file)).map((param) => ({ ...param })) : []);
    } catch {
      overlayDraft.set([]);
    }
    overlayChanged = false;
  };
  const change = (index: number, value: number) => {
    overlayChanged = true;
    overlayDraft.set(overlayDraft().map((item, at) => (at === index ? { ...item, default: value } : item)));
  };
  /** Keeps changed parameters; a study already on the chart is drawn again with them. */
  const keepParams = () => {
    const entry = pickedEntry();
    if (!entry || !overlayChanged) return;
    overlayChanged = false;
    if (chartStudies().includes(entry.name === "MA组合" ? "均线" : entry.name)) void applyFormulaParams(entry.name, overlayDraft());
    else indicatorParams.set({ ...indicatorParams.get(), [entry.name]: overlayDraft() });
  };
  const addSelected = () => {
    const entry = pickedEntry();
    if (!entry) return;
    keepParams();
    const target = hyperStudyTarget();
    const pane = entry.property === 1
      ? "main"
      : activeHyperToolbar()
        ? (typeof target === "number" ? target : 1)
        : Math.max(0, klineSubPanes().length - 1);
    void applyChartStudy(entry.name, pane);
  };
  const removeChosen = () => {
    const name = overlayChosen();
    if (!name || name === "K线") return;
    removeChartStudy(name === "MA组合" ? "均线" : name, "main");
    overlayChosen.set("");
  };
  const showDescription = () => {
    const entry = pickedEntry();
    if (!entry) {
      setNotice("请先选择指标。");
      return;
    }
    try {
      const detail = Core.formulaLibraryEntry(entry.category, entry.file);
      setNotice(detail.description || `${entry.name} 没有说明。`);
    } catch (error) {
      setNotice(String(error));
    }
  };
  const editFormula = () => {
    const entry = pickedEntry();
    if (entry) openFormulaEditor(entry.category, entry.file);
  };
  const paramRows = () => {
    const rows = overlayDraft().map((param) => ({ ...param }));
    while (rows.length < 6) rows.push({ name: "", min: 0, max: 0, default: 0 });
    return rows.slice(0, 6);
  };
  return (
    <Frame title="叠加技术指标" width={857} height={474} onClose={() => indicatorOverlayOpen.set(false)}>
      <View class="min-h-0 flex-1 flex-row gap-2 px-3 py-2">
        <Scroll class="w-60 border border-[#808080] bg-white">
          {treeCategories.map((category) => (
            <View>
              <Text
                class="px-1 py-0.5 text-sm text-black"
                onPress={() => overlayExpanded.set(overlayExpanded() === category ? "" : category)}
              >
                {`${overlayExpanded() === category ? "⊟" : "⊞"} ${category}`}
              </Text>
              {overlayExpanded() === category
                ? formulasOf(category).map((entry) => (
                    <Text
                      class={`px-4 py-0.5 text-sm ${overlayPick() === entry.name ? "bg-[#0078d7] text-white" : "text-black hover:bg-[#e5f3ff] active:bg-[#cce4f7]"}`}
                      onPress={() => {
                        overlayCategory.set(category);
                        pick(entry.name);
                      }}
                    >
                      {entry.encrypted ? `${entry.name} [加密]` : entry.name}
                    </Text>
                  ))
                : null}
            </View>
          ))}
        </Scroll>
        <View class="w-24 items-center justify-center gap-3">
          <View class="border border-[#a0a0a0] bg-[#e1e1e1] hover:bg-[#e5f1fb] active:bg-[#cce4f7] px-3 py-1" accessibilityLabel="选入" onPress={addSelected}>
            <Text class="text-sm text-black">选入 &gt;&gt;</Text>
          </View>
          <View class="border border-[#a0a0a0] bg-[#e1e1e1] hover:bg-[#e5f1fb] active:bg-[#cce4f7] px-3 py-1" accessibilityLabel="选出" onPress={removeChosen}>
            <Text class="text-sm text-black">&lt;&lt; 选出</Text>
          </View>
        </View>
        <Scroll class="min-h-0 w-44 border border-[#808080] bg-white">
          {overlays().map((name) => (
            <Text
              class={`px-2 py-0.5 text-sm ${overlayChosen() === name ? "bg-[#0078d7] text-white" : "text-black hover:bg-[#e5f3ff] active:bg-[#cce4f7]"}`}
              onPress={() => overlayChosen.set(name)}
            >
              {name}
            </Text>
          ))}
        </Scroll>
        <View class="min-w-0 flex-1">
          <View class="border border-[#c0c0c0] px-2 pb-2 pt-1" style={{ borderRadius: 3 }}>
            <Text class="mb-1 text-xs text-black">页面参数</Text>
            <View class="gap-0.5">
              {paramRows().map((param, index) => (
                <View class="flex-row items-center gap-1">
                  <View class="h-6 flex-1 justify-center border border-[#a0a0a0] bg-white px-1">
                    <Text class="text-sm text-black">{param.name}</Text>
                  </View>
                  <View class="h-6 w-16 flex-row items-center">
                    {param.name ? (
                      <Input
                        plain
                        value={String(param.default)}
                        accessibilityLabel={`页面参数 ${param.name}`}
                        onChange={(value) => change(index, Number(value) || 0)}
                      />
                    ) : null}
                  </View>
                  {param.name ? <Stepper param={param} onStep={(value) => change(index, value)} /> : null}
                </View>
              ))}
            </View>
          </View>
          <View class="mt-2 border border-[#a0a0a0] bg-[#e1e1e1] hover:bg-[#e5f1fb] active:bg-[#cce4f7] py-1" accessibilityLabel="指标说明" onPress={showDescription}>
            <Text class="text-center text-sm text-black">指标说明</Text>
          </View>
          <View class="mt-1 border border-[#a0a0a0] bg-[#e1e1e1] hover:bg-[#e5f1fb] active:bg-[#cce4f7] py-1" accessibilityLabel="编辑指标公式" onPress={editFormula}>
            <Text class="text-center text-sm text-black">编辑指标公式</Text>
          </View>
        </View>
      </View>
      <View class="h-10 flex-row items-center justify-end px-4">
        <View class="border border-[#0078d4] bg-[#e5f1fb] active:bg-[#cce4f7] px-8 py-0.5" accessibilityLabel="确定" onPress={() => { keepParams(); indicatorOverlayOpen.set(false); }}>
          <Text class="text-sm text-black">确定</Text>
        </View>
      </View>
    </Frame>
  );
}

export function IndicatorDialogs() {
  effect(() => {
    if (!indicatorCommonOpen()) return;
    if (Object.keys(commonDraft()).length > 0) return;
    const draft: Record<string, string[]> = {};
    for (const row of formulaCommonIndexes()) draft[row.category] = [...row.names];
    for (const categoryName of categories()) {
      if (!draft[categoryName]) draft[categoryName] = [];
    }
    commonDraft.set(draft);
  });
  return (
    <>
      {indicatorManagerOpen() ? (
        <Frame title="指标管理器" width={720} height={540} onClose={() => indicatorManagerOpen.set(false)}>
          <ManagerBody />
        </Frame>
      ) : null}
      {indicatorEditorOpen() ? <EditorDialog /> : null}
      {indicatorCommonOpen() ? <CommonDialog /> : null}
      {indicatorParamOpen() ? <ParamDialog /> : null}
      {indicatorOverlayOpen() ? <OverlayDialog /> : null}
    </>
  );
}

