// SPDX-License-Identifier: GPL-3.0-only
import { Scroll, signal, View } from "nsh";
import { Text } from "../ui/localized";
import { Core, type QuantFalconMarketOutputDto, type QuantFalconMarketStatusDto } from "quantfalcon-native";
import { Button } from "../ui/button";
import { Input } from "../ui/input";

const status = signal<QuantFalconMarketStatusDto>(Core.quantfalconMarketStatus());
const outputs = signal<QuantFalconMarketOutputDto[]>(Core.quantfalconMarketOutputs());
const source = signal("QuantFalcon行情");
const account = signal(Core.quantfalconMarketSavedAccount());
const password = signal("");
const symbol = signal("");
const credentialNote = signal("仅保存到本应用专用的 Windows 凭据管理器条目。");

function refresh(next: QuantFalconMarketStatusDto) {
  status.set(next);
  outputs.set(Core.quantfalconMarketOutputs());
}

function authenticate() {
  const entered = password();
  password.set("");
  refresh(Core.quantfalconMarketAuthenticate(account(), entered));
}

function saveCredentials() {
  const entered = password();
  password.set("");
  credentialNote.set(Core.quantfalconMarketSaveCredentials(account(), entered));
}

function Field(props: { label: string; value: string }) {
  return (
    <View class="flex-row gap-2">
      <Text class="text-xs text-muted-foreground">{props.label}</Text>
      <Text class="text-xs text-foreground">{props.value}</Text>
    </View>
  );
}

export function QuantFalconMarketPanel(props: { onClose: () => void }) {
  const current = () => status();
  const snapshots = () => outputs().filter((row) => row.kind === "Snapshot");
  const bars = () => outputs().filter((row) => row.kind === "Bar");
  const depth = () => outputs().flatMap((row) => row.levels.map((level) => ({
    ...level,
    symbol: row.symbol,
    source: row.source,
  })));

  return (
    <Scroll class="min-h-0 flex-1 bg-background">
      <View class="gap-3 p-4">
        <View class="flex-row items-center gap-2">
          <Text class="flex-1 text-sm text-foreground">行情接入</Text>
          <Button label="返回行情列表" size="sm" onPress={props.onClose} />
        </View>

        <View class="flex-row items-center gap-2">
          <Text class="text-xs text-muted-foreground">行情源选择</Text>
          <Button
            label="本地数据"
            size="sm"
            selected={source() === "本地数据"}
            onPress={() => source.set("本地数据")}
          />
          <Button
            label="QuantFalcon行情"
            size="sm"
            selected={source() === "QuantFalcon行情"}
            onPress={() => source.set("QuantFalcon行情")}
          />
        </View>

        {source() === "本地数据" ? (
          <View class="gap-1">
          <Text class="text-xs text-muted-foreground">
            已选择本地数据。请返回行情列表或打开 K 线工作台读取已有本地历史；本地历史不代表实时行情。
          </Text>
          <Text class="text-xs text-muted-foreground">
            {(() => {
              const dto = Core.marketQueryHistoricalStatus();
              try {
                const payload = JSON.parse(dto.payloadJson || "{}");
                return `HistoricalProvider ${payload.state ?? "—"} · 数据集 ${payload.dataset_state ?? "—"} · 历史数据通过统一查询接口读取`;
              } catch {
                return "HistoricalProvider 状态读取失败";
              }
            })()}
          </Text>
          </View>
        ) : (
          <View class="gap-3">
            <Text class="text-xs text-muted-foreground">
              QuantFalcon行情登录仅用于行情：可读取本机QuantFalcon已保存的登录状态自动登录，也可手动输入账号密码，直连 {""}8206 行情节点。不包含交易；凭据只在登录时读入内存，不写入日志。
            </Text>
            <View class="flex-row items-center gap-2">
              <Text class="w-16 text-xs text-foreground">行情账号</Text>
              <Input
                value={account()}
                placeholder="输入行情账号"
                accessibilityLabel="QuantFalcon行情账号"
                onChange={(value) => account.set(value)}
              />
              <Text class="w-12 text-xs text-foreground">密码</Text>
              <Input
                value={password()}
                placeholder="输入行情密码"
                accessibilityLabel="QuantFalcon行情密码"
                masked
                onChange={(value) => password.set(value)}
              />
            </View>
            <View class="flex-row flex-wrap gap-2">
              <Button label="连接" size="sm" onPress={() => refresh(Core.quantfalconMarketConnect())} />
              <Button label="本地自动登录" size="sm" variant="primary" onPress={() => {
                password.set("");
                refresh(Core.quantfalconMarketAuthenticateQuantfalconSaved());
              }} />
              <Button label="登录行情" size="sm" onPress={authenticate} />
              <Button label="使用已保存凭据" size="sm" onPress={() => {
                password.set("");
                refresh(Core.quantfalconMarketAuthenticateSaved());
              }} />
              <Button label="断开" size="sm" onPress={() => refresh(Core.quantfalconMarketDisconnect())} />
              <Button label="重连" size="sm" onPress={() => refresh(Core.quantfalconMarketReconnect())} />
              <Button label="刷新状态" size="sm" onPress={() => refresh(Core.quantfalconMarketStatus())} />
            </View>
            <View class="flex-row flex-wrap items-center gap-2">
              <Button label="保存凭据" size="sm" onPress={saveCredentials} />
              <Button label="删除已保存凭据" size="sm" onPress={() => {
                credentialNote.set(Core.quantfalconMarketDeleteCredentials());
              }} />
              <Text class="text-xs text-muted-foreground">{credentialNote()}</Text>
            </View>

            <View class="gap-1 rounded border border-border p-2">
              <Field label="状态机" value={current().state} />
              <Field label="连接状态" value={current().connectionState} />
              <Field label="认证状态" value={current().authenticationState} />
              <Field label="本地登录状态" value={Core.quantfalconMarketAutologinState()} />
              <Field label="数据来源" value={current().source} />
              <Field label="真实QuantFalcon行情" value={current().realMarketConnected ? "已连接" : "未接入"} />
              <Field label="网络延迟" value={current().latency} />
              <Field label="最近帧" value={current().lastFrame || "无"} />
              <Field label="错误信息" value={current().error || "无"} />
            </View>

            <View class="flex-row items-center gap-2">
              <Text class="text-xs text-foreground">合约订阅</Text>
              <Input
                value={symbol()}
                placeholder="例如 rb2701"
                accessibilityLabel="行情订阅合约"
                onChange={(value) => symbol.set(value)}
              />
              <Button label="订阅" size="sm" onPress={() => refresh(Core.quantfalconMarketSubscribe(symbol()))} />
              <Button label="取消订阅" size="sm" onPress={() => refresh(Core.quantfalconMarketUnsubscribe(symbol()))} />
            </View>
            <Text class="text-xs text-muted-foreground">
              {current().subscriptions.length ? current().subscriptions.join("；") : "暂无订阅"}
            </Text>

            <Text class="text-sm text-foreground">最新价 · Snapshot</Text>
            {snapshots().length === 0 ? (
              <Text class="text-xs text-muted-foreground">暂无快照，最新价：—</Text>
            ) : snapshots().map((row) => (
              <Text class="text-xs text-foreground">
                {`${row.exchange} ${row.symbol}　最新价 ${row.last}　来源 ${row.source}`}
              </Text>
            ))}

            <Text class="text-sm text-foreground">买卖盘口</Text>
            {depth().length === 0 ? (
              <Text class="text-xs text-muted-foreground">暂无盘口数据</Text>
            ) : (
              <View>
                <Text class="text-xs text-muted-foreground">合约　方向　档位　价格　数量　来源</Text>
                {depth().map((level) => (
                  <Text class="text-xs text-foreground">
                    {`${level.symbol}　${level.side}　${level.level}　${level.price}　${level.volume}　${level.source}`}
                  </Text>
                ))}
              </View>
            )}

            <Text class="text-sm text-foreground">逐笔成交 · Tick</Text>
            <Text class="text-xs text-muted-foreground">
              {outputs().filter((row) => row.kind === "Tick").length
                ? `${outputs().filter((row) => row.kind === "Tick").length} 条逐笔记录，来源见数据记录`
                : "暂无逐笔成交。快照不作为逐笔 Tick。"}
            </Text>

            <Text class="text-sm text-foreground">K线显示 · Bar</Text>
            {bars().length === 0 ? (
              <Text class="text-xs text-muted-foreground">此行情接入模块暂无 K 线数据</Text>
            ) : (
              <View>
                <Text class="text-xs text-muted-foreground">合约　周期　时间　开　高　低　收　量　来源</Text>
                {bars().map((row) => (
                  <Text class="text-xs text-foreground">
                    {`${row.symbol}　${row.period}　${row.time}　${row.open}　${row.high}　${row.low}　${row.close}　${row.volume}　${row.source} · ${row.detail}`}
                  </Text>
                ))}
              </View>
            )}
          </View>
        )}
      </View>
    </Scroll>
  );
}
