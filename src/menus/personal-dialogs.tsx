// SPDX-License-Identifier: GPL-3.0-only
import { Picker, signal, View } from "nsh";
import { Text } from "../ui/localized";
import { pickSavePath } from "nsh/desktop";
import { Core } from "quantfalcon-native";
import { klineHistoryPeriod, klineSymbol, refreshDrawings, refreshPriceWarnings, restoreWatchlist } from "../store";
import { WEB_PAGES } from "../pages/web-workbench";
import { quoteView } from "../pages/quote-workbench";
import { Btn, Check, Choice, Field, Group, Label, ListTable } from "../ui/dialog-kit";
import { MenuDialog } from "./menu-dialog";
import { lookup, syncMonitor } from "./monitor";
import { addPage, applyView, currentPage, currentView, FIXED_PAGES, openPage, pageNameError } from "./pages";
import { closeDialog, loadMenuState, openDialog, options, pages, startPage, type DialogName, type MenuOptions, type PageView } from "./state";
import { TRADE_ENTRIES } from "../trade-entries";

// 个性化设置 ----------------------------------------------------------------

/** One control. Without `key` this program has no such function and the control is grey. */
type Setting = { label: string; key?: keyof MenuOptions; on?: boolean; value?: string; choices?: string[] };

const check = (label: string, on: boolean, key?: keyof MenuOptions): Setting => ({ label, on, key });
const choice = (label: string, value: string, choices: string[] = [value], key?: keyof MenuOptions): Setting => ({ label, value, choices, key });

const SETTINGS: Record<string, Setting[]> = {
  报价常用设置: [
    check("涨跌停高亮显示", true, "limitHighlight"),
    check("启用左侧的行情板块导航工具条", true, "sideBar"),
    check("显示横向网格", false, "gridH"),
    check("显示纵向网格", false, "gridV"),
    check("持仓合约自动加入自选", false),
    check("条件单合约自动加入自选", true),
    check("价格预警合约自动加入自选", true, "warnToWatch"),
    choice("买卖价红绿", "", ["与上一笔比较决定红绿", "与昨日价格比较决定红绿"], "priceColor"),
    choice("增仓红绿", "", ["与上一笔比较决定红绿", "不变色"], "interestColor"),
    choice("现量红绿", "不变色"),
    choice("报价窗口回车操作", "分时 - k线 - 资讯链"),
    choice("报价多股同列操作", "k线"),
    choice("选中行指示", "选中行带边框"),
  ],
  更多报价设置: [
    check("盘口成交明细显示大单区", true),
    choice("成交明细的滚动方向", "底部显示最新数据"),
    choice("盘口成交明细显示", "时间 价位 现手 开平"),
    choice("盘口报价表内容", "显示10行全部报价项"),
    choice("大单筛选标准", "5 倍于平均成交现量"),
    choice("五档盘口显示", "委托量比例图"),
    choice("五档单/分窗口盘口显示", "只显示逐笔"),
    choice("盘口显示状态", "五档行情"),
    choice("滚动周期", "0"),
    choice("滚动行数", "0"),
  ],
  K线图常用设置: [
    check("双击k线的柱体调出当日分时图", false),
    check("系统指标区修改自动保存", true),
    choice("纵坐标显示位置", "左边"),
    choice("双击主图", "放大/还原k线图窗口"),
    choice("双击副图", "放大副图"),
    choice("鼠标滚轮", "", ["缩放K线图显示比例", "切换K线图合约"], "wheel"),
    choice("拖拽鼠标", "平移k线"),
    choice("多股同列数", "2×3"),
    choice("多周期同列数", "2×3"),
  ],
  更多K线图设置1: [
    check("显示k线走完剩余时间", true),
    check("显示历史K线时缩放以左边为中心", false),
    check("查价状态下以当前k线为缩放中心", true),
    check("不同k线窗口十字光标联动", false),
    check("同周期k线窗口联动缩放", true),
    check("副图指标浏览记忆", true),
    check("十字光标空心显示", false),
    check("十字光标状态下鼠标复盘", true),
    check("鼠标滚轮切换副图指标", true),
    check("鼠标上下滑动切换合约", true),
    check("股票复权时分红按比例折算", false),
    check("默认自动开新窗口显示更多的指标数值", false),
  ],
  更多K线图设置2: [
    choice("拖动K线平移速度（倍）", "", ["1", "2", "3", "4", "5"], "panSpeed"),
    choice("坐标刻度", "关键点标注"),
    choice("最新价线显示", "短实线"),
    choice("坐标区显示开关", "所有窗口"),
    choice("指标数值显示", "只显示数值"),
    choice("波段高低价比较范围", "15%"),
    choice("调整坐标线间距", "2根网格线"),
    choice("K线图右侧留空宽度", "50像素"),
    choice("成交量柱线颜色", "依据k线的阴阳"),
  ],
  画线分析: [
    check("穿越显示更大周期上的手动画线", false),
    check("穿越显示更小周期上的手动画线", false),
    check("Delete热键删除选中画线", false, "deleteDrawing"),
    check("鼠标选中画线才能进行设置和拖动", false),
  ],
  ...(TRADE_ENTRIES ? { 画线下单: [check("开辟下单信息区", false), choice("止损单信息显示", "盈亏金额")] } : {}),
  分时图设置: [
    choice("黄线设置", "全天加权平均价"),
    choice("移动平均线周期", "20"),
    choice("鼠标滚轮", "", ["缩放分时图显示比例", "切换分时图合约"], "timeshareWheel"),
    check("走势线加粗", false),
    check("坐标刻度值用红绿指示涨跌", true),
    check("成交量线用红绿指示涨跌", false),
  ],
  自设页面设置: [
    check("k线窗口密度自动记忆", true),
    check("过小时自动隐藏副图", true),
    check("在报价窗口切换期权链合约", true),
    choice("提示保存", "是"),
    choice("自动翻页频率", "30秒"),
  ],
  小数点与涨跌定义: [choice("小数点位数", "按合约"), choice("涨跌定义", "与昨结算")],
  其它设置: [
    check("触发预警条件弹出预警合约窗口", true, "alertPopup"),
    ...(TRADE_ENTRIES ? [check("显示交易账号时隐藏部分字符", true), check("主窗口标题栏显示账户信息", true)] : []),
    choice("拼音字头查找", "查找所有合约"),
  ],
};
const HABITS: Record<string, Setting[]> = {
  颜色设置: [choice("界面颜色", "黑色经典")],
  字体设置: [choice("字体", "系统默认")],
  合约代码设置: [],
  指标快捷键设置: [],
  分析周期快捷键设置: [],
  自设页面快捷键设置: [],
  自建板块快捷键设置: [],
};
const PERIOD_KEYS = [
  ["1分钟", "1"], ["3分钟", "2"], ["5分钟", "3"], ["10分钟", "4"], ["15分钟", "5"],
  ["30分钟", "6"], ["60分钟", "7"], ["日线", "8"],
];
const PAGE_KEYS = ["", ...Array.from({ length: 9 }, (_, index) => `Ctrl+Shift+${index + 1}`)];

const optionPage = signal("报价常用设置");
const optionDraft = signal<MenuOptions>(options.get());

export function openOptions() {
  optionDraft.set(options.get());
  openDialog("options");
}

function SettingControl(props: { item: Setting }) {
  const { label, key, on, choices } = props.item;
  const change = (value: string | boolean) => {
    if (key) optionDraft.set({ ...optionDraft(), [key]: value });
  };
  if (!choices) return <Check label={label} disabled={!key} checked={key ? Boolean(optionDraft()[key]) : Boolean(on)} onChange={change} />;
  return (
    <View class="shrink-0 flex-row items-center">
      <Label text={label} width={150} dim={!key} />
      <Choice label={label} width={190} disabled={!key} value={key ? String(optionDraft()[key]) : props.item.value ?? ""} choices={choices} onChange={change} />
    </View>
  );
}

const keyPick = signal<number[]>([]);

function PageKeys() {
  const page = () => pages.get()[keyPick()[0]];
  return (
    <View class="min-h-0 flex-1 gap-2">
      <ListTable label="页面快捷键" columns={[{ title: "页面", width: 220 }, { title: "快捷键", width: 140 }]} rows={pages.get().map((item) => [item.name, item.shortcut])} selected={keyPick()} onSelect={(rows) => keyPick.set(rows.slice(-1))} empty="还没有自设页面" />
      <View class="flex-row items-center gap-2">
        <Label text="快捷键" />
        <Choice
          label="快捷键"
          disabled={!page()}
          value={page()?.shortcut || "无"}
          choices={PAGE_KEYS.map((item) => item || "无")}
          onChange={(value) => {
            const name = page()?.name;
            const shortcut = value === "无" ? "" : value;
            pages.set(pages.get().map((item) => (item.name === name ? { ...item, shortcut } : shortcut && item.shortcut === shortcut ? { ...item, shortcut: "" } : item)));
          }}
        />
        <Label dim text="选择后立即生效" />
      </View>
    </View>
  );
}

function OptionsBody() {
  const items = () => SETTINGS[optionPage()] ?? HABITS[optionPage()] ?? [];
  const tree = (title: string, names: string[]) => (
    <View>
      <Text class="px-1 text-[12px] text-black" style={{ lineHeight: 18 }}>{`⊟ ${title}`}</Text>
      {names.map((name) => (
        <Text class={`ml-6 px-1 text-[12px] ${optionPage() === name ? "bg-[#0078d7] text-white" : "text-black hover:bg-[#e5f3ff]"}`} style={{ lineHeight: 18 }} accessibilityLabel={name} onPress={() => optionPage.set(name)}>
          {name}
        </Text>
      ))}
    </View>
  );
  const apply = () => options.set(optionDraft());
  return (
    <View class="min-h-0 flex-1 gap-3 p-3">
      <View class="min-h-0 flex-1 flex-row gap-5">
        <View class="w-[190px] shrink-0 border border-[#808080] bg-white p-1">
          {tree("个性化设置", Object.keys(SETTINGS))}
          {tree("操作习惯", Object.keys(HABITS))}
        </View>
        <View class="min-h-0 min-w-0 flex-1 gap-3 pt-3">
          {items().some((item) => !item.choices) ? (
            <View class="shrink-0 flex-row flex-wrap gap-y-3">
              {items().filter((item) => !item.choices).map((item) => <View class="w-1/2"><SettingControl item={item} /></View>)}
            </View>
          ) : null}
          {items().filter((item) => item.choices).map((item) => <SettingControl item={item} />)}
          {optionPage() === "分析周期快捷键设置" ? <ListTable label="分析周期快捷键" columns={[{ title: "周期", width: 160 }, { title: "快捷键", width: 120 }]} rows={PERIOD_KEYS} selected={[]} onSelect={() => {}} /> : null}
          {optionPage() === "自设页面快捷键设置" ? <PageKeys /> : null}
          {items().length === 0 && !optionPage().startsWith("分析周期") && !optionPage().startsWith("自设页面") ? <Label dim text="本程序还没有这一页的功能。" /> : null}
          {items().some((item) => !item.key) ? <Label dim text="灰色项对应的设置暂不可用。" /> : null}
        </View>
      </View>
      <View class="shrink-0 flex-row justify-end gap-3">
        <Btn label="应用(A)" onPress={apply} />
        <Btn label="确定" primary onPress={() => { apply(); closeDialog("options"); }} />
        <Btn label="取消" onPress={() => closeDialog("options")} />
      </View>
    </View>
  );
}

// 备份个性化设置 --------------------------------------------------------------

const BACKUP: { label: string; settings?: string[]; tables?: string[] }[] = [
  { label: "自选、页面", settings: ["pages", "start_page"], tables: ["watchlist"] },
  { label: "工具条设置" },
  { label: "画线分析", tables: ["drawings"] },
  { label: "价格预警", settings: ["alerts", "alert_records"], tables: ["price_warnings"] },
  { label: "市场雷达", settings: ["radars", "radar_records"] },
  { label: "合约叠加" },
  ...(TRADE_ENTRIES ? [{ label: "预备单" }] : []),
  { label: "系统k线图" },
  { label: "交易日记" },
  { label: "选项与参数", settings: ["options", "status_quotes", "language"] },
  { label: "资讯收藏", settings: ["news_favorites"] },
  ...(TRADE_ENTRIES ? [{ label: "默认下单手数/止损参数/超价参数" }] : []),
];
const canBackUp = (item: (typeof BACKUP)[number]) => Boolean(item.settings || item.tables);
const backupPick = signal(BACKUP.filter(canBackUp).map((item) => item.label));
const backupNote = signal("");

function backupKeys() {
  const chosen = BACKUP.filter((item) => backupPick().includes(item.label));
  return { settings: chosen.flatMap((item) => item.settings ?? []), tables: chosen.flatMap((item) => item.tables ?? []) };
}

async function exportBackup() {
  try {
    const path = await pickSavePath({ fileName: `quantfalcon-backup-${new Date().toISOString().slice(0, 10)}.json`, filters: [{ name: "个性化设置备份", extensions: ["json"] }] });
    if (!path) return;
    const { settings, tables } = backupKeys();
    await Core.exportSettings(path, settings, tables);
    backupNote.set(`已导出到 ${path}`);
  } catch (error) {
    backupNote.set(String(error));
  }
}

async function importBackup() {
  try {
    const [picked] = await Picker.pickFiles({ filters: [{ name: "个性化设置备份", extensions: ["json"] }] });
    if (!picked?.file) return;
    const { settings, tables } = backupKeys();
    const done = await Core.importSettings(await picked.file.text(), settings, tables);
    await loadMenuState();
    await restoreWatchlist();
    await refreshPriceWarnings();
    await refreshDrawings();
    syncMonitor();
    backupNote.set(done.length ? `已导入 ${picked.name}，共 ${done.length} 项` : "备份里没有所选的内容");
  } catch (error) {
    backupNote.set(String(error));
  }
}

function BackupBody() {
  return (
    <View class="min-h-0 flex-1 gap-3 p-4">
      <Group title="操作内容">
        <View class="flex-row flex-wrap gap-y-3">
          {BACKUP.map((item) => (
            <View class="w-1/3">
              <Check
                label={item.label}
                disabled={!canBackUp(item)}
                checked={backupPick().includes(item.label)}
                onChange={(checked) => backupPick.set(checked ? [...backupPick(), item.label] : backupPick().filter((label) => label !== item.label))}
              />
            </View>
          ))}
        </View>
      </Group>
      <Label dim text="导入会用备份里的内容替换所选各项。灰色项本程序没有保存。" />
      <Text class="min-h-0 flex-1 text-[12px] text-[#a04000]">{backupNote()}</Text>
      <View class="shrink-0 flex-row justify-end gap-3">
        <Btn label="导出" primary disabled={backupPick().length === 0} onPress={() => void exportBackup()} />
        <Btn label="导入" disabled={backupPick().length === 0} onPress={() => void importBackup()} />
      </View>
    </View>
  );
}

// 页面 --------------------------------------------------------------------

const pageName = signal("");
const pageNote = signal("");
const pagePick = signal<number[]>([]);
const newKind = signal("行情列表");
const newSymbol = signal("");
const newPeriod = signal("日线");

/** Opens one of the page dialogs with empty fields. */
export function openPageDialog(name: DialogName) {
  pageName.set("");
  pageNote.set("");
  pagePick.set([]);
  newSymbol.set(klineSymbol());
  newPeriod.set(klineHistoryPeriod() === "分时" ? "日线" : klineHistoryPeriod());
  openDialog(name);
}

const pageTable = (withStart: boolean) => ({
  columns: [{ title: "页面", width: 200 }, { title: "快捷键", width: 110 }, ...(withStart ? [{ title: "起始页", width: 80 }] : [])],
  rows: pages.get().map((item) => [item.name, item.shortcut, startPage.get() === item.name ? "是" : ""]),
});

const NEW_KINDS = ["行情列表", "K线图", "分时图", ...Object.keys(WEB_PAGES)];

function NewPageBody() {
  const chart = () => newKind() === "K线图" || newKind() === "分时图";
  const create = () => {
    const name = pageName().trim();
    const error = pageNameError(name);
    if (error) return pageNote.set(error);
    const base: PageView = { workspace: "quotes", ...quoteView(), bottom: "期货行业分类", symbol: klineSymbol(), period: "日线", chartPage: "K线图" };
    let view = base;
    if (chart()) {
      const row = lookup(newSymbol().trim());
      if (!row) return pageNote.set(`没有找到合约 ${newSymbol().trim()}`);
      view = { ...base, workspace: "kline", symbol: row.symbol, period: newKind() === "分时图" ? "分时" : newPeriod(), chartPage: newKind() };
    } else if (newKind() !== "行情列表") view = { ...base, workspace: "web", page: newKind() };
    addPage(name, view);
    applyView(view);
    closeDialog("newPage");
  };
  return (
    <View class="min-h-0 flex-1 gap-3 p-4">
      <View class="flex-row items-center"><Label text="页面名称" width={70} /><Field label="页面名称" width={220} value={pageName()} onChange={(value) => pageName.set(value)} onSubmit={create} /></View>
      <View class="flex-row items-center"><Label text="页面内容" width={70} /><Choice label="页面内容" width={220} value={newKind()} choices={NEW_KINDS} onChange={(value) => newKind.set(value)} /></View>
      {chart() ? <View class="flex-row items-center"><Label text="合约" width={70} /><Field label="合约" width={220} value={newSymbol()} onChange={(value) => newSymbol.set(value)} /></View> : null}
      {newKind() === "K线图" ? <View class="flex-row items-center"><Label text="周期" width={70} /><Choice label="周期" width={220} value={newPeriod()} choices={PERIOD_KEYS.map((row) => row[0])} onChange={(value) => newPeriod.set(value)} /></View> : null}
      <Text class="min-h-0 flex-1 text-[12px] text-[#c00000]">{pageNote()}</Text>
      <View class="flex-row justify-end gap-3"><Btn label="确定" primary onPress={create} /><Btn label="取消" onPress={() => closeDialog("newPage")} /></View>
    </View>
  );
}

function OpenPageBody() {
  const open = (row: number) => {
    const page = pages.get()[row];
    if (!page) return;
    openPage(page.name);
    closeDialog("openPage");
  };
  return (
    <View class="min-h-0 flex-1 gap-3 p-4">
      <ListTable label="页面" {...pageTable(false)} selected={pagePick()} onSelect={(rows) => pagePick.set(rows.slice(-1))} onOpen={open} empty="还没有保存过页面" />
      <View class="flex-row justify-end gap-3">
        <Btn label="确定" primary disabled={pagePick().length === 0} onPress={() => open(pagePick()[0])} />
        <Btn label="取消" onPress={() => closeDialog("openPage")} />
      </View>
    </View>
  );
}

function SaveAsBody() {
  const save = () => {
    const name = pageName().trim();
    const error = pageNameError(name);
    if (error) return pageNote.set(error);
    addPage(name, currentView());
    closeDialog("saveAs");
  };
  return (
    <View class="min-h-0 flex-1 gap-3 p-4">
      <View class="flex-row items-center gap-2"><Label text="页面名称：" /><Field label="页面名称" width={220} value={pageName()} onChange={(value) => pageName.set(value)} onSubmit={save} /></View>
      <ListTable label="页面" {...pageTable(true)} selected={[]} onSelect={() => {}} empty="还没有保存过页面" />
      <View class="flex-row items-center gap-3">
        <Text class="min-w-0 flex-1 text-[12px] text-[#c00000]">{pageNote()}</Text>
        <Btn label="确认" primary onPress={save} />
        <Btn label="取消" onPress={() => closeDialog("saveAs")} />
      </View>
    </View>
  );
}

function StartPageBody() {
  const picked = () => pages.get()[pagePick()[0]]?.name ?? "";
  return (
    <View class="min-h-0 flex-1 gap-3 p-4">
      <Label text={`页面名称： ${picked() || startPage.get()}`} />
      <ListTable label="页面" {...pageTable(true)} selected={pagePick()} onSelect={(rows) => pagePick.set(rows.slice(-1))} empty="还没有保存过页面" />
      <View class="flex-row justify-end gap-3">
        <Btn label="取消起始页" disabled={!startPage.get()} onPress={() => startPage.set("")} />
        <Btn label="设置为起始页" width={100} primary disabled={!picked()} onPress={() => startPage.set(picked())} />
      </View>
    </View>
  );
}

function ManagePagesBody() {
  const all = () => [...FIXED_PAGES, ...pages.get().map((item) => item.name)];
  const at = () => (pagePick()[0] ?? 0) - FIXED_PAGES.length;
  const page = () => (pagePick().length ? pages.get()[at()] : undefined);
  const move = (delta: number) => {
    const list = [...pages.get()];
    const from = at();
    const to = from + delta;
    if (to < 0 || to >= list.length) return;
    [list[from], list[to]] = [list[to], list[from]];
    pages.set(list);
    pagePick.set([to + FIXED_PAGES.length]);
  };
  const rename = () => {
    const old = page()?.name;
    const name = pageName().trim();
    if (!old) return;
    const error = pageNameError(name, old);
    if (error) return pageNote.set(error);
    pages.set(pages.get().map((item) => (item.name === old ? { ...item, name } : item)));
    if (startPage.get() === old) startPage.set(name);
    if (currentPage() === old) currentPage.set(name);
    pageNote.set("");
  };
  const remove = () => {
    const old = page()?.name;
    if (!old) return;
    pages.set(pages.get().filter((item) => item.name !== old));
    if (startPage.get() === old) startPage.set("");
    if (currentPage() === old) currentPage.set("");
    pagePick.set([]);
  };
  return (
    <View class="min-h-0 flex-1 gap-2 p-4">
      <View class="min-h-0 flex-1 flex-row gap-4">
        <ListTable label="页面" columns={[{ title: "页面名称", width: 230 }]} rows={all().map((name) => [name])} selected={pagePick()} onSelect={(rows) => { pagePick.set(rows.slice(-1)); pageName.set(page()?.name ?? ""); pageNote.set(""); }} />
        <View class="shrink-0 gap-3">
          <Btn label="上移" disabled={!page()} onPress={() => move(-1)} />
          <Btn label="下移" disabled={!page()} onPress={() => move(1)} />
          <Btn label="改名" disabled={!page()} onPress={rename} />
          <Btn label="删除" disabled={!page()} onPress={remove} />
          <View class="flex-1" />
          <Btn label="确定" primary onPress={() => closeDialog("managePages")} />
        </View>
      </View>
      <View class="flex-row items-center gap-2"><Label text="新名称" /><Field label="新名称" width={180} disabled={!page()} value={pageName()} onChange={(value) => pageName.set(value)} onSubmit={rename} /></View>
      <Text class="text-[12px] text-[#c00000]">{pageNote()}</Text>
    </View>
  );
}

export function PersonalDialogs() {
  return (
    <>
      <MenuDialog name="options" title={() => "个性化设置"} width={860} height={580} body={OptionsBody} />
      <MenuDialog name="backup" title={() => "备份个性化设置"} width={660} height={340} body={BackupBody} />
      <MenuDialog name="newPage" title={() => "新建页面"} width={340} height={260} body={NewPageBody} />
      <MenuDialog name="openPage" title={() => "调入其它页面"} width={440} height={330} body={OpenPageBody} />
      <MenuDialog name="saveAs" title={() => "另存为"} width={460} height={340} body={SaveAsBody} />
      <MenuDialog name="startPage" title={() => "设置起始页"} width={460} height={340} body={StartPageBody} />
      <MenuDialog name="managePages" title={() => "页面管理"} width={400} height={460} body={ManagePagesBody} />
    </>
  );
}
