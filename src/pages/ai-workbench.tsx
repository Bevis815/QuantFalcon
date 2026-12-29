// SPDX-License-Identifier: GPL-3.0-only
import { computed, effect, Scroll, signal, View, type ScrollRef } from "nsh";
import { Input } from "nsh/base";
import {
  Core,
  type AgentConfigDto,
  type AgentSessionDto,
  type AgentStatusDto,
} from "quantfalcon-native";
import { Text } from "../ui/localized";
import { MarkdownBody } from "./ai-markdown";

type ChatMessage = { id: string; role: "user" | "assistant"; text: string; error?: string };

const QUICK_PROMPTS = [
  "介绍一下 QuantFalcon。",
  "什么是 MACD？",
  "帮我设计一个量化交易策略。",
  "帮我编写一个 Pine Script 指标。",
  "解释 Rust 的异步运行机制。",
];

const status = signal<AgentStatusDto | null>(null);
const config = signal<AgentConfigDto | null>(null);
const sessions = signal<AgentSessionDto[]>([]);
const currentId = signal("");
const messages = signal<Record<string, ChatMessage[]>>({});
const draft = signal("");
const busy = signal<Record<string, boolean>>({});
const error = signal("");
const notice = signal("");
const settingsOpen = signal(false);
const testing = signal(false);
const formProvider = signal("openai");
const formKey = signal("");
const formBase = signal("");
const formModel = signal("gpt-6.2-sol");
const formTemp = signal("0.3");
const formTokens = signal("2048");
const ready = signal(false);

let pollTimer: number | undefined;
let seq = 0;
let chatScroll: ScrollRef | undefined;

function scrollChatToEnd() {
  setTimeout(() => chatScroll?.scrollToEnd({ animated: false }), 30);
}

const currentMessages = computed(() => messages()[currentId()] ?? []);
const generating = computed(() => !!busy()[currentId()]);
const stateLabel = computed(() => {
  const value = status()?.state ?? "idle";
  if (value === "ready") return "就绪";
  if (value === "generating") return "生成中";
  if (value === "needs_config") return "待配置";
  if (value === "error") return "错误";
  return "未初始化";
});

function setSessionMessages(sessionId: string, rows: ChatMessage[]) {
  messages.set({ ...messages(), [sessionId]: rows });
}

function pushMessage(sessionId: string, row: ChatMessage) {
  setSessionMessages(sessionId, [...(messages()[sessionId] ?? []), row]);
}

function patchLastAssistant(sessionId: string, patch: (row: ChatMessage) => ChatMessage) {
  const rows = [...(messages()[sessionId] ?? [])];
  for (let i = rows.length - 1; i >= 0; i -= 1) {
    if (rows[i].role === "assistant") {
      rows[i] = patch(rows[i]);
      setSessionMessages(sessionId, rows);
      return;
    }
  }
}

function errorText(err: unknown) {
  return String(err).replace(/^Error:\s*/, "");
}

function formatTemp(value: number) {
  return String(Math.round(value * 100) / 100);
}

async function refreshStatus() {
  status.set(await Core.getAgentStatus());
}

async function refreshSessions() {
  sessions.set(await Core.listSessions());
}

async function loadHistory(sessionId: string) {
  if (!sessionId) return;
  const rows = await Core.sessionMessages(sessionId);
  setSessionMessages(
    sessionId,
    rows.map((row) => ({
      id: `${sessionId}-${++seq}`,
      role: row.role === "user" ? "user" : "assistant",
      text: row.text,
    })),
  );
}

async function boot() {
  try {
    error.set("");
    notice.set("");
    const next = await Core.initializeAgent();
    status.set(next);
    const cfg = await Core.getAgentConfig();
    config.set(cfg);
    formProvider.set(cfg.provider || "openai");
    formBase.set(cfg.baseUrl || "");
    formModel.set(cfg.model || (cfg.provider === "deepseek" ? "deepseek-flash" : "gpt-6.2-sol"));
    formTemp.set(formatTemp(cfg.temperature ?? 0.3));
    formTokens.set(String(cfg.maxTokens ?? 2048));
    if (next.lastError) error.set(next.lastError);
    await refreshSessions();
    if (!sessions().length) {
      const created = await Core.createSession("新会话");
      currentId.set(created.id);
      await refreshSessions();
    } else if (!currentId()) {
      currentId.set(next.currentSessionId || sessions()[0].id);
    }
    if (currentId()) await loadHistory(currentId());
    ready.set(true);
  } catch (err) {
    error.set(errorText(err));
    ready.set(true);
  }
}

async function ensureSession() {
  if (currentId()) return currentId();
  const created = await Core.createSession("新会话");
  currentId.set(created.id);
  await refreshSessions();
  return created.id;
}

async function newSession() {
  try {
    const created = await Core.createSession("新会话");
    currentId.set(created.id);
    setSessionMessages(created.id, []);
    await refreshSessions();
    error.set("");
  } catch (err) {
    error.set(errorText(err));
  }
}

async function openSession(id: string) {
  try {
    await Core.selectSession(id);
    currentId.set(id);
    if (!(messages()[id]?.length)) await loadHistory(id);
    await refreshStatus();
  } catch (err) {
    error.set(errorText(err));
  }
}

async function removeSession(id: string) {
  try {
    await Core.deleteSession(id);
    const next = { ...messages() };
    delete next[id];
    messages.set(next);
    const rest = (await Core.listSessions()).filter((row) => row.id !== id);
    sessions.set(rest);
    if (currentId() === id) {
      currentId.set(rest[0]?.id ?? "");
      if (currentId()) await loadHistory(currentId());
    }
  } catch (err) {
    error.set(errorText(err));
  }
}

function startPolling() {
  if (pollTimer != null) return;
  pollTimer = setInterval(() => void drainEvents(), 60);
}

function stopPollingIfIdle() {
  if (Object.values(busy()).some(Boolean)) return;
  if (pollTimer != null) {
    clearInterval(pollTimer);
    pollTimer = undefined;
  }
}

async function drainEvents() {
  const ids = Object.keys(busy()).filter((id) => busy()[id]);
  if (!ids.length) {
    stopPollingIfIdle();
    return;
  }
  for (const sessionId of ids) {
    try {
      const events = await Core.pollAgentEvents(sessionId);
      for (const event of events) {
        if (event.kind === "delta") {
          patchLastAssistant(sessionId, (row) => ({ ...row, text: row.text + event.text }));
          if (sessionId === currentId()) scrollChatToEnd();
        } else if (event.kind === "error") {
          error.set(event.text);
          patchLastAssistant(sessionId, (row) => ({ ...row, error: event.text, text: row.text || event.text }));
        } else if (event.kind === "complete") {
          busy.set({ ...busy(), [sessionId]: false });
          if (sessionId === currentId()) scrollChatToEnd();
        }
      }
    } catch (err) {
      error.set(errorText(err));
      busy.set({ ...busy(), [sessionId]: false });
    }
  }
  await refreshStatus();
  await refreshSessions();
  stopPollingIfIdle();
}

async function send(text = draft()) {
  const prompt = text.trim();
  if (!prompt || generating()) return;
  error.set("");
  notice.set("");
  try {
    if (!status()?.initialized) {
      const next = await Core.initializeAgent();
      status.set(next);
      if (!next.initialized) {
        error.set(next.lastError || "请先在设置中配置 API Key。");
        settingsOpen.set(true);
        return;
      }
    }
    const sessionId = await ensureSession();
    pushMessage(sessionId, { id: `${sessionId}-u-${++seq}`, role: "user", text: prompt });
    pushMessage(sessionId, { id: `${sessionId}-a-${++seq}`, role: "assistant", text: "" });
    scrollChatToEnd();
    draft.set("");
    busy.set({ ...busy(), [sessionId]: true });
    startPolling();
    await Core.streamMessage(sessionId, prompt);
  } catch (err) {
    error.set(errorText(err));
    const sessionId = currentId();
    if (sessionId) busy.set({ ...busy(), [sessionId]: false });
    stopPollingIfIdle();
  }
}

async function stop() {
  const sessionId = currentId();
  if (!sessionId) return;
  try {
    const stopped = await Core.cancelGeneration(sessionId);
    if (stopped) error.set("已停止生成。");
  } catch (err) {
    error.set(errorText(err));
  }
}

function openSettings() {
  const cfg = config();
  formProvider.set(cfg?.provider || "openai");
  formBase.set(cfg?.baseUrl || "");
  formModel.set(cfg?.model || "gpt-6.2-sol");
  formTemp.set(formatTemp(cfg?.temperature ?? 0.3));
  formTokens.set(String(cfg?.maxTokens ?? 2048));
  formKey.set("");
  settingsOpen.set(true);
  notice.set("");
}

async function saveSettings() {
  try {
    const saved = await Core.updateAgentConfig(
      formProvider(),
      formKey(),
      formBase(),
      formModel(),
      Number(formTemp()) || 0.3,
      Number(formTokens()) || 2048,
    );
    config.set(saved);
    formKey.set("");
    const next = await Core.initializeAgent();
    status.set(next);
    notice.set(next.initialized ? "配置已保存，Agent 已就绪。" : next.lastError);
    error.set(next.initialized ? "" : next.lastError);
    if (next.initialized) settingsOpen.set(false);
  } catch (err) {
    error.set(errorText(err));
    notice.set(errorText(err));
  }
}

async function testConnection() {
  testing.set(true);
  notice.set("正在连接真实模型服务…");
  try {
    if (formKey().trim() || formProvider() !== (config()?.provider ?? "") || formBase() !== (config()?.baseUrl ?? "") || formModel() !== (config()?.model ?? "")) {
      await saveSettings();
    }
    const result = await Core.testProviderConnection();
    notice.set(result);
    error.set("");
  } catch (err) {
    notice.set(errorText(err));
    error.set(errorText(err));
  } finally {
    testing.set(false);
  }
}

function Field(props: { label: string; value: string; onChange: (value: string) => void; masked?: boolean; placeholder?: string }) {
  return (
    <View class="gap-1">
      <Text class="text-[12px] text-[#c9a45c]">{props.label}</Text>
      <Input
        value={props.value}
        masked={props.masked ?? false}
        placeholder={props.placeholder}
        accessibilityLabel={props.label}
        onChange={({ value }) => props.onChange(value)}
        class="h-8 border border-[#2b4a73] bg-[#071526] px-2 text-[12px] text-[#e8eef8]"
      />
    </View>
  );
}

function SettingsDialog() {
  if (!settingsOpen()) return null;
  return (
    <View class="absolute inset-0 items-center justify-center bg-[#020814cc]">
      <View class="w-[460px] gap-3 border border-[#c9a45c] bg-[#0b1a33] p-4" accessibilityLabel="QuantFalcon AI 设置">
        <Text class="text-[16px] font-bold text-[#f0d48a]">Provider 配置</Text>
        <View class="flex-row gap-2">
          {["openai", "deepseek"].map((name) => (
            <View
              class={`h-8 items-center justify-center border px-3 ${formProvider() === name ? "border-[#c9a45c] bg-[#16345c]" : "border-[#2b4a73] bg-[#071526]"}`}
              accessibilityLabel={`Provider ${name}`}
              onPress={() => {
                formProvider.set(name);
                if (!formModel() || formModel() === "gpt-6.2-sol" || formModel() === "deepseek-flash") {
                  formModel.set(name === "deepseek" ? "deepseek-flash" : "gpt-6.2-sol");
                }
              }}
            >
              <Text raw class="text-[12px] text-[#e8eef8]">{name}</Text>
            </View>
          ))}
        </View>
        <Field label="API Key" value={formKey()} masked placeholder={config()?.hasApiKey ? "已保存，留空则保持不变" : "不会写入日志"} onChange={formKey.set} />
        <Field label="Base URL" value={formBase()} placeholder="可留空使用官方默认地址" onChange={formBase.set} />
        <Field label="Model" value={formModel()} placeholder="可编辑模型名称" onChange={formModel.set} />
        <View class="flex-row gap-3">
          <View class="flex-1"><Field label="Temperature" value={formTemp()} onChange={formTemp.set} /></View>
          <View class="flex-1"><Field label="Max Tokens" value={formTokens()} onChange={formTokens.set} /></View>
        </View>
        {notice() ? <Text raw class="text-[12px] text-[#9ad7c2]">{notice()}</Text> : null}
        <View class="flex-row justify-end gap-2">
          <View class="h-8 items-center justify-center border border-[#2b4a73] px-3" accessibilityLabel="测试连接" onPress={() => void testConnection()}>
            <Text class="text-[12px] text-[#7eb6ff]">{testing() ? "测试中…" : "测试连接"}</Text>
          </View>
          <View class="h-8 items-center justify-center border border-[#2b4a73] px-3" accessibilityLabel="关闭设置" onPress={() => settingsOpen.set(false)}>
            <Text class="text-[12px] text-[#d7e3f4]">关闭</Text>
          </View>
          <View class="h-8 items-center justify-center bg-[#1d4f91] px-3" accessibilityLabel="保存配置" onPress={() => void saveSettings()}>
            <Text class="text-[12px] text-[#f4f7fb]">保存</Text>
          </View>
        </View>
      </View>
    </View>
  );
}

export function AiWorkbench() {
  effect(() => {
    void boot();
    return () => {
      if (pollTimer != null) clearInterval(pollTimer);
    };
  });

  return (
    <View class="relative min-h-0 min-w-0 flex-1 bg-[#07111f]" accessibilityLabel="QuantFalcon AI">
      <View class="h-12 shrink-0 flex-row items-center justify-between border-b border-[#1d3358] bg-[#0b1a33] px-4">
        <View>
          <Text class="text-[16px] font-bold text-[#f0d48a]">QuantFalcon AI</Text>
          <Text raw class="text-[11px] text-[#8ea0b8]">{`${status()?.agentName ?? "QuantFalcon AI"} · ${stateLabel()}`}</Text>
        </View>
        <View class="flex-row items-center gap-3">
          <Text raw class="text-[12px] text-[#7eb6ff]">{status()?.model || config()?.model || "未选择模型"}</Text>
          <View class="h-8 items-center justify-center border border-[#2b4a73] px-3" accessibilityLabel="新建会话" onPress={() => void newSession()}>
            <Text class="text-[12px] text-[#e8eef8]">新建会话</Text>
          </View>
          <View class="h-8 items-center justify-center border border-[#c9a45c] px-3" accessibilityLabel="打开设置" onPress={openSettings}>
            <Text class="text-[12px] text-[#f0d48a]">设置</Text>
          </View>
        </View>
      </View>
      {error() ? (
        <View class="border-b border-[#7a3030] bg-[#2a1418] px-4 py-2">
          <Text raw class="text-[12px] text-[#ffb4b4]">{error()}</Text>
        </View>
      ) : null}
      <View class="min-h-0 flex-1 flex-row">
        <View class="w-[220px] shrink-0 border-r border-[#1d3358] bg-[#0b1a33]">
          <Text class="px-3 py-2 text-[12px] text-[#c9a45c]">会话列表</Text>
          <Scroll class="min-h-0 flex-1">
            <View>
              {sessions().map((row) => (
                <View
                  class={`flex-row items-center justify-between px-3 py-2 ${currentId() === row.id ? "bg-[#16345c]" : "hover:bg-[#122744]"}`}
                  accessibilityLabel={`会话 ${row.title}`}
                  onPress={() => void openSession(row.id)}
                >
                  <View class="min-w-0 flex-1">
                    <Text raw class="truncate text-[12px] text-[#e8eef8]">{row.title}</Text>
                    <Text raw class="text-[10px] text-[#8ea0b8]">{row.ended ? "已结束" : busy()[row.id] ? "生成中" : "进行中"}</Text>
                  </View>
                  <Text class="px-1 text-[12px] text-[#8ea0b8] hover:text-[#f0d48a]" accessibilityLabel={`删除会话 ${row.title}`} onPress={() => void removeSession(row.id)}>
                    ×
                  </Text>
                </View>
              ))}
            </View>
          </Scroll>
        </View>
        <View class="min-h-0 min-w-0 flex-1">
          <Scroll class="min-h-0 flex-1 px-5 py-4" ref={(node) => { chatScroll = node; }}>
            {!ready() ? (
              <Text class="text-[13px] text-[#8ea0b8]">正在初始化 QuantFalcon AI…</Text>
            ) : currentMessages().length === 0 ? (
              <View class="gap-4 py-8">
                <Text class="text-[28px] font-bold text-[#f0d48a]">QuantFalcon AI</Text>
                <Text class="text-[16px] text-[#e8eef8]">你的智能量化研究助手。</Text>
                <Text class="text-[13px] text-[#8ea0b8]">从行情理解到策略研究，让量化研究更智能。</Text>
                <View class="gap-2">
                  {QUICK_PROMPTS.map((prompt) => (
                    <View
                      class="border border-[#2b4a73] bg-[#0b1a33] px-3 py-2 hover:border-[#c9a45c]"
                      accessibilityLabel={prompt}
                      onPress={() => void send(prompt)}
                    >
                      <Text class="text-[13px] text-[#d7e3f4]">{prompt}</Text>
                    </View>
                  ))}
                </View>
              </View>
            ) : (
              <View class="gap-3">
                {currentMessages().map((row) => (
                  <View class={`max-w-[860px] ${row.role === "user" ? "self-end bg-[#16345c]" : "self-start bg-[#0b1a33]"} border border-[#1d3358] px-3 py-2`}>
                    <Text class="mb-1 text-[11px] text-[#c9a45c]">{row.role === "user" ? "我" : "QuantFalcon AI"}</Text>
                    {row.role === "assistant" ? <MarkdownBody text={row.text || (row.error ? row.error : generating() ? "…" : "")} /> : <Text raw class="text-[13px] text-[#e8eef8]">{row.text}</Text>}
                  </View>
                ))}
              </View>
            )}
          </Scroll>
          <View class="shrink-0 gap-2 border-t border-[#1d3358] bg-[#0b1a33] px-4 py-3">
            <Input
              multiline
              value={draft()}
              placeholder="输入问题，Enter 发送由发送按钮完成"
              accessibilityLabel="AI 输入框"
              onChange={({ value }) => draft.set(value)}
              class="min-h-[72px] border border-[#2b4a73] bg-[#071526] px-2 py-2 text-[13px] text-[#e8eef8]"
            />
            <View class="flex-row justify-end gap-2">
              <View
                class={`h-8 items-center justify-center border px-3 ${generating() ? "border-[#c9a45c]" : "border-[#2b4a73]"}`}
                accessibilityLabel="停止生成"
                onPress={() => void stop()}
              >
                <Text class="text-[12px] text-[#f0d48a]">停止生成</Text>
              </View>
              <View
                class={`h-8 items-center justify-center px-4 ${generating() ? "bg-[#243656]" : "bg-[#1d4f91]"}`}
                accessibilityLabel="发送"
                onPress={() => void send()}
              >
                <Text class="text-[12px] text-[#f4f7fb]">发送</Text>
              </View>
            </View>
          </View>
        </View>
      </View>
      {settingsOpen() ? <SettingsDialog /> : null}
    </View>
  );
}
