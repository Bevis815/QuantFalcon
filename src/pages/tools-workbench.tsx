// SPDX-License-Identifier: GPL-3.0-only
import { effect, Picker, Scroll, signal, View } from "nsh";
import { Text } from "../ui/localized";
import { pickSavePath } from "nsh/desktop";
import { writeFile } from "fs/promises";
import { Core, type DrawingDto, type QuoteNodePingDto } from "quantfalcon-native";
import { Button } from "../ui/button";
import { Input } from "../ui/input";
import { klineChartPage } from "./kline-chart-state";
import {
  addLocalCondition,
  checkLocalConditions,
  conditionCompareDraft,
  conditionPriceDraft,
  conditionQtyDraft,
  conditionSideDraft,
  importWatchlistText,
  klineSymbol,
  loadNewsClasses,
  localConditionRows,
  localPriceWarningRows,
  refreshPriceWarnings,
  addLocalPriceWarning,
  removeLocalPriceWarning,
  newsClasses,
  parseSettlementBytes,
  refreshConditions,
  refreshDrawings,
  removeLocalCondition,
  setConditionCompare,
  setConditionPrice,
  setConditionQty,
  setConditionSide,
  setToolsNote,
  setWorkspace,
  settlementSummary,
  toolsStatus,
} from "../store";

const toolTabs = ["系统工具", "个性化", "数据与导入导出", "条件单", "结算单", "资讯分类"] as const;

const toolTab = signal<string>("系统工具");

/** Opens the 系统工具 workbench on one tab (used by the shell menus). */
export function showToolsTab(tab: string) {
  toolTab.set(tab === "帮助" ? "系统工具" : tab);
}
const pingRows = signal<QuoteNodePingDto[]>([]);
const pingNote = signal("点击下方按钮探测行情配置文件中的 8206 行情节点（TCP 建连耗时）。");
const aboutRows = signal<string[]>([]);
const logRows = signal<string[]>([]);
const logNote = signal("日志保留最近 200 条内存日志。");
const drawList = signal<DrawingDto[]>([]);
const warnSymbol = signal("");
const warnPrice = signal("");
const warnCompare = signal(">=");
const drawNote = signal("画线列表来自当前 K 线合约的本地 SQLite。");

let formulaCountCache: number | null = null;
function formulaCount(): number {
  if (formulaCountCache === null) {
    try {
      formulaCountCache = Core.formulaLibrary().length;
    } catch {
      formulaCountCache = 0;
    }
  }
  return formulaCountCache;
}

async function reloadDrawList() {
  const sym = klineSymbol();
  if (!sym) {
    drawList.set([]);
    drawNote.set("尚未选择合约，无法读取画线。");
    return;
  }
  try {
    const rows = await Core.listDrawings(sym);
    drawList.set(rows);
    drawNote.set(`当前合约 ${sym} 本地画线 ${rows.length} 条。`);
  } catch (error) {
    drawList.set([]);
    drawNote.set(String(error));
  }
}

async function deleteDrawing(id: number) {
  const sym = klineSymbol();
  if (!sym) return;
  try {
    const rows = await Core.removeDrawing(sym, id);
    drawList.set(rows);
    drawNote.set(`已删除画线 #${id}。`);
    await refreshDrawings();
  } catch (error) {
    drawNote.set(String(error));
  }
}

async function clearAllDrawings() {
  const sym = klineSymbol();
  if (!sym) return;
  try {
    const rows = await Core.clearDrawings(sym);
    drawList.set(rows);
    drawNote.set(`已清空 ${sym} 的本地画线。`);
    await refreshDrawings();
  } catch (error) {
    drawNote.set(String(error));
  }
}

const shortcutRows: [string, string][] = [
  ["F1", "在线客服 / 帮助"],
  ["1 … 9、0", "K 线周期：1/3/5/10/15/30/60 分钟、日线、Tick"],
  ["Shift+1 … Shift+9", "周期快捷切换"],
  ["Ctrl+S", "保存页面（停靠布局）"],
  ["Ctrl+Alt+O", "截图"],
  ["Ctrl+W", "窗口 / 全屏状态切换"],
  ["Ctrl+Alt+K", "软件锁屏"],
  ["Alt+S", "将当前合约加入自选"],
  ["Alt+T", "临时隐藏手工画线"],
  ["Alt+R", "临时隐藏主图指标线"],
  ["Alt+N", "临时隐藏交易日记"],
  ["Alt+M", "显示价格预警线"],
  ["Alt+O", "显示投机单持仓成本线"],
  ["Ctrl+O", "显示条件单线 / 损盈线 / 挂单线"],
  ["Ctrl+B", "显示交易记录红绿点"],
  ["Ctrl+K", "临时放大 K 线图主图"],
  ["Ctrl+↑ / Ctrl+↓", "临时纵向放大 / 压缩显示比例"],
  ["Ctrl+M / Ctrl+X", "多股同列 / 多周期同列"],
  ["Insert / Delete", "增加 / 删除副图子窗口"],
  ["Ctrl+D", "当日逐笔数据统计分析"],
];

function pingNodes() {
  try {
    const rows = Core.pingQuoteNodes(600);
    pingRows.set(rows);
    const ok = rows.filter((row) => row.reachable).length;
    pingNote.set(`探测完成：${ok}/${rows.length} 个节点可 TCP 建连（未发送登录帧）。`);
  } catch (error) {
    pingNote.set(String(error));
  }
}

function refreshLogs() {
  try {
    const rows = Core.recentLogs();
    logRows.set(rows);
    logNote.set(`日志共 ${rows.length} 条（最近 200 条内存日志）。`);
  } catch (error) {
    logNote.set(String(error));
  }
}

function showAbout() {
  try {
    aboutRows.set(Core.aboutInfo());
  } catch (error) {
    aboutRows.set([String(error)]);
  }
}

export function ToolsWorkbench() {
  const drawRows = () => drawList();
  const symbol = () => klineSymbol();
  effect(() => {
    if (toolTab() === "系统工具") void reloadDrawList();
  });

  return (
    <Scroll class="min-h-0 flex-1 bg-background">
      <View class="gap-2 px-3 py-2">
        <View class="flex-row flex-wrap items-center gap-2">
          <Text class="text-sm text-foreground">系统工具</Text>
          <Text class="text-xs text-muted-foreground">{`${symbol() || "未选择合约"} · 行情 ${Core.status().quoteState} · 存储 ${Core.status().storage}`}</Text>
        </View>
        <View class="flex-row flex-wrap gap-1 border-b border-border pb-1">
          {toolTabs.map((tab) => (
            <Button
              label={tab}
              size="sm"
              variant="ghost"
              selected={toolTab() === tab}
              onPress={() => {
                toolTab.set(tab);
                if (tab === "系统工具") refreshLogs();
              }}
            />
          ))}
        </View>
        <Text class="text-xs text-muted-foreground">{toolsStatus()}</Text>

        {toolTab() === "系统工具" ? (
          <View class="gap-2">
            <View class="gap-1 rounded border border-border p-2">
              <Text class="text-sm text-foreground">网络状况报告 · 优选行情服务器</Text>
              <Text class="text-xs text-muted-foreground">{pingNote()}</Text>
              <View class="flex-row flex-wrap items-center gap-2">
                <Button label="ping 行情服务器" size="sm" onPress={pingNodes} />
                <Button label="打开行情登录" size="sm" onPress={() => setWorkspace("quotes")} />
              </View>
              {pingRows().map((row) => (
                <View class="flex-row gap-2">
                  <Text class="w-40 text-xs text-foreground">{row.name}</Text>
                  <Text class="w-40 text-xs text-muted-foreground">{row.address}</Text>
                  <Text class={`w-16 text-xs ${row.reachable ? "text-up" : "text-down"}`}>{row.reachable ? "可达" : "不可达"}</Text>
                  <Text class="text-xs text-muted-foreground">{row.latencyMs}</Text>
                </View>
              ))}
            </View>

            <View class="gap-1 rounded border border-border p-2">
              <Text class="text-sm text-foreground">指标管理器 / 公式库</Text>
              <Text class="text-xs text-muted-foreground">
                {`公式库共 ${formulaCount()} 个指标：程序自带的系统指标，以及“自编”里自己保存或导入的。`}
              </Text>
              <View class="flex-row flex-wrap gap-2">
                <Button label="打开公式管理器" size="sm" onPress={() => setWorkspace("formula")} />
              </View>
            </View>

            <View class="gap-1 rounded border border-border p-2">
              <Text class="text-sm text-foreground">画线管理</Text>
              <Text class="text-xs text-muted-foreground">{drawNote()}</Text>
              <View class="flex-row flex-wrap gap-2">
                <Button label="刷新画线" size="sm" onPress={() => void reloadDrawList()} />
                <Button label="清空当前合约画线" size="sm" variant="secondary" onPress={() => void clearAllDrawings()} />
              </View>
              {drawRows().map((row: DrawingDto) => (
                <View class="flex-row items-center gap-2">
                  <Text class="flex-1 text-xs text-foreground">
                    {`#${row.id} ${row.kind} ${row.price}${row.text ? ` “${row.text}”` : ""}${row.label ? ` ${row.label}` : ""}`}
                  </Text>
                  <Button
                    label="删除"
                    size="sm"
                    variant="ghost"
                    onPress={() => void deleteDrawing(row.id)}
                  />
                </View>
              ))}
              {drawRows().length === 0 ? (
                <Text class="text-xs text-muted-foreground">暂无画线。先到 K 线页加载该合约并添加画线。</Text>
              ) : null}
            </View>

            <View class="gap-1 rounded border border-border p-2">
              <Text class="text-sm text-foreground">价格预警列表</Text>
              <Text class="text-xs text-muted-foreground">本应用 SQLite 价格预警；收到 8206 实时最新价后判断是否触发（大于等于或小于等于）。</Text>
              <View class="flex-row flex-wrap items-center gap-2">
                <Input value={warnSymbol()} placeholder="合约，如 rb2701" accessibilityLabel="预警合约" onChange={warnSymbol.set} />
                <Button label=">=" size="sm" variant="ghost" selected={warnCompare() === ">="} onPress={() => warnCompare.set(">=")} />
                <Button label="<=" size="sm" variant="ghost" selected={warnCompare() === "<="} onPress={() => warnCompare.set("<=")} />
                <Input value={warnPrice()} placeholder="预警价" accessibilityLabel="预警价" onChange={warnPrice.set} />
                <Button
                  label="添加预警"
                  size="sm"
                  onPress={() => {
                    const price = Number(warnPrice());
                    if (!warnSymbol().trim() || !warnPrice().trim() || !Number.isFinite(price) || price <= 0) {
                      setToolsNote("请输入合约代码与正数预警价。");
                      return;
                    }
                    void addLocalPriceWarning(warnSymbol(), warnCompare(), price);
                  }}
                />
                <Button label="刷新预警" size="sm" variant="ghost" onPress={() => void refreshPriceWarnings()} />
              </View>
              {localPriceWarningRows().map((row) => (
                <View class="flex-row items-center gap-2">
                  <Text class="flex-1 text-xs text-foreground">{`${row.symbol} ${row.compare} ${row.triggerPrice} · ${row.status}`}</Text>
                  <Button label="删除" size="sm" variant="ghost" onPress={() => void removeLocalPriceWarning(row.id)} />
                </View>
              ))}
              {localPriceWarningRows().length === 0 ? (
                <Text class="text-xs text-muted-foreground">暂无本地价格预警。</Text>
              ) : null}
            </View>

            <View class="gap-1 rounded border border-border p-2">
              <Text class="text-sm text-foreground">日志管理</Text>
              <Text class="text-xs text-muted-foreground">{logNote()}</Text>
              <View class="flex-row flex-wrap gap-2">
                <Button label="刷新日志" size="sm" onPress={refreshLogs} />
                <Button
                  label="清除日志"
                  size="sm"
                  onPress={() => {
                    try {
                      Core.clearLogs();
                      logRows.set([]);
                      logNote.set("已清除内存日志。");
                    } catch (error) {
                      logNote.set(String(error));
                    }
                  }}
                />
              </View>
              {logRows().slice(-30).map((line) => (
                <Text class="text-xs text-muted-foreground">{line}</Text>
              ))}
              {logRows().length === 0 ? <Text class="text-xs text-muted-foreground">暂无日志，点击“刷新日志”。</Text> : null}
            </View>

            <View class="gap-1 rounded border border-border p-2">
              <Text class="text-sm text-foreground">关于</Text>
              <View class="flex-row flex-wrap gap-2">
                <Button label="显示版本信息" size="sm" onPress={showAbout} />
              </View>
              {aboutRows().map((line) => (
                <Text class="text-xs text-muted-foreground">{line}</Text>
              ))}
            </View>

            <Text class="text-xs text-muted-foreground">
              市场雷达、批量预警、软件清理、截图、锁屏和更新交易所码表等功能可从系统工具中打开。
            </Text>
          </View>
        ) : null}

        {toolTab() === "个性化" ? (
          <View class="gap-2">
            <Text class="text-sm text-foreground">个性化设置</Text>
            <Text class="text-xs text-muted-foreground">
              当前个性化包含：停靠布局（v1）、自选 SQLite、画线 SQLite、条件单草稿、主题 theme.json。页面的新建/打开/另存/起始页/页面管理待后续与 App 壳层联动。
            </Text>
            <View class="flex-row flex-wrap gap-2">
              <Button label="恢复默认布局" size="sm" onPress={() => setToolsNote("请点右上角 ↺ 或菜单“窗口 → 恢复默认布局”。")} />
              <Button label="打开公式管理器" size="sm" onPress={() => setWorkspace("formula")} />
            </View>
            <Text class="text-xs text-muted-foreground">{toolsStatus()}</Text>
          </View>
        ) : null}

        {toolTab() === "帮助" ? (
          <View class="gap-2">
            <Text class="text-sm text-foreground">快捷键</Text>
            {shortcutRows.map(([key, action]) => (
              <View class="flex-row gap-2">
                <Text class="w-44 text-xs text-sidebar-foreground">{key}</Text>
                <Text class="text-xs text-foreground">{action}</Text>
              </View>
            ))}
            <Text class="text-sm text-foreground">关于</Text>
            <View class="flex-row flex-wrap gap-2">
              <Button label="显示版本信息" size="sm" onPress={showAbout} />
            </View>
            {aboutRows().map((line) => (
              <Text class="text-xs text-muted-foreground">{line}</Text>
            ))}
          </View>
        ) : null}

        {toolTab() === "数据与导入导出" ? (
          <View class="gap-2">
            <View class="flex-row flex-wrap gap-2">
              <Button
                label="导出自选"
                size="sm"
                onPress={() => {
                  void (async () => {
                    try {
                      const text = await Core.exportWatchlistJson();
                      const path = await pickSavePath({
                        fileName: "quantfalcon-watchlist.json",
                        filters: [{ name: "JSON", extensions: ["json"] }],
                        title: "导出自选",
                      });
                      if (!path) {
                        setToolsNote("已取消导出。");
                        return;
                      }
                      await writeFile(path, text);
                      setToolsNote(`自选已导出到 ${path}。文件不含价格。`);
                    } catch (error) {
                      setToolsNote(String(error));
                    }
                  })();
                }}
              />
              <Button
                label="导入自选"
                size="sm"
                onPress={() => {
                  void (async () => {
                    try {
                      const picked = await Picker.pickFiles({
                        filters: [{ name: "JSON", extensions: ["json"] }],
                      });
                      const file = picked[0]?.file;
                      if (!file) {
                        setToolsNote("已取消导入。");
                        return;
                      }
                      await importWatchlistText(await file.text());
                    } catch (error) {
                      setToolsNote(String(error));
                    }
                  })();
                }}
              />
            </View>
            <Text class="text-sm text-muted-foreground">
              {`模拟交易默认 ${Core.paperTradingDefault() ? "开启" : "关闭"}。行情 ${Core.status().quoteState}。存储 ${Core.status().storage}。`}
            </Text>
          </View>
        ) : null}

        {toolTab() === "条件单" ? (
          <View class="gap-2">
            <Text class="text-sm text-foreground">本地条件单草稿</Text>
            <Text class="text-xs text-muted-foreground">草稿使用自选第一项。触发检查在行情接入前保持关闭。</Text>
            <View class="flex-row flex-wrap items-center gap-2">
              <Button label="买" size="sm" variant="ghost" selected={conditionSideDraft() === "买"} onPress={() => setConditionSide("买")} />
              <Button label="卖" size="sm" variant="ghost" selected={conditionSideDraft() === "卖"} onPress={() => setConditionSide("卖")} />
              <Button label="大于等于" size="sm" variant="ghost" selected={conditionCompareDraft() === ">="} onPress={() => setConditionCompare(">=")} />
              <Button label="小于等于" size="sm" variant="ghost" selected={conditionCompareDraft() === "<="} onPress={() => setConditionCompare("<=")} />
            </View>
            <View class="flex-row items-center gap-2">
              <Input value={conditionPriceDraft()} placeholder="触发价" accessibilityLabel="条件单触发价" onChange={setConditionPrice} />
              <Input value={conditionQtyDraft()} placeholder="数量" accessibilityLabel="条件单数量" onChange={setConditionQty} />
            </View>
            <View class="flex-row flex-wrap gap-2">
              <Button label="保存条件单草稿" size="sm" onPress={() => void addLocalCondition()} />
              <Button label="检查触发" size="sm" variant="secondary" onPress={checkLocalConditions} />
              <Button label="刷新草稿" size="sm" variant="ghost" onPress={() => void refreshConditions()} />
            </View>
            {localConditionRows().map((row) => (
              <View class="flex-row items-center gap-2">
                <Text class="flex-1 text-sm text-foreground">
                  {`${row.symbol} ${row.side} ${row.compare} ${row.triggerPrice} × ${row.quantity} · ${row.status}`}
                </Text>
                <Button label="删除" size="sm" variant="ghost" onPress={() => void removeLocalCondition(row.id)} />
              </View>
            ))}
          </View>
        ) : null}

        {toolTab() === "结算单" ? (
          <View class="gap-2">
            <View class="flex-row flex-wrap gap-2">
              <Button
                label="查看结算单文件"
                size="sm"
                variant="secondary"
                onPress={() => {
                  void (async () => {
                    try {
                      const picked = await Picker.pickFiles({});
                      const file = picked[0];
                      if (!file) {
                        setToolsNote("已取消选择结算单。");
                        return;
                      }
                      if (!file.file) {
                        setToolsNote(Core.inspectSettlementFile(file.name, file.size));
                        return;
                      }
                      const bytes = new Uint8Array(await file.file.arrayBuffer());
                      await parseSettlementBytes(file.name, bytes);
                    } catch (error) {
                      setToolsNote(String(error));
                    }
                  })();
                }}
              />
            </View>
            <Text class="text-sm text-muted-foreground">{settlementSummary()}</Text>
          </View>
        ) : null}

        {toolTab() === "资讯分类" ? (
          <View class="gap-2">
            <View class="flex-row flex-wrap items-center gap-2">
              <Button label="读取本地资讯分类" size="sm" variant="secondary" onPress={() => void loadNewsClasses()} />
              <Button
                label="打开资讯链"
                size="sm"
                variant="primary"
                onPress={() => {
                  klineChartPage.set("资讯链");
                  setWorkspace("kline");
                }}
              />
            </View>
            <Text class="text-xs text-muted-foreground">
              本地分类来自 newsclass.ini；标题与正文由 8213 资讯服务器提供，“资讯链”页会自动连接并跟随当前合约。
            </Text>
            {newsClasses().slice(0, 40).map((row) => (
              <Text class="text-xs text-muted-foreground">{row}</Text>
            ))}
            {newsClasses().length > 40 ? (
              <Text class="text-xs text-muted-foreground">{`其余 ${newsClasses().length - 40} 项已载入。`}</Text>
            ) : null}
          </View>
        ) : null}
      </View>
    </Scroll>
  );
}
