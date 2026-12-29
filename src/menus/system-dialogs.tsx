// SPDX-License-Identifier: GPL-3.0-only
import { localSetting } from "../local-settings";
import { computed, Image, openUrl, signal, View } from "nsh";
import brandLogo from "../assets/brand/quantfalcon-mark.png";
import { Text } from "../ui/localized";
import { Calendar } from "nsh/base";
import { Core, type ManagedDrawingDto, type NewsItemDto, type QuoteNodePingDto } from "quantfalcon-native";
import { liveQuoteTick, loadLocalHistory, quoteRows, refreshDrawings } from "../store";
import { newsTime, noticeKeywords } from "../pages/news-desk-data";
import { ensureLogin, newsReady, newsServerNote, openArticle } from "../pages/news-workbench";
import { setNotice } from "../pages/trade-store";
import { Btn, Check, Choice, Field, Group, Label, ListTable } from "../ui/dialog-kit";
import { sumRunDays } from "./alert-engine";
import { MenuDialog } from "./menu-dialog";
import { lookup, openContract, syncMonitor } from "./monitor";
import { closeDialog, DEFAULT_STATUS_QUOTES, lockDigest, locked, openDialog, runDays, statusQuotes, type StatusQuote } from "./state";

export async function openWeb(url: string) {
  if (!url) {
    setNotice("该网页暂不可用");
    return;
  }
  try {
    const result = await openUrl(url);
    if (!result.opened) setNotice(`没有可以打开该网页的程序：${url}`);
  } catch (error) {
    setNotice(String(error));
  }
}

function Footer(props: { note: string; children: any }) {
  return (
    <View class="shrink-0 flex-row items-center gap-2">
      <Text class="min-w-0 flex-1 text-[12px] text-[#a04000]">{props.note}</Text>
      {props.children}
    </View>
  );
}

// 管理关注报价 -------------------------------------------------------------

const STATUS_LIMIT = 8;
const statusDraft = signal<StatusQuote[]>([]);
const statusLeft = signal<number[]>([]);
const statusRight = signal<number[]>([]);
const statusCategory = signal("期货");
const statusPage = signal("");
const statusTab = signal("");
const statusCode = signal("");
const statusNote = signal("");

function setStatusBoard(category: string, page?: string, tab?: string) {
  try {
    const nextPage = page ?? Core.quotePages(category)[0]?.label ?? "";
    statusCategory.set(category);
    statusPage.set(nextPage);
    const tabs = Core.quoteTabs(category, nextPage).map((item) => item.label);
    statusTab.set(tab ?? (tabs.includes("主力") ? "主力" : tabs[0] ?? ""));
  } catch (error) {
    statusNote.set(String(error));
  }
  statusLeft.set([]);
}

export function openStatusQuotes() {
  statusDraft.set(statusQuotes.get());
  statusRight.set([]);
  statusNote.set("");
  setStatusBoard("期货");
  openDialog("statusQuotes");
}

const statusContracts = computed(() => {
  if (statusCategory() === "自选") return quoteRows().map((row) => ({ symbol: row.symbol, label: row.name || row.symbol }));
  if (!statusPage()) return [];
  try {
    return Core.quoteContracts(statusCategory(), statusPage(), statusTab()).slice(0, 500).map((row) => ({ symbol: row.symbol, label: row.name || row.symbol }));
  } catch {
    return [];
  }
});

function addStatus(rows: StatusQuote[]) {
  const next = [...statusDraft(), ...rows.filter((row) => !statusDraft().some((item) => item.symbol === row.symbol))];
  statusNote.set(next.length > STATUS_LIMIT ? `状态栏最多显示 ${STATUS_LIMIT} 个报价` : "");
  statusDraft.set(next.slice(0, STATUS_LIMIT));
}

function moveStatus(to: (at: number) => number) {
  const at = statusRight()[0];
  const row = statusDraft()[at];
  if (!row) return;
  const rest = statusDraft().filter((_, index) => index !== at);
  const next = Math.max(0, Math.min(rest.length, to(at)));
  statusDraft.set([...rest.slice(0, next), row, ...rest.slice(next)]);
  statusRight.set([next]);
}

function StatusBody() {
  const labels = (rows: { label: string }[]) => rows.map((row) => row.label);
  return (
    <View class="min-h-0 flex-1 gap-2 p-3">
      <View class="flex-row items-center gap-2">
        <Choice label="市场" width={90} value={statusCategory()} choices={["自选", "期货", "外盘", "场外OTC"]} onChange={(value) => (value === "自选" ? (statusCategory.set(value), statusLeft.set([])) : setStatusBoard(value))} />
        {statusCategory() === "自选" ? null : <Choice label="交易所" width={150} value={statusPage()} choices={labels(Core.quotePages(statusCategory()))} onChange={(value) => setStatusBoard(statusCategory(), value)} />}
        {statusCategory() === "自选" ? null : <Choice label="品种" width={120} value={statusTab()} choices={labels(Core.quoteTabs(statusCategory(), statusPage()))} onChange={(value) => setStatusBoard(statusCategory(), statusPage(), value)} />}
        <View class="flex-1" />
        <Label text="代码查询" />
        <Field label="代码查询" width={90} value={statusCode()} onChange={(value) => statusCode.set(value)} />
        <Btn
          label="加入"
          width={48}
          onPress={() => {
            const row = lookup(statusCode().trim());
            if (row) addStatus([{ symbol: row.symbol, label: row.name || row.symbol }]);
            else statusNote.set(`没有找到合约 ${statusCode().trim()}`);
          }}
        />
      </View>
      <View class="min-h-0 flex-1 flex-row gap-2">
        <ListTable label="可选合约" columns={[{ title: "合约名称", width: 150 }, { title: "代码", width: 110 }]} rows={statusContracts().map((row) => [row.label, row.symbol])} selected={statusLeft()} onSelect={(rows) => statusLeft.set(rows)} onOpen={(row) => addStatus([statusContracts()[row]])} />
        <View class="w-[84px] shrink-0 justify-center gap-2">
          <Btn label="选入 >" onPress={() => addStatus(statusLeft().map((index) => statusContracts()[index]).filter(Boolean))} />
          <Btn label="< 选出" onPress={() => { statusDraft.set(statusDraft().filter((_, index) => !statusRight().includes(index))); statusRight.set([]); }} />
          <Btn label="全部清除" onPress={() => { statusDraft.set([]); statusRight.set([]); }} />
          <Btn label="恢复默认" onPress={() => { statusDraft.set(DEFAULT_STATUS_QUOTES); statusRight.set([]); }} />
          <Btn label="置顶" onPress={() => moveStatus(() => 0)} />
          <Btn label="上移" onPress={() => moveStatus((at) => at - 1)} />
          <Btn label="下移" onPress={() => moveStatus((at) => at + 1)} />
        </View>
        <ListTable label="状态栏报价" columns={[{ title: "已选报价", width: 150 }, { title: "代码", width: 110 }]} rows={statusDraft().map((row) => [row.label, row.symbol])} selected={statusRight()} onSelect={(rows) => statusRight.set(rows)} />
      </View>
      <Footer note={statusNote()}>
        <Btn label="确定" primary onPress={() => { statusQuotes.set(statusDraft()); syncMonitor(); closeDialog("statusQuotes"); }} />
        <Btn label="取消" onPress={() => closeDialog("statusQuotes")} />
      </Footer>
    </View>
  );
}

// 软件清理 ----------------------------------------------------------------

const cleanBars = signal(true);
const cleanLogs = signal(true);
const cleanNote = signal("");
const cleanBusy = signal(false);

async function clean() {
  cleanBusy.set(true);
  try {
    const done: string[] = [];
    if (cleanBars()) done.push(`K线和成交缓存 ${(await Core.cleanCache("bars")) + (await Core.cleanCache("ticks"))} 条`);
    if (cleanLogs()) {
      Core.clearLogs();
      done.push("行情日志");
    }
    cleanNote.set(done.length ? `已清理：${done.join("、")}` : "请选择要清理的内容");
  } catch (error) {
    cleanNote.set(String(error));
  }
  cleanBusy.set(false);
}

function CleanBody() {
  return (
    <View class="min-h-0 flex-1 gap-3 p-4">
      <Label text="选择要清理的内容" />
      <Check label="k线数据残留" checked={cleanBars()} onChange={(checked) => cleanBars.set(checked)} />
      <Check label="行情日志" checked={cleanLogs()} onChange={(checked) => cleanLogs.set(checked)} />
      <Check label="升级文件" checked={false} disabled onChange={() => {}} />
      <Check label="交易日志" checked={false} disabled onChange={() => {}} />
      <Check label="两周前的分钟k线图画线" checked={false} disabled onChange={() => {}} />
      <Check label="副图指标浏览记忆" checked={false} disabled onChange={() => {}} />
      <Label dim text="只清理本程序自己的数据，保留本地数据目录。灰色项本程序没有保存。" />
      <View class="flex-1" />
      <Footer note={cleanNote()}>
        <Btn label="清理" primary disabled={cleanBusy()} onPress={() => void clean()} />
        <Btn label="取消" onPress={() => closeDialog("clean")} />
      </Footer>
    </View>
  );
}

// 画线管理 ----------------------------------------------------------------

const drawingRows = signal<ManagedDrawingDto[]>([]);
const drawingPick = signal<number[]>([]);
const drawingNote = signal("");
const drawingConfirm = signal(false);

async function loadDrawings() {
  try {
    drawingRows.set(await Core.allDrawings());
    drawingPick.set([]);
  } catch (error) {
    drawingNote.set(String(error));
  }
}

export function openDrawingManager() {
  drawingNote.set("");
  drawingConfirm.set(false);
  void loadDrawings();
  openDialog("drawings");
}

async function removeDrawings(rows: ManagedDrawingDto[]) {
  try {
    for (const row of rows) await Core.removeDrawing(row.symbol, row.drawing.id);
    drawingNote.set(`已删除 ${rows.length} 条画线`);
  } catch (error) {
    drawingNote.set(String(error));
  }
  await loadDrawings();
  void refreshDrawings();
}

function anchors(row: ManagedDrawingDto): string {
  const day = (unix: number) => new Date((unix + 8 * 3600) * 1000).toISOString().slice(0, 16).replace("T", " ");
  const { timeUnix, timeUnix2, timeUnix3, price, price2, price3 } = row.drawing;
  return ([[timeUnix, price], [timeUnix2, price2], [timeUnix3, price3]] as const)
    .filter(([time, value], index) => time > 0 || (value !== 0 && (index === 0 || value !== price)))
    .map(([time, value]) => (time > 0 ? `${day(time)} / ${Number(value.toFixed(4))}` : String(Number(value.toFixed(4)))))
    .join("；");
}

function DrawingsBody() {
  return (
    <View class="min-h-0 flex-1 gap-2 p-3">
      <ListTable
        label="画线"
        columns={[{ title: "序号", width: 50 }, { title: "合约", width: 120 }, { title: "周期", width: 60 }, { title: "线型", width: 130 }, { title: "定位点", width: 390 }]}
        rows={drawingRows().map((row, index) => [String(index + 1), lookup(row.symbol)?.name || row.symbol, "----", row.drawing.label || row.drawing.kind, anchors(row)])}
        selected={drawingPick()}
        onSelect={(rows) => drawingPick.set(rows)}
        onOpen={(row) => openContract(drawingRows()[row].symbol)}
        empty="没有画线"
      />
      <Label dim text="按住 Ctrl 可多选。画线没有记录周期，所以周期列为空。" />
      <Footer note={drawingNote()}>
        <Btn label={drawingPick().length > 1 ? "批量删除" : "删除"} disabled={drawingPick().length === 0} onPress={() => void removeDrawings(drawingPick().map((index) => drawingRows()[index]))} />
        <Btn
          label={drawingConfirm() ? "再点一次删除" : "删除全部"}
          disabled={drawingRows().length === 0}
          onPress={() => {
            if (!drawingConfirm()) {
              drawingConfirm.set(true);
              setTimeout(() => drawingConfirm.set(false), 4000);
              return;
            }
            drawingConfirm.set(false);
            void removeDrawings(drawingRows());
          }}
        />
        <Btn label="k线图" disabled={drawingPick().length !== 1} onPress={() => openContract(drawingRows()[drawingPick()[0]].symbol)} />
        <Btn label="关闭" onPress={() => closeDialog("drawings")} />
      </Footer>
    </View>
  );
}

// 网络 / CPU 报告 ------------------------------------------------------------

const detail = signal(false);

function RunDetail() {
  return (
    <ListTable
      label="每日记录"
      columns={[{ title: "日期", width: 100 }, { title: "运行(分钟)", width: 90 }, { title: "断线(次)", width: 80 }, { title: "CPU超过50%(分钟)", width: 130 }]}
      rows={runDays.get().slice().reverse().map((row) => [row.day, String(row.minutes), String(row.drops), String(row.cpuMinutes)])}
      selected={[]}
      onSelect={() => {}}
    />
  );
}

function NetworkBody() {
  const sum = computed(() => sumRunDays(runDays.get()));
  return (
    <View class="min-h-0 flex-1 gap-2 p-4">
      <Label text={`最近7日软件累计运行 ${sum().minutes} 分钟`} />
      <Label text={`发生行情断线 ${sum().drops} 次`} />
      <Label text="发生网络丢包 ---- 次" />
      <Label text={sum().drops ? `平均 ${Math.max(1, Math.round(sum().minutes / sum().drops))} 分钟发生一次网络异常` : "没有发生网络异常"} />
      <Label text={`结论：${sum().minutes === 0 ? "记录不足" : sum().drops === 0 ? "网络状况良好" : sum().minutes / sum().drops >= 240 ? "网络偶有断线" : "网络不稳定，建议检查网络或更换行情服务器"}`} />
      <Label dim text="从本程序记录以来统计。行情协议没有给出丢包数，所以丢包显示为空。" />
      {detail() ? <RunDetail /> : <View class="flex-1" />}
      <Footer note="">
        <Btn label="解决办法" onPress={() => void openWeb(localSetting("URL_12"))} />
        <Btn label={detail() ? "收起详情" : "查看详情"} onPress={() => detail.set(!detail())} />
        <Btn label="优选行情服务器" width={110} onPress={() => openServers()} />
        <Btn label="关闭" onPress={() => closeDialog("network")} />
      </Footer>
    </View>
  );
}

function CpuBody() {
  const sum = computed(() => sumRunDays(runDays.get()));
  return (
    <View class="min-h-0 flex-1 gap-2 p-4">
      <Label text={`最近7日软件累计运行 ${sum().minutes} 分钟`} />
      <Label text={`CPU使用率超过50%累计 ${sum().cpuMinutes} 分钟`} />
      <Label text={`结论：${sum().minutes === 0 ? "记录不足" : sum().cpuMinutes * 5 > sum().minutes ? "电脑较忙，可能影响软件运行速度" : "CPU状态良好"}`} />
      <Label dim text="统计的是整台电脑的 CPU，从本程序记录以来累计。" />
      {detail() ? <RunDetail /> : <View class="flex-1" />}
      <Footer note="">
        <Btn label="解决办法" onPress={() => void openWeb(localSetting("URL_13"))} />
        <Btn label={detail() ? "收起详情" : "查看详情"} onPress={() => detail.set(!detail())} />
        <Btn label="关闭" onPress={() => closeDialog("cpu")} />
      </Footer>
    </View>
  );
}

// 优选行情服务器 -------------------------------------------------------------

const nodes = signal<QuoteNodePingDto[]>([]);
const nodePick = signal("");
const nodeNote = signal("");

function pingNodes() {
  nodeNote.set("正在检测…");
  // Lets the window paint first: the probe answers within its timeout.
  setTimeout(() => {
    try {
      nodes.set(Core.pingQuoteNodes(600));
      nodeNote.set(`共 ${nodes().length} 个服务器，${nodes().filter((row) => row.reachable).length} 个可用`);
    } catch (error) {
      nodeNote.set(String(error));
    }
  }, 60);
}

export function openServers() {
  nodePick.set(Core.activeQuoteNode());
  openDialog("servers");
  pingNodes();
}

function nodeState(row: QuoteNodePingDto): string {
  if (!row.reachable) return "无法连接";
  const ms = parseInt(row.latencyMs, 10);
  return ms <= 60 ? "优" : ms <= 150 ? "良" : "较慢";
}

function ServersBody() {
  return (
    <View class="min-h-0 flex-1 gap-2 p-3">
      <ListTable
        label="行情服务器"
        columns={[{ title: "选用", width: 44 }, { title: "名称", width: 180 }, { title: "地址", width: 170 }, { title: "ping值", width: 80 }, { title: "网络状况", width: 80 }, { title: "负载", width: 60 }]}
        rows={nodes().map((row) => [nodePick() === row.address ? "√" : "", row.name, row.address, row.latencyMs, nodeState(row), "----"])}
        selected={nodes().flatMap((row, index) => (row.address === nodePick() ? [index] : []))}
        onSelect={(rows) => nodePick.set(nodes()[rows[0]]?.address ?? "")}
        empty={nodeNote()}
      />
      <Footer note={nodeNote()}>
        <Btn label="ping值检测" onPress={pingNodes} />
        <Btn
          label="自动选择"
          onPress={() => {
            const best = nodes().filter((row) => row.reachable).sort((a, b) => parseInt(a.latencyMs, 10) - parseInt(b.latencyMs, 10))[0];
            if (best) nodePick.set(best.address);
          }}
        />
        <Btn
          label="确定"
          primary
          disabled={!nodePick()}
          onPress={() => {
            try {
              const changed = nodePick() !== Core.activeQuoteNode();
              Core.chooseQuoteNode(nodePick());
              if (changed) Core.quantfalconMarketReconnect();
              setNotice(changed ? `正在连接行情服务器 ${nodePick()}` : `已选用行情服务器 ${nodePick()}`);
              closeDialog("servers");
            } catch (error) {
              nodeNote.set(String(error));
            }
          }}
        />
        <Btn label="取消" onPress={() => closeDialog("servers")} />
      </Footer>
    </View>
  );
}

// 关于 -------------------------------------------------------------------

function AboutBody() {
  return (
    <View class="min-h-0 flex-1 gap-3 p-4">
      <View class="flex-row items-center gap-3">
        <Image src={brandLogo} style={{ width: 64, height: 64 }} />
        <Text class="text-[18px] text-black">QuantFalcon 期货行情交易软件</Text>
      </View>
      <Label text="版本：0.1.0" />
      <Group title="账号信息">
        <Label text={`行情服务器：${liveQuoteTick() >= 0 ? Core.activeQuoteNode() || "未连接" : ""}`} />
        <Label text="交易：保持关闭" />
      </Group>
      <Group title="本程序">
        <View class="gap-1">{Core.aboutInfo()
            .filter((line) => !line.startsWith("本地数据目录：") && !line.startsWith("本地程序 MD5："))
            .map((line) => (
              <Text class="text-[12px] text-black">
                {line}
              </Text>
            ))}</View>
      </Group>
      <View class="flex-1" />
      <Footer note=""><Btn label="确定" primary onPress={() => closeDialog("about")} /></Footer>
    </View>
  );
}

// 消息中心 / 历史资讯 ----------------------------------------------------------

const messageTab = signal("系统公告");
const messages = computed(() => {
  liveQuoteTick();
  try {
    return messageTab() === "系统公告" ? Core.newsPushed(217) : [];
  } catch {
    return [];
  }
});

export function openMessages() {
  try {
    ensureLogin();
  } catch (error) {
    setNotice(String(error));
  }
  openDialog("messages");
}

function MessagesBody() {
  return (
    <View class="min-h-0 flex-1">
      <View class="h-[34px] shrink-0 justify-center bg-[#2f6fb5] px-3"><Text class="text-[14px] text-white">消息中心</Text></View>
      <View class="min-h-0 flex-1 flex-row">
        <View class="w-[110px] shrink-0 border-r border-[#c0c0c0] bg-[#e8eef5] py-2">
          {["会员消息", "系统公告"].map((item) => (
            <Text class={`px-4 py-2 text-[13px] ${messageTab() === item ? "bg-[#cfe0f2] text-[#1f5f9f]" : "text-black"}`} accessibilityLabel={item} onPress={() => messageTab.set(item)}>{item}</Text>
          ))}
        </View>
        <View class="min-h-0 min-w-0 flex-1 p-2">
          <ListTable
            label="消息"
            columns={[{ title: "主题", width: 380 }, { title: "时间", width: 110 }]}
            rows={messages().map((row) => [row.title, newsTime(row.time, Date.now() / 1000)])}
            selected={[]}
            onSelect={(rows) => void openArticle(messages()[rows[0]].id)}
            empty={messageTab() === "会员消息" ? "会员服务未登录" : newsServerNote() || "暂无内容"}
          />
        </View>
      </View>
    </View>
  );
}

/** Titles start with the exchange in brackets: [上期所公告]. */
const noticeWords = (exchange: string) => noticeKeywords(exchange).map((word) => `${word}公告`);
const HISTORY_COLUMNS: Record<string, { words: string[]; kind: number }> = {
  上海期货交易所公告: { words: noticeWords("上海期货交易所"), kind: 139 },
  上海国际能源交易中心公告: { words: noticeWords("上海国际能源交易中心"), kind: 139 },
  大连商品交易所公告: { words: noticeWords("大连商品交易所"), kind: 139 },
  郑州商品交易所公告: { words: noticeWords("郑州商品交易所"), kind: 139 },
  广州期货交易所公告: { words: noticeWords("广州期货交易所"), kind: 139 },
  中国金融期货交易所公告: { words: noticeWords("中国金融期货交易所"), kind: 139 },
  大商所仓单交易报告: { words: ["仓单交易报告"], kind: 235 },
  大商所基差交易报告: { words: ["基差交易报告"], kind: 120 },
};
const beijingDay = (seconds: number) => new Date((seconds + 8 * 3600) * 1000).toISOString().slice(0, 10);
const historyDay = signal(beijingDay(Date.now() / 1000));
const historyColumn = signal("上海期货交易所公告");
const historyRows = signal<NewsItemDto[]>([]);
const historyNote = signal("");

async function searchHistory() {
  historyNote.set("正在查询…");
  historyRows.set([]);
  try {
    if (!(await newsReady())) {
      historyNote.set(newsServerNote());
      return;
    }
    const source = HISTORY_COLUMNS[historyColumn()];
    const lists = await Promise.all(source.words.map((word) => Core.newsSearch(word)));
    const pushed = Core.newsPushed(0).filter((row) => source.words.some((word) => row.title.includes(word)));
    const byId = new Map([...lists.flat(), ...pushed].map((row) => [row.id, row]));
    const found = [...byId.values()].filter((row) => row.kind === source.kind).sort((a, b) => Number(b.time) - Number(a.time));
    const rows = found.filter((row) => beijingDay(Number(row.time)) === historyDay());
    historyRows.set(rows);
    const oldest = found.reduce((day, row) => (beijingDay(Number(row.time)) < day ? beijingDay(Number(row.time)) : day), "9999");
    historyNote.set(rows.length ? `${rows.length} 条，点标题阅读` : found.length ? `该日没有内容。服务器最多给出最近的标题，最早到 ${oldest}` : "没有查到内容");
  } catch (error) {
    historyNote.set(String(error));
  }
}

function HistoryBody() {
  return (
    <View class="min-h-0 flex-1 flex-row gap-3 p-3">
      <View class="w-[230px] shrink-0 gap-2">
        <Label text="日期" />
        <View class="border border-[#c0c0c0] bg-white p-1">
          <Calendar
            headerClass="h-[26px] flex-row items-center justify-between"
            rowClass="flex-row justify-between"
            itemClass="h-[24px] min-w-[28px] items-center justify-center px-1 text-[12px] text-black hover:bg-[#e0eef9] data-outside:text-[#a0a0a0] data-today:font-bold selected:bg-[#0078d7] selected:text-white"
            renderItem={(item) => <Text>{item.kind === "weekday" ? "日一二三四五六"[item.value] : item.kind === "previous" ? "◀" : item.kind === "next" ? "▶" : item.kind.startsWith("month") ? `${item.value}月` : item.kind.startsWith("year") ? `${item.value}年` : String(item.value)}</Text>}
            value={historyDay()}
            onChange={(event) => {
              if (typeof event.value === "string") historyDay.set(event.value);
            }}
          />
        </View>
        <Label text="栏目" />
        <Choice label="栏目" width={228} value={historyColumn()} choices={Object.keys(HISTORY_COLUMNS)} onChange={(value) => historyColumn.set(value)} />
        <View class="flex-1" />
        <View class="flex-row gap-2">
          <Btn label="确定" primary onPress={() => void searchHistory()} />
          <Btn label="取消" onPress={() => closeDialog("newsHistory")} />
        </View>
      </View>
      <View class="min-h-0 min-w-0 flex-1 gap-2">
        <ListTable label="历史资讯" columns={[{ title: "时间", width: 90 }, { title: "标题", width: 460 }]} rows={historyRows().map((row) => [newsTime(row.time, Date.now() / 1000), row.title])} selected={[]} onSelect={(rows) => void openArticle(historyRows()[rows[0]].id)} empty="选择日期和栏目后点确定" />
        <Text class="text-[12px] text-[#a04000]">{historyNote()}</Text>
      </View>
    </View>
  );
}

// 软件锁屏 ----------------------------------------------------------------

const lockText = signal("");
const lockAgain = signal("");
const lockNote = signal("");

export function lockScreen() {
  lockText.set("");
  lockAgain.set("");
  lockNote.set("");
  if (lockDigest()) locked.set(true);
  else openDialog("lock");
}

function LockSetupBody() {
  const save = () => {
    if (!lockText()) return lockNote.set("请输入锁屏密码");
    if (lockText() !== lockAgain()) return lockNote.set("两次输入不一致");
    lockDigest.set(Core.lockDigest(lockText()));
    lockText.set("");
    lockAgain.set("");
    closeDialog("lock");
    locked.set(true);
  };
  return (
    <View class="min-h-0 flex-1 gap-3 p-4">
      <Label text="首次锁屏，请设置解锁密码" />
      <View class="flex-row items-center gap-2"><Label text="锁屏密码" width={64} /><Field label="锁屏密码" masked value={lockText()} onChange={(value) => lockText.set(value)} /></View>
      <View class="flex-row items-center gap-2"><Label text="再次输入" width={64} /><Field label="再次输入" masked value={lockAgain()} onChange={(value) => lockAgain.set(value)} onSubmit={save} /></View>
      <Label dim text="密码只用于遮住本程序的画面，重启后重新设置。请不要使用交易密码。" />
      <View class="flex-1" />
      <Footer note={lockNote()}>
        <Btn label="锁屏" primary onPress={save} />
        <Btn label="取消" onPress={() => closeDialog("lock")} />
      </Footer>
    </View>
  );
}

/** Takes the place of the whole main window while it is locked. */
export function LockScreen() {
  const unlock = () => {
    if (Core.lockDigest(lockText()) !== lockDigest()) {
      lockNote.set("密码不正确");
      lockText.set("");
      return;
    }
    lockText.set("");
    lockNote.set("");
    locked.set(false);
  };
  return (
    <View class="min-h-0 flex-1 items-center justify-center bg-[#101214]" accessibilityLabel="软件已锁屏">
      <View class="w-[320px] gap-3 border border-[#808080] bg-[#f0f0f0] p-4">
        <Text class="text-[14px] text-black">软件已锁屏</Text>
        <View class="flex-row gap-2">
          <Field label="解锁密码" masked placeholder="请输入锁屏密码" value={lockText()} onChange={(value) => lockText.set(value)} onSubmit={unlock} />
          <Btn label="解锁" primary onPress={unlock} />
        </View>
        <Text class="text-[12px] text-[#c00000]">{lockNote()}</Text>
      </View>
    </View>
  );
}

export function SystemDialogs() {
  return (
    <>
      <MenuDialog name="statusQuotes" title={() => "管理关注报价"} width={760} height={500} body={StatusBody} />
      <MenuDialog name="clean" title={() => "软件清理"} width={420} height={340} body={CleanBody} />
      <MenuDialog name="drawings" title={() => "画线管理"} width={800} height={440} body={DrawingsBody} />
      <MenuDialog name="network" title={() => "网络状况报告"} width={480} height={360} body={NetworkBody} />
      <MenuDialog name="cpu" title={() => "CPU状态报告"} width={480} height={360} body={CpuBody} />
      <MenuDialog name="servers" title={() => "优选行情服务器"} width={680} height={440} body={ServersBody} />
      <MenuDialog name="about" title={() => "关于 QuantFalcon"} width={520} height={480} body={AboutBody} />
      <MenuDialog name="messages" title={() => "消息中心"} width={680} height={420} body={MessagesBody} />
      <MenuDialog name="newsHistory" title={() => "申请历史资讯"} width={860} height={440} body={HistoryBody} />
      <MenuDialog name="lock" title={() => "软件锁屏"} width={360} height={230} body={LockSetupBody} />
    </>
  );
}
