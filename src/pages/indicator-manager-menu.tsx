// SPDX-License-Identifier: GPL-3.0-only
import { Picker, Scroll, signal, View } from "nsh";
import { Menu, MenuItem, MenuSeparator } from "nsh/base";
import { pickSavePath } from "nsh/desktop";
import { Core } from "quantfalcon-native";
import { tr } from "../i18n";
import { bytesToBase64 } from "../store";
import { Btn, Field } from "../ui/dialog-kit";
import { Text } from "../ui/localized";
import { formulaGroups, invalidateFormulaLibrary, isSystemCategory } from "./kline-studies";

/** What is selected in the manager: a group, or with `file` one formula in it. */
export interface ManagerTarget {
  group: string;
  file: string;
  name: string;
}

interface ManagerActions {
  target: () => ManagerTarget;
  /** The library changed; `group` is the one to select now. */
  onGroup: (group: string) => void;
  onNote: (text: string) => void;
}

interface NamePrompt {
  title: string;
  submit: (name: string) => Promise<void>;
}

interface Question {
  text: string;
  onYes: () => void;
  onNo?: () => void;
}

const namePrompt = signal<NamePrompt | null>(null);
const nameDraft = signal("");
const nameError = signal("");
const question = signal<Question | null>(null);
const orderDraft = signal<string[] | null>(null);
const orderPick = signal("");
const orderError = signal("");

/** An error of the formula library without its module prefix, so the message itself is translated. */
export function formulaError(error: unknown): string {
  return String(error).replace(/^(?:Error: )?formula: /, "");
}

export function askManager(next: Question) {
  question.set(next);
}

export function closeManagerPrompts() {
  namePrompt.set(null);
  question.set(null);
  orderDraft.set(null);
}

function openNamePrompt(title: string, initial: string, submit: (name: string) => Promise<void>) {
  nameDraft.set(initial);
  nameError.set("");
  namePrompt.set({ title, submit });
}

async function submitName() {
  const prompt = namePrompt();
  if (!prompt) return;
  try {
    await prompt.submit(nameDraft());
    namePrompt.set(null);
  } catch (error) {
    nameError.set(formulaError(error));
  }
}

/** Groups the app refers to by name; Core refuses to change them too. */
const fixedGroup = (group: string) => isSystemCategory(group) || group === "自编";

function createGroup(actions: ManagerActions) {
  openNamePrompt("新建指标分组", "", async (name) => {
    const group = await Core.createFormulaGroup(name);
    invalidateFormulaLibrary();
    actions.onGroup(group);
    actions.onNote(`已新建分组 ${group}`);
  });
}

function renameGroup(actions: ManagerActions) {
  const { group, file } = actions.target();
  if (!group || file) {
    actions.onNote("请选择要修改的指标分组！");
    return;
  }
  if (fixedGroup(group)) {
    actions.onNote("系统分组不能修改或删除。");
    return;
  }
  openNamePrompt("修改指标分组", group, async (name) => {
    const renamed = await Core.renameFormulaGroup(group, name);
    invalidateFormulaLibrary();
    actions.onGroup(renamed);
    actions.onNote(`分组已改名为 ${renamed}`);
  });
}

function deleteGroup(actions: ManagerActions) {
  const { group, file } = actions.target();
  if (!group || file) {
    actions.onNote("请选择要删除的指标分组！");
    return;
  }
  if (fixedGroup(group)) {
    actions.onNote("系统分组不能修改或删除。");
    return;
  }
  askManager({
    text: "确定删除该分类下所有模型？",
    onYes: () => {
      void (async () => {
        try {
          await Core.deleteFormulaGroup(group);
          invalidateFormulaLibrary();
          actions.onGroup("自编");
          actions.onNote(`已删除分组 ${group}`);
        } catch (error) {
          actions.onNote(formulaError(error));
        }
      })();
    },
  });
}

function openOrder() {
  orderPick.set("");
  orderError.set("");
  orderDraft.set([...formulaGroups()]);
}

function moveGroup(by: -1 | 1) {
  const names = [...(orderDraft() ?? [])];
  const from = names.indexOf(orderPick());
  const to = from + by;
  if (from < 0 || to < 0 || to >= names.length) return;
  [names[from], names[to]] = [names[to], names[from]];
  orderDraft.set(names);
}

async function saveOrder() {
  try {
    await Core.saveFormulaGroupOrder(orderDraft() ?? []);
    invalidateFormulaLibrary();
    orderDraft.set(null);
  } catch (error) {
    orderError.set(formulaError(error));
  }
}

async function importFormulas(actions: ManagerActions, restore: boolean) {
  try {
    const [picked] = await Picker.pickFiles({
      filters: [{ name: tr("指标公式"), extensions: restore ? ["zip"] : ["xtrd", "zip"] }],
      maxSize: 64 * 1024 * 1024,
    });
    if (!picked) return;
    if (!picked.file) {
      actions.onNote("文件过大，无法读取。");
      return;
    }
    const payload = bytesToBase64(new Uint8Array(await picked.file.arrayBuffer()));
    const { group } = actions.target();
    const run = async (existing: "ask" | "keep" | "replace") => {
      try {
        const done = await Core.importFormulaArchive(group, picked.name, payload, existing, restore);
        if (existing === "ask" && done.conflicts.length > 0) {
          const [first] = done.conflicts;
          askManager({
            text: done.conflicts.length === 1 ? `${first} 文件已存在，是否替换？` : `${done.conflicts.length} 个指标已存在，是否替换？选“否”保留现有指标，只导入其余的。`,
            onYes: () => void run("replace"),
            onNo: () => void run("keep"),
          });
          return;
        }
        invalidateFormulaLibrary();
        const kept = done.unchanged + (existing === "keep" ? done.conflicts.length : 0);
        actions.onNote(`${restore ? "恢复成功" : "导入成功"}：写入 ${done.written} 个，保留原有 ${kept} 个，无法识别 ${done.unreadable} 个`);
      } catch (error) {
        actions.onNote(formulaError(error));
      }
    };
    await run("ask");
  } catch (error) {
    actions.onNote(formulaError(error));
  }
}

async function saveArchive(actions: ManagerActions, backup: boolean) {
  const { group, file, name } = actions.target();
  try {
    const dest = await pickSavePath({
      title: tr(backup ? "备份指标公式" : "导出"),
      fileName: backup ? `quantfalcon-formulas-${new Date().toISOString().slice(0, 10)}.zip` : `${file ? name : group}.zip`,
      filters: [{ name: tr("指标公式"), extensions: ["zip"] }],
    });
    if (!dest) return;
    const count = backup ? await Core.backupFormulaArchive(dest) : await Core.exportFormulaArchive(group, file, dest);
    actions.onNote(`${backup ? "备份成功" : "导出成功"}：${count} 个指标，${dest}`);
  } catch (error) {
    actions.onNote(formulaError(error));
  }
}

function cloudBackup(actions: ManagerActions) {
  try {
    Core.cloudBackupFormulaLibrary();
  } catch (error) {
    actions.onNote(formulaError(error));
  }
}

type Entry = [label: string, run: () => void] | null;

function TitleMenu(props: { label: string; entries: Entry[] }) {
  return (
    <Menu
      trigger={
        <View class="h-6 justify-center px-2 hover:bg-[#e0eef9] active:bg-[#cce4f7]" accessibilityLabel={tr(props.label)}>
          <Text class="text-sm text-black">{props.label}</Text>
        </View>
      }
      popupClass="border border-[#a0a0a0] bg-[#f9f9f9] py-1"
      popupStyle={{ minWidth: 176 }}
    >
      <>
        {props.entries.map((entry) =>
          entry ? (
            <MenuItem class="px-6 py-1 hover:bg-[#cce4f7] focus:bg-[#cce4f7]" accessibilityLabel={tr(entry[0])} onSelect={entry[1]}>
              <Text class="text-sm text-black">{entry[0]}</Text>
            </MenuItem>
          ) : (
            <MenuSeparator class="mx-2 my-1 h-px bg-[#d0d0d0]" />
          ),
        )}
      </>
    </Menu>
  );
}

/** 分组管理 and 导入导出. */
export function ManagerMenuBar(props: ManagerActions) {
  return (
    <View class="h-7 shrink-0 flex-row items-center border-b border-[#c0c0c0] bg-white px-1">
      <TitleMenu
        label="分组管理"
        entries={[
          ["新建分组", () => createGroup(props)],
          ["修改分组名称", () => renameGroup(props)],
          ["调整分组顺序", openOrder],
          ["删除分组", () => deleteGroup(props)],
        ]}
      />
      <TitleMenu
        label="导入导出"
        entries={[
          ["导入", () => void importFormulas(props, false)],
          ["导出", () => void saveArchive(props, false)],
          null,
          ["备份指标公式", () => void saveArchive(props, true)],
          ["恢复指标公式", () => void importFormulas(props, true)],
          ["云备份指标公式", () => cloudBackup(props)],
        ]}
      />
    </View>
  );
}

function Prompt(props: { title: string; width: number; height?: number; onClose: () => void; children: any }) {
  return (
    <View class="absolute inset-0 z-50 items-center justify-center" style={{ backgroundColor: "rgba(0,0,0,0.2)" }}>
      <View class="border border-[#808080] bg-[#f0f0f0]" style={{ width: props.width, height: props.height }} accessibilityLabel={tr(props.title)}>
        <View class="h-7 shrink-0 flex-row items-center justify-between border-b border-[#a0a0a0] bg-[#e4e4e4] px-2">
          <Text class="text-sm text-black">{props.title}</Text>
          <Text class="px-1 text-sm text-black hover:bg-[#d0d0d0]" onPress={props.onClose}>×</Text>
        </View>
        <View class="min-h-0 flex-1 gap-2 p-3">{props.children}</View>
      </View>
    </View>
  );
}

function OrderPrompt() {
  const names = () => orderDraft() ?? [];
  const at = () => names().indexOf(orderPick());
  return (
    <Prompt title="调整分组顺序" width={320} height={360} onClose={() => orderDraft.set(null)}>
      <View class="min-h-0 flex-1 flex-row gap-2">
        <Scroll class="min-w-0 flex-1 border border-[#a0a0a0] bg-white">
          {names().map((name) => (
            <View
              class={`px-2 py-0.5 ${name === orderPick() ? "bg-[#0078d7]" : "hover:bg-[#e5f3ff] active:bg-[#cce4f7]"}`}
              accessibilityLabel={`${tr("分组顺序")} ${name}`}
              onPress={() => orderPick.set(name)}
            >
              <Text class={`text-sm ${name === orderPick() ? "text-white" : "text-black"}`}>{name}</Text>
            </View>
          ))}
        </Scroll>
        <View class="justify-end gap-2">
          <Btn label="上移" width={56} disabled={at() <= 0} onPress={() => moveGroup(-1)} />
          <Btn label="下移" width={56} disabled={at() < 0 || at() >= names().length - 1} onPress={() => moveGroup(1)} />
        </View>
      </View>
      {orderError() ? <Text class="text-[12px] text-[#a04000]">{orderError()}</Text> : null}
      <View class="shrink-0 flex-row justify-end gap-2">
        <Btn label="确定" primary onPress={() => void saveOrder()} />
        <Btn label="取消" onPress={() => orderDraft.set(null)} />
      </View>
    </Prompt>
  );
}

/** The prompts of the menus, over the manager. */
export function ManagerPrompts() {
  const answer = (reply: "onYes" | "onNo") => {
    const asked = question();
    question.set(null);
    asked?.[reply]?.();
  };
  return (
    <>
      {namePrompt() ? (
        <Prompt title={namePrompt()?.title ?? ""} width={320} onClose={() => namePrompt.set(null)}>
          <Text class="text-[12px] text-black">请输入指标分组名称：</Text>
          <View class="flex-row">
            <Field value={nameDraft()} label="指标分组名称" onChange={nameDraft.set} onSubmit={() => void submitName()} />
          </View>
          {nameError() ? <Text class="text-[12px] text-[#a04000]">{nameError()}</Text> : null}
          <View class="flex-row justify-end gap-2">
            <Btn label="确定" primary onPress={() => void submitName()} />
            <Btn label="取消" onPress={() => namePrompt.set(null)} />
          </View>
        </Prompt>
      ) : null}
      {orderDraft() ? <OrderPrompt /> : null}
      {question() ? (
        <Prompt title="提示" width={340} onClose={() => question.set(null)}>
          <Text class="text-[13px] text-black">{question()?.text ?? ""}</Text>
          <View class="flex-row justify-end gap-2">
            <Btn label="是" primary onPress={() => answer("onYes")} />
            <Btn label="否" onPress={() => answer("onNo")} />
          </View>
        </Prompt>
      ) : null}
    </>
  );
}
