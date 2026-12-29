// SPDX-License-Identifier: GPL-3.0-only
import { effect, Image, signal, View } from "nsh";
import { Core } from "quantfalcon-native";
import background from "../assets/brand/quantfalcon-startup.jpg";
import { Text } from "../ui/localized";
import { tr } from "../i18n";

type Session = { id: string; label: string; state: string };

const INITIAL: Session[] = [
  { id: "quote", label: "实时行情", state: "pending" },
  { id: "history", label: "历史行情", state: "pending" },
  { id: "option", label: "期权行情", state: "pending" },
  { id: "tas", label: "TAS 数据", state: "pending" },
  { id: "news", label: "资讯服务", state: "pending" },
];

const MIN_DISPLAY_MS = 900;
const TIMEOUT_MS = 15000;

function stillConnecting(state: string): boolean {
  return state === "pending" || state === "rejected";
}

function stateLabel(state: string): string {
  switch (state) {
    case "authenticated": return "已登录";
    case "failed": return "登录失败";
    case "rejected": return "连接中";
    case "skipped": return "未启用";
    case "timeout": return "连接超时";
    default: return "登录中";
  }
}

function stateColor(state: string): string {
  if (state === "authenticated") return "#16803c";
  if (state === "failed" || state === "timeout") return "#c2410c";
  if (state === "skipped") return "#6b7280";
  return "#2878a8";
}

function StartupAction(props: { label: string; onPress: () => void; primary?: boolean }) {
  return (
    <View
      accessibilityLabel={tr(props.label)}
      onPress={props.onPress}
      desktop={{ windowDrag: false }}
      class={`h-8 cursor-pointer items-center justify-center rounded-md border px-3 ${
        props.primary
          ? "border-[#2468b4] bg-[#2468b4] hover:bg-[#1d5799]"
          : "border-[#c9d5e2] bg-white hover:bg-[#f1f6fb]"
      }`}
    >
      <Text class={`text-[13px] ${props.primary ? "text-white" : "text-[#334155]"}`}>{props.label}</Text>
    </View>
  );
}

export function StartupScreen(props: { onFinish: (warning?: string) => void }) {
  const sessions = signal<Session[]>(INITIAL);
  const phase = signal<"loading" | "success" | "partial">("loading");
  let startedAt = Date.now();
  let finished = false;

  const finish = () => {
    if (finished) return;
    finished = true;
    const missing = sessions().filter((s) => s.state !== "authenticated" && s.state !== "skipped");
    props.onFinish(
      missing.length
        ? `${tr("部分数据服务尚未登录")}：${missing.map((s) => tr(s.label)).join("、")}`
        : undefined,
    );
  };

  const begin = () => {
    startedAt = Date.now();
    phase.set("loading");
    try {
      Core.startupLogin();
    } catch {
      sessions.set(INITIAL.map((s) => ({ ...s, state: "failed" })));
      phase.set("partial");
    }
  };

  effect(() => {
    begin();
    const timer = setInterval(() => {
      if (finished) return;
      try {
        const next: Session[] = Core.startupLoginStatus();
        const elapsed = Date.now() - startedAt;
        const timedOut = elapsed >= TIMEOUT_MS;
        const shown = timedOut
          ? next.map((s) => (stillConnecting(s.state) ? { ...s, state: "timeout" } : s))
          : next;
        sessions.set(shown);
        const pending = next.some((s) => stillConnecting(s.state));
        if (!pending && elapsed >= MIN_DISPLAY_MS) {
          if (next.every((s) => s.state === "authenticated" || s.state === "skipped")) {
            phase.set("success");
            finish();
          } else {
            phase.set("partial");
          }
        } else if (timedOut) {
          phase.set("partial");
        }
      } catch {
        sessions.set(sessions().map((s) => (stillConnecting(s.state) ? { ...s, state: "failed" } : s)));
        phase.set("partial");
      }
    }, 200);
    return () => clearInterval(timer);
  });

  const completed = () => sessions().filter((s) => !stillConnecting(s.state)).length;
  const authenticated = () => sessions().filter((s) => s.state === "authenticated").length;
  const message = () => {
    if (phase() === "success") {
      return sessions().every((s) => s.state === "skipped")
        ? "自动登录未启用，正在进入主界面…"
        : "全部数据服务登录成功，正在进入主界面…";
    }
    if (phase() === "partial") return "部分数据服务尚未登录，可重试或进入主界面。";
    return "正在登录服务器，请稍候…";
  };

  return (
    <View class="min-h-0 flex-1 border border-[#b8cce0] bg-white" accessibilityLabel="启动页面">
      <View class="relative min-h-0 flex-1 overflow-hidden bg-[#e8f3ff]" desktop={{ windowDrag: true }}>
        <Image
          src={background}
          fadeDuration={0}
          accessibilityLabel="QuantFalcon 启动背景"
          style={{ position: "absolute", top: 0, left: 0, width: "100%", height: "100%", objectFit: "contain" }}
        />
      </View>
      <View class="h-1 bg-[#e5eef7]">
        <View style={{ height: 4, width: `${(completed() / sessions().length) * 100}%`, backgroundColor: "#3488c5" }} />
      </View>
      <View class="h-[122px] shrink-0 justify-center gap-3 bg-white px-8">
        <View class="flex-row items-center justify-between gap-3">
          <Text class="text-[17px] text-[#2878a8]" accessibilityLabel="启动状态">{message()}</Text>
          <View class="flex-row items-center gap-2">
            {phase() === "partial" ? <StartupAction label="重试登录" onPress={begin} /> : null}
            <StartupAction label="进入主界面" primary={phase() === "partial"} onPress={finish} />
          </View>
        </View>
        <View class="flex-row items-center justify-between gap-2">
          {INITIAL.map((initial, index) => {
            const state = () => sessions()[index]?.state ?? "pending";
            return (
              <View class="flex-1 flex-row items-center justify-center gap-1 rounded-md bg-[#f5f8fb] px-2 py-2">
                <Text class="text-[13px] text-[#334155]">{initial.label}</Text>
                <Text style={{ fontSize: 13, color: stateColor(state()) }}>{stateLabel(state())}</Text>
              </View>
            );
          })}
        </View>
        <View class="flex-row items-center justify-between">
          <Text class="text-[11px] text-[#8a94a1]">QuantFalcon · 量隼</Text>
          <Text class="text-[11px] text-[#8a94a1]">{`${tr("已登录")} ${authenticated()}/${sessions().length}`}</Text>
        </View>
      </View>
    </View>
  );
}
