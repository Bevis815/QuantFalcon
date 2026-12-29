// SPDX-License-Identifier: GPL-3.0-only
import { computed, signal, Scroll, View } from "nsh";
import { Text } from "../ui/localized";
import { Core } from "quantfalcon-native";
import { liveSymbolCount, quoteRows } from "../store";
import { LIVE_BOARD_LIMIT } from "../pages/quote-board";
import { MenuDialog } from "./menu-dialog";
import { Btn, Check, Choice, Dialog, Field, Label, ListTable, Tabs } from "../ui/dialog-kit";
import { RULE_LABEL, type Rule, type RuleKind } from "./alert-engine";
import { forgetAlert, lookup, openContract, popupRows, radarRanges, radarSymbols, saveAlerts, saveRadars } from "./monitor";
import {
  alertRecords,
  alerts,
  closeDialog,
  nextId,
  openDialog,
  radarRecords,
  radars,
  TRIGGER_LABEL,
  type AlertRecord,
  type MarketRadar,
  type PriceAlert,
  type TriggerMode,
} from "./state";

const DEFAULT_SOUND = "warn.wav";
const PERCENTS = ["1", "2", "3", "4", "5", "6", "7", "8", "9"];

function triggerOf(label: string): TriggerMode {
  return (Object.keys(TRIGGER_LABEL) as TriggerMode[]).find((key) => TRIGGER_LABEL[key] === label) ?? "once";
}

/** The rules being edited: a checked kind with its threshold text. */
function ruleDraft() {
  const on = signal<RuleKind[]>([]);
  const values = signal<Partial<Record<RuleKind, string>>>({});
  return {
    has: (kind: RuleKind) => on().includes(kind),
    toggle: (kind: RuleKind, checked: boolean) => on.set(checked ? [...on(), kind] : on().filter((item) => item !== kind)),
    value: (kind: RuleKind, fallback = "") => values()[kind] ?? fallback,
    setValue: (kind: RuleKind, value: string) => values.set({ ...values(), [kind]: value }),
    reset(rules: Rule[]) {
      on.set(rules.map((rule) => rule.kind));
      values.set(Object.fromEntries(rules.filter((rule) => rule.value).map((rule) => [rule.kind, String(rule.value)])));
    },
    rules(fallback: string): Rule[] {
      return on().map((kind) => {
        const percent = kind === "rise" || kind === "fall" || kind === "fastUp" || kind === "fastDown";
        const value = Number(values()[kind] ?? (percent ? fallback : ""));
        return value > 0 ? { kind, value } : { kind };
      });
    },
  };
}

/** A checked condition whose threshold is not a positive number. */
function badRule(rules: Rule[]): string {
  const needs: RuleKind[] = ["upper", "lower", "rise", "fall", "fastUp", "fastDown"];
  const bad = rules.find((rule) => needs.includes(rule.kind) && !rule.value);
  return bad ? `“${RULE_LABEL[bad.kind]}”需要填写大于 0 的数值` : "";
}

function SoundPick(props: { value: string; onChange: (value: string) => void }) {
  return (
    <View class="flex-row items-center gap-2">
      <Check label="设置音效" checked={props.value !== ""} onChange={(checked) => props.onChange(checked ? DEFAULT_SOUND : "")} />
      <Choice label="音效文件" value={props.value || "无"} choices={Core.sounds()} disabled={!props.value} width={150} onChange={props.onChange} />
      <Btn label="试听" width={48} disabled={!props.value} onPress={() => void Core.playSound(props.value)} />
    </View>
  );
}

// 市场雷达 ---------------------------------------------------------------

const radarRules = ruleDraft();
const radarId = signal(0);
const radarTab = signal("期货范围");
const radarPick = signal<string[]>([]);
const radarSound = signal(DEFAULT_SOUND);
const radarTrigger = signal<TriggerMode>("once");
const radarMain = signal(true);
const radarExcludeOn = signal(false);
const radarExclude = signal("");
const radarNote = signal("");

export function openRadar(radar?: MarketRadar) {
  radarId.set(radar?.id ?? 0);
  radarTab.set("期货范围");
  radarPick.set(radar?.ranges ?? []);
  radarRules.reset(radar?.rules ?? []);
  radarSound.set(radar ? radar.sound : DEFAULT_SOUND);
  radarTrigger.set(radar?.trigger ?? "once");
  radarMain.set(radar?.mainOnly ?? true);
  radarExcludeOn.set((radar?.exclude.length ?? 0) > 0);
  radarExclude.set(radar?.exclude.join(",") ?? "");
  radarNote.set("");
  openDialog("radar");
}

function saveRadar() {
  const rules = radarRules.rules("1");
  if (radarPick().length === 0) return radarNote.set("请选择雷达范围");
  if (rules.length === 0) return radarNote.set("请选择雷达条件");
  const radar: MarketRadar = {
    id: radarId() || nextId(radars.get()),
    ranges: radarPick(),
    rules,
    trigger: radarTrigger(),
    sound: radarSound(),
    mainOnly: radarMain(),
    exclude: radarExcludeOn() ? radarExclude().split(/[,，\s]+/).filter(Boolean) : [],
  };
  if (radarSymbols(radar).length === 0) return radarNote.set("所选范围没有合约");
  saveRadars(radarId() ? radars.get().map((item) => (item.id === radar.id ? radar : item)) : [...radars.get(), radar]);
  closeDialog("radar");
  openDialog("radarList");
}

function RadarRule(props: { kind: RuleKind; unit?: "%" | "手" }) {
  return (
    <View class="h-[26px] flex-row items-center gap-1">
      <Check label={RULE_LABEL[props.kind]} width={84} checked={radarRules.has(props.kind)} onChange={(checked) => radarRules.toggle(props.kind, checked)} />
      {props.unit === "%" ? (
        <>
          <Choice label={`${RULE_LABEL[props.kind]}阈值`} width={52} value={radarRules.value(props.kind, "1")} choices={PERCENTS} onChange={(value) => radarRules.setValue(props.kind, value)} />
          <Label text="%" />
        </>
      ) : props.unit === "手" ? (
        <>
          <Field label={`${RULE_LABEL[props.kind]}阈值`} width={52} placeholder="默认" value={radarRules.value(props.kind)} onChange={(value) => radarRules.setValue(props.kind, value)} />
          <Label text="手" />
        </>
      ) : null}
    </View>
  );
}

function RadarBody() {
  return (
    <View class="min-h-0 flex-1 gap-3 p-3">
      <Tabs items={["期货范围", "期权范围", "股票范围"]} value={radarTab()} onChange={(value) => radarTab.set(value)} />
      <Scroll class="h-[118px] shrink-0 border border-[#d0d0d0] bg-white">
        <View class="flex-row flex-wrap gap-y-1 p-2">
          {radarRanges(radarTab()).map((range) => (
            <Check
              label={range}
              width={138}
              checked={radarPick().includes(range)}
              onChange={(checked) => radarPick.set(checked ? [...radarPick(), range] : radarPick().filter((item) => item !== range))}
            />
          ))}
        </View>
      </Scroll>
      <Label text="雷达条件" />
      <View class="flex-row gap-4">
        <View><RadarRule kind="newHigh" /><RadarRule kind="newLow" /><RadarRule kind="bigBid" unit="手" /><RadarRule kind="bigAsk" unit="手" /></View>
        <View><RadarRule kind="rise" unit="%" /><RadarRule kind="fall" unit="%" /><RadarRule kind="bigTrade" unit="手" /></View>
        <View><RadarRule kind="sealRise" /><RadarRule kind="sealFall" /><RadarRule kind="openRise" /><RadarRule kind="openFall" /></View>
        <View><RadarRule kind="fastUp" unit="%" /><RadarRule kind="fastDown" unit="%" /></View>
      </View>
      <Label dim text="大单的默认阈值：持仓量的1/1000" />
      <SoundPick value={radarSound()} onChange={(value) => radarSound.set(value)} />
      <View class="flex-row items-center gap-2">
        <Check label="过滤特定品种" checked={radarExcludeOn()} onChange={(checked) => radarExcludeOn.set(checked)} />
        <Field label="过滤的品种" width={220} placeholder="品种或合约代码，逗号分隔" disabled={!radarExcludeOn()} value={radarExclude()} onChange={(value) => radarExclude.set(value)} />
      </View>
      <Check label="过滤非主力合约" checked={radarMain()} onChange={(checked) => radarMain.set(checked)} />
      <View class="flex-row items-center gap-2">
        <Label text="触发方式" />
        <Choice label="触发方式" width={110} value={TRIGGER_LABEL[radarTrigger()]} choices={[TRIGGER_LABEL.once, TRIGGER_LABEL.repeat]} onChange={(value) => radarTrigger.set(triggerOf(value))} />
      </View>
      <View class="flex-1" />
      <View class="flex-row items-center gap-2">
        <Text class="min-w-0 flex-1 text-[12px] text-[#c00000]">{radarNote()}</Text>
        <Btn label="确定" primary onPress={saveRadar} />
        <Btn label="取消" onPress={() => closeDialog("radar")} />
      </View>
    </View>
  );
}

// 批量预警 / 单个合约的预警 -------------------------------------------------

const alertRules = ruleDraft();
const alertId = signal(0);
const alertPick = signal<number[]>([]);
const alertFind = signal("");
const alertExtra = signal<{ symbol: string; name: string }[]>([]);
const alertSound = signal(DEFAULT_SOUND);
const alertTrigger = signal<TriggerMode>("once");
const alertRemark = signal("");
const alertNote = signal("");
const prices = signal({ upper1: "", upper2: "", lower1: "", lower2: "" });

const alertContracts = computed(() => {
  const seen = new Set(alertExtra().map((row) => row.symbol));
  return [...alertExtra(), ...quoteRows().filter((row) => !seen.has(row.symbol)).map((row) => ({ symbol: row.symbol, name: row.name || row.symbol }))];
});

/** Opens the batch form, or the form of one alert (with its price limits). */
export function openAlertForm(alert?: PriceAlert, symbol?: string) {
  const own = alert ? { symbol: alert.symbol, name: alert.name } : symbol ? { symbol, name: lookup(symbol)?.name || symbol } : null;
  alertId.set(alert?.id ?? 0);
  alertExtra.set(own ? [own] : []);
  alertPick.set(own ? [0] : []);
  alertFind.set("");
  const limits = (kind: RuleKind) => (alert?.rules ?? []).filter((rule) => rule.kind === kind).map((rule) => String(rule.value));
  const [upper1 = "", upper2 = ""] = limits("upper");
  const [lower1 = "", lower2 = ""] = limits("lower");
  prices.set({ upper1, upper2, lower1, lower2 });
  alertRules.reset((alert?.rules ?? []).filter((rule) => rule.kind !== "upper" && rule.kind !== "lower"));
  alertSound.set(alert ? alert.sound : DEFAULT_SOUND);
  alertTrigger.set(alert?.trigger ?? "once");
  alertRemark.set(alert?.note ?? "");
  alertNote.set("");
  openDialog("batch");
}

function findContract() {
  const row = lookup(alertFind().trim());
  if (!row) return alertNote.set(`没有找到合约 ${alertFind().trim()}`);
  alertNote.set("");
  const at = alertContracts().findIndex((item) => item.symbol === row.symbol);
  if (at >= 0) return alertPick.set([...new Set([...alertPick(), at])]);
  alertExtra.set([{ symbol: row.symbol, name: row.name || row.symbol }, ...alertExtra()]);
  alertPick.set([0, ...alertPick().map((index) => index + 1)]);
  alertFind.set("");
}

function saveAlertForm() {
  const chosen = alertPick().map((index) => alertContracts()[index]).filter(Boolean);
  const limits: Rule[] = [];
  for (const [text, kind] of [[prices().upper1, "upper"], [prices().upper2, "upper"], [prices().lower1, "lower"], [prices().lower2, "lower"]] as const) {
    if (!text.trim()) continue;
    if (!(Number(text) > 0)) return alertNote.set(`价格“${text}”无效`);
    limits.push({ kind, value: Number(text) });
  }
  const rules = [...limits, ...alertRules.rules("")];
  if (chosen.length === 0) return alertNote.set("请选择合约");
  if (rules.length === 0) return alertNote.set("请设置预警条件");
  const bad = badRule(rules);
  if (bad) return alertNote.set(bad);
  const made = chosen.map((row, index): PriceAlert => ({
    id: alertId() || nextId(alerts.get()) + index,
    symbol: row.symbol,
    name: row.name,
    rules,
    trigger: alertTrigger(),
    sound: alertSound(),
    note: alertRemark().trim(),
    fired: [],
  }));
  if (alertId()) forgetAlert(alertId());
  saveAlerts(alertId() ? alerts.get().map((item) => (item.id === alertId() ? made[0] : item)) : [...alerts.get(), ...made]);
  closeDialog("batch");
  openDialog("alertList");
}

function AlertRule(props: { kind: RuleKind; label: string; percent?: boolean }) {
  return (
    <View class="h-[26px] w-[250px] flex-row items-center gap-1">
      <Check label={props.label} width={92} checked={alertRules.has(props.kind)} onChange={(checked) => alertRules.toggle(props.kind, checked)} />
      {props.percent ? (
        <>
          <Field label={props.label} width={80} value={alertRules.value(props.kind)} onChange={(value) => alertRules.setValue(props.kind, value)} />
          <Label text="%" />
        </>
      ) : null}
    </View>
  );
}

function PriceField(props: { name: "upper1" | "upper2" | "lower1" | "lower2"; label: string }) {
  return (
    <View class="h-[26px] w-[250px] flex-row items-center gap-1">
      <Label text={props.label} width={92} />
      <Field label={props.label} width={110} value={prices()[props.name]} onChange={(value) => prices.set({ ...prices(), [props.name]: value })} />
    </View>
  );
}

function AlertBody() {
  return (
    <View class="min-h-0 flex-1 gap-2 p-3">
      <View class="flex-row items-center gap-2">
        <Label text={alertId() ? "合约" : "自选（按住 Ctrl 可多选）"} />
        <View class="flex-1" />
        <Field label="合约代码" width={120} placeholder="合约代码" value={alertFind()} onChange={(value) => alertFind.set(value)} onSubmit={findContract} />
        <Btn label="加入" width={48} disabled={alertId() > 0} onPress={findContract} />
        <Btn label="全选" width={48} disabled={alertId() > 0} onPress={() => alertPick.set(alertContracts().map((_, index) => index))} />
      </View>
      <ListTable
        label="预警合约"
        columns={[{ title: "合约名", width: 220 }, { title: "代码", width: 180 }]}
        rows={(alertId() ? alertExtra() : alertContracts()).map((row) => [row.name, row.symbol])}
        selected={alertPick()}
        onSelect={(rows) => alertPick.set(rows)}
        empty="自选列表为空，请用合约代码加入"
      />
      <Label text="预警条件" />
      <View class="flex-row flex-wrap">
        <PriceField name="upper1" label="价格上限1" /><PriceField name="upper2" label="价格上限2" />
        <PriceField name="lower1" label="价格下限1" /><PriceField name="lower2" label="价格下限2" />
        <AlertRule kind="touchRise" label="触及涨板" /><AlertRule kind="touchFall" label="触及跌板" />
        <AlertRule kind="newHigh" label="创今日新高" /><AlertRule kind="newLow" label="创今日新低" />
        <AlertRule kind="rise" label="涨幅阈值" percent /><AlertRule kind="fall" label="跌幅阈值" percent />
        <AlertRule kind="fastUp" label="速涨阈值" percent /><AlertRule kind="fastDown" label="速跌阈值" percent />
      </View>
      <SoundPick value={alertSound()} onChange={(value) => alertSound.set(value)} />
      <View class="flex-row items-center gap-2">
        <Label text="触发方式" />
        <Choice label="触发方式" width={110} value={TRIGGER_LABEL[alertTrigger()]} choices={Object.values(TRIGGER_LABEL)} onChange={(value) => alertTrigger.set(triggerOf(value))} />
        <Label text="备注" />
        <Field label="备注" value={alertRemark()} onChange={(value) => alertRemark.set(value)} />
      </View>
      <Label dim text="触及停板价预警只支持国内合约" />
      <View class="flex-row items-center gap-2">
        <Text class="min-w-0 flex-1 text-[12px] text-[#c00000]">{alertNote()}</Text>
        <Btn label="确定" primary onPress={saveAlertForm} />
        <Btn label="取消" onPress={() => closeDialog("batch")} />
      </View>
    </View>
  );
}

// 列表 ------------------------------------------------------------------

const RECORD_COLUMNS = [{ title: "触发时间", width: 150 }, { title: "合约名", width: 130 }, { title: "代码", width: 100 }, { title: "触发条件", width: 420 }];
const recordRow = (row: AlertRecord) => [row.time, row.name, row.symbol, row.text];
const matches = (find: string, ...texts: string[]) => !find.trim() || texts.some((text) => text.toUpperCase().includes(find.trim().toUpperCase()));

const listTab = signal("预警列表");
const listPick = signal<number[]>([]);
const listFind = signal("");
const confirmClear = signal("");

const shownAlerts = computed(() => alerts.get().filter((row) => matches(listFind(), row.name, row.symbol)));
const shownRecords = computed(() => alertRecords.get().filter((row) => matches(listFind(), row.name, row.symbol)));

/** 清除列表 asks once more: the second press clears. */
function clearTwice(name: string, clear: () => void) {
  if (confirmClear() === name) {
    confirmClear.set("");
    clear();
  } else {
    confirmClear.set(name);
    setTimeout(() => confirmClear.set(""), 4000);
  }
}

function ruleCell(rules: Rule[], kind: RuleKind, at = 0): string {
  const rule = rules.filter((item) => item.kind === kind)[at];
  if (!rule) return "";
  if (kind === "upper" || kind === "lower") return String(rule.value);
  return rule.value ? `${rule.value}${kind.startsWith("big") ? "手" : "%"}` : "√";
}

function AlertListBody() {
  const records = () => listTab() === "触发记录";
  const picked = () => shownAlerts()[listPick()[0]];
  return (
    <View class="min-h-0 flex-1 gap-2 p-3">
      <Tabs items={["预警列表", "触发记录"]} value={listTab()} onChange={(value) => { listTab.set(value); listPick.set([]); }} />
      {records() ? (
        <ListTable label="触发记录" columns={RECORD_COLUMNS} rows={shownRecords().map(recordRow)} selected={listPick()} onSelect={(rows) => listPick.set(rows)} onOpen={(row) => openContract(shownRecords()[row].symbol)} />
      ) : (
        <ListTable
          label="预警列表"
          columns={[
            { title: "序号", width: 40 }, { title: "合约名", width: 110 },
            { title: "价格上限1", width: 74 }, { title: "价格上限2", width: 74 }, { title: "触及涨板", width: 64 }, { title: "创今日新高", width: 74 },
            { title: "价格下限1", width: 74 }, { title: "价格下限2", width: 74 }, { title: "触及跌板", width: 64 }, { title: "创今日新低", width: 74 },
            { title: "涨幅", width: 48 }, { title: "跌幅", width: 48 }, { title: "速涨", width: 48 }, { title: "速跌", width: 48 },
            { title: "触发方式", width: 68 }, { title: "状态", width: 60 }, { title: "备注", width: 120 },
          ]}
          rows={shownAlerts().map((row, index) => [
            String(index + 1), row.name,
            ruleCell(row.rules, "upper"), ruleCell(row.rules, "upper", 1), ruleCell(row.rules, "touchRise"), ruleCell(row.rules, "newHigh"),
            ruleCell(row.rules, "lower"), ruleCell(row.rules, "lower", 1), ruleCell(row.rules, "touchFall"), ruleCell(row.rules, "newLow"),
            ruleCell(row.rules, "rise"), ruleCell(row.rules, "fall"), ruleCell(row.rules, "fastUp"), ruleCell(row.rules, "fastDown"),
            TRIGGER_LABEL[row.trigger], row.fired.length ? "已触发" : "监控中", row.note,
          ])}
          selected={listPick()}
          onSelect={(rows) => listPick.set(rows)}
          onOpen={(row) => openContract(shownAlerts()[row].symbol)}
        />
      )}
      <View class="flex-row items-center gap-2">
        <Btn label="新建" onPress={() => openAlertForm()} />
        <Btn label="修改" disabled={records() || !picked()} onPress={() => openAlertForm(picked())} />
        <Btn
          label="删除"
          disabled={listPick().length === 0}
          onPress={() => {
            if (records()) {
              const gone = listPick().map((index) => shownRecords()[index]);
              alertRecords.set(alertRecords.get().filter((row) => !gone.includes(row)));
            } else {
              const gone = listPick().map((index) => shownAlerts()[index]?.id);
              saveAlerts(alerts.get().filter((row) => !gone.includes(row.id)));
            }
            listPick.set([]);
          }}
        />
        <Btn
          label={confirmClear() === "alerts" ? "再点一次清除" : "清除列表"}
          onPress={() => clearTwice("alerts", () => { if (records()) alertRecords.set([]); else saveAlerts([]); listPick.set([]); })}
        />
        <Field label="查找预警合约" width={130} placeholder="查找" value={listFind()} onChange={(value) => { listFind.set(value); listPick.set([]); }} />
        <View class="flex-1" />
        <Btn label="关闭" onPress={() => closeDialog("alertList")} />
      </View>
    </View>
  );
}

const radarListTab = signal("雷达列表");
const radarListPick = signal<number[]>([]);
const RADAR_KINDS: RuleKind[] = ["newHigh", "newLow", "bigBid", "bigAsk", "rise", "fall", "bigTrade", "sealRise", "sealFall", "openRise", "openFall", "fastUp", "fastDown"];

function RadarListBody() {
  const records = () => radarListTab() === "触发记录";
  const wanted = () => new Set(radars.get().flatMap(radarSymbols)).size;
  return (
    <View class="min-h-0 flex-1 gap-2 p-3">
      <Tabs items={["雷达列表", "触发记录"]} value={radarListTab()} onChange={(value) => { radarListTab.set(value); radarListPick.set([]); }} />
      {records() ? (
        <ListTable label="雷达触发记录" columns={RECORD_COLUMNS} rows={radarRecords.get().map(recordRow)} selected={radarListPick()} onSelect={(rows) => radarListPick.set(rows)} onOpen={(row) => openContract(radarRecords.get()[row].symbol)} />
      ) : (
        <ListTable
          label="雷达列表"
          columns={[{ title: "序号", width: 40 }, { title: "雷达范围", width: 170 }, ...RADAR_KINDS.map((kind) => ({ title: RULE_LABEL[kind], width: 74 })), { title: "触发方式", width: 70 }]}
          rows={radars.get().map((row, index) => [String(index + 1), row.ranges.join("、"), ...RADAR_KINDS.map((kind) => ruleCell(row.rules, kind)), TRIGGER_LABEL[row.trigger]])}
          selected={radarListPick()}
          onSelect={(rows) => radarListPick.set(rows)}
          onOpen={(row) => openRadar(radars.get()[row])}
        />
      )}
      {radars.get().length ? <Label dim text={`范围内共 ${wanted()} 个合约。行情通道一次最多订阅 ${LIVE_BOARD_LIMIT} 个（当前 ${liveSymbolCount()} 个），超出的合约不会触发。`} /> : null}
      <View class="flex-row items-center gap-2">
        <Btn label="新建" onPress={() => openRadar()} />
        <Btn label="修改" disabled={records() || radarListPick().length === 0} onPress={() => openRadar(radars.get()[radarListPick()[0]])} />
        <Btn
          label="删除"
          disabled={radarListPick().length === 0}
          onPress={() => {
            const keep = <T,>(list: T[]) => list.filter((_, index) => !radarListPick().includes(index));
            if (records()) radarRecords.set(keep(radarRecords.get()));
            else saveRadars(keep(radars.get()));
            radarListPick.set([]);
          }}
        />
        <Btn
          label={confirmClear() === "radars" ? "再点一次清除" : "清除列表"}
          onPress={() => clearTwice("radars", () => { if (records()) radarRecords.set([]); else saveRadars([]); radarListPick.set([]); })}
        />
        <View class="flex-1" />
        <Btn label="关闭" onPress={() => closeDialog("radarList")} />
      </View>
    </View>
  );
}

const popupOpen = computed(() => popupRows().length > 0);

export function AlertDialogs() {
  return (
    <>
      <MenuDialog name="radar" title={() => "市场雷达设置"} width={640} height={620} body={RadarBody} />
      <MenuDialog name="batch" title={() => (alertId() ? "修改预警" : "添加批量预警")} width={560} height={640} body={AlertBody} />
      <MenuDialog name="alertList" title={() => "价格预警列表"} width={940} height={480} body={AlertListBody} />
      <MenuDialog name="radarList" title={() => "市场雷达列表"} width={940} height={480} body={RadarListBody} />
      {popupOpen() ? (
        <Dialog id="quantfalcon-alert-popup" title="预警合约" width={820} height={260} onClose={() => popupRows.set([])}>
          <View class="min-h-0 flex-1 p-2">
            <ListTable label="触发的预警" columns={RECORD_COLUMNS} rows={popupRows().map(recordRow)} selected={[]} onSelect={() => {}} onOpen={(row) => openContract(popupRows()[row].symbol)} />
          </View>
        </Dialog>
      ) : null}
    </>
  );
}
