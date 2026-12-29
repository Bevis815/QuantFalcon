// SPDX-License-Identifier: GPL-3.0-only
import { computed, signal, type ScrollRef } from "nsh";
import {
  Core,
  type AgentConfigDto,
  type AgentSessionDto,
  type AgentStatusDto,
} from "quantfalcon-native";
import { contextPrompt } from "./FloatingMarketContext";

export type ChatMessage = { id: string; role: "user" | "assistant"; text: string; error?: string };

export const QUICK_PROMPTS = [
  "介绍一下 QuantFalcon。",
  "什么是 MACD？",
  "帮我设计一个量化交易策略。",
  "帮我编写一个 Pine Script 指标。",
];

export const status = signal<AgentStatusDto | null>(null);
export const config = signal<AgentConfigDto | null>(null);
export const sessions = signal<AgentSessionDto[]>([]);
export const currentId = signal("");
export const messages = signal<Record<string, ChatMessage[]>>({});
export const draft = signal("");
export const busy = signal<Record<string, boolean>>({});
export const error = signal("");
export const notice = signal("");
export const settingsOpen = signal(false);
export const historyOpen = signal(false);
export const testing = signal(false);
export const formProvider = signal("openai");
export const formKey = signal("");
export const formBase = signal("");
export const formModel = signal("gpt-6.2-sol");
export const formTemp = signal("0.3");
export const formTokens = signal("2048");
export const ready = signal(false);
export const lastPrompt = signal("");

let pollTimer: number | undefined;
let seq = 0;
let chatScroll: ScrollRef | undefined;
let booted = false;

export function bindChatScroll(node: ScrollRef | undefined) {
  chatScroll = node;
}

function scrollChatToEnd() {
  setTimeout(() => chatScroll?.scrollToEnd({ animated: false }), 30);
}

export const currentMessages = computed(() => messages()[currentId()] ?? []);
export const generating = computed(() => !!busy()[currentId()]);
export const stateLabel = computed(() => {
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

export function errorText(err: unknown) {
  return String(err).replace(/^Error:\s*/, "");
}

export function formatTemp(value: number) {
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

export async function bootChat() {
  if (booted && status()?.initialized) {
    if (!ready()) ready.set(true);
    return;
  }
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
    booted = true;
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

export async function newSession() {
  try {
    const created = await Core.createSession("新会话");
    currentId.set(created.id);
    setSessionMessages(created.id, []);
    await refreshSessions();
    error.set("");
    historyOpen.set(false);
  } catch (err) {
    error.set(errorText(err));
  }
}

export async function openSession(id: string) {
  try {
    await Core.selectSession(id);
    currentId.set(id);
    if (!(messages()[id]?.length)) await loadHistory(id);
    await refreshStatus();
    historyOpen.set(false);
  } catch (err) {
    error.set(errorText(err));
  }
}

export async function removeSession(id: string) {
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
  pollTimer = setInterval(() => void drainEvents(), 60) as unknown as number;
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
  if (!Object.values(busy()).some(Boolean)) await refreshSessions();
  stopPollingIfIdle();
}

export async function send(text = draft()) {
  const prompt = text.trim();
  if (!prompt || generating()) return;
  error.set("");
  notice.set("");
  lastPrompt.set(prompt);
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
    const payload = contextPrompt(prompt);
    pushMessage(sessionId, { id: `${sessionId}-u-${++seq}`, role: "user", text: prompt });
    pushMessage(sessionId, { id: `${sessionId}-a-${++seq}`, role: "assistant", text: "" });
    scrollChatToEnd();
    draft.set("");
    busy.set({ ...busy(), [sessionId]: true });
    startPolling();
    await Core.streamMessage(sessionId, payload);
  } catch (err) {
    error.set(errorText(err));
    const sessionId = currentId();
    if (sessionId) busy.set({ ...busy(), [sessionId]: false });
    stopPollingIfIdle();
  }
}

export async function retryLast() {
  const prompt = lastPrompt();
  if (!prompt) return;
  await send(prompt);
}

export async function stop() {
  const sessionId = currentId();
  if (!sessionId) return;
  try {
    const stopped = await Core.cancelGeneration(sessionId);
    if (stopped) error.set("已停止生成。");
  } catch (err) {
    error.set(errorText(err));
  }
}

export function openSettings() {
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

export async function saveSettings() {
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

export async function testConnection() {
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

export function stopChatPolling() {
  if (pollTimer != null) {
    clearInterval(pollTimer);
    pollTimer = undefined;
  }
}
