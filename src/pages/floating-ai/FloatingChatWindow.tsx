// SPDX-License-Identifier: GPL-3.0-only
import { Scroll, View } from "nsh";
import { Input } from "nsh/base";
import { Text } from "../../ui/localized";
import { FloatingAIHeader } from "./FloatingAIHeader";
import { FloatingChatInput } from "./FloatingChatInput";
import { FloatingChatMessages } from "./FloatingChatMessages";
import {
  config,
  currentId,
  error,
  formBase,
  formKey,
  formModel,
  formProvider,
  formTemp,
  formTokens,
  historyOpen,
  notice,
  openSession,
  removeSession,
  saveSettings,
  sessions,
  settingsOpen,
  testConnection,
  testing,
  busy,
} from "./chat-state";

export function FloatingChatWindow() {
  return (
    <View
      class="h-full w-full overflow-hidden border border-[#3B82F6] bg-[#101A2Bf2]"
      style={{
        boxShadow: "0 8px 24px #00000088",
      }}
      accessibilityLabel="QuantFalcon AI 对话窗口"
    >
      <FloatingAIHeader />
      {error() && !settingsOpen() ? (
        <View class="border-b border-[#7a3030] bg-[#2a1418] px-3 py-1">
          <Text raw class="text-[11px] text-[#ffb4b4]">{error()}</Text>
        </View>
      ) : null}
      {historyOpen() ? (
        <View class="absolute inset-x-0 bottom-0 top-[78px] z-20 bg-[#080C14f2]">
          <Text class="px-3 py-2 text-[12px] text-[#D6AD55]">会话历史</Text>
          <Scroll class="min-h-0 flex-1">
            <View>
              {sessions().map((row) => (
                <View
                  class={`flex-row items-center justify-between px-3 py-2 ${currentId() === row.id ? "bg-[#16345c]" : "hover:bg-[#17243A]"}`}
                  accessibilityLabel={`会话 ${row.title}`}
                  onPress={() => void openSession(row.id)}
                >
                  <View class="min-w-0 flex-1">
                    <Text raw class="truncate text-[12px] text-[#E5E7EB]">{row.title}</Text>
                    <Text raw class="text-[10px] text-[#94A3B8]">{row.ended ? "已结束" : busy()[row.id] ? "生成中" : "进行中"}</Text>
                  </View>
                  <Text
                    class="px-1 text-[12px] text-[#94A3B8] hover:text-[#D6AD55]"
                    accessibilityLabel={`删除会话 ${row.title}`}
                    onPress={() => void removeSession(row.id)}
                  >
                    ×
                  </Text>
                </View>
              ))}
            </View>
          </Scroll>
        </View>
      ) : null}
      <FloatingChatMessages />
      <FloatingChatInput />
      {settingsOpen() ? <SettingsPanel /> : null}
    </View>
  );
}

function Field(props: { label: string; value: string; onChange: (value: string) => void; masked?: boolean; placeholder?: string }) {
  return (
    <View class="gap-1">
      <Text class="text-[12px] text-[#D6AD55]">{props.label}</Text>
      <Input
        value={props.value}
        masked={props.masked ?? false}
        placeholder={props.placeholder}
        accessibilityLabel={props.label}
        onChange={({ value }) => props.onChange(value)}
        class="h-8 border border-[#2b4a73] bg-[#080C14] px-2 text-[12px] text-[#E5E7EB]"
      />
    </View>
  );
}

function SettingsPanel() {
  return (
    <View class="absolute inset-0 z-30 items-center justify-center bg-[#020814cc]">
      <View class="w-[92%] gap-2 border border-[#D6AD55] bg-[#101A2B] p-3" accessibilityLabel="QuantFalcon AI 设置">
        <Text class="text-[14px] font-bold text-[#D6AD55]">Provider 配置</Text>
        <View class="flex-row gap-2">
          {["openai", "deepseek"].map((name) => (
            <View
              class={`h-8 items-center justify-center border px-3 ${formProvider() === name ? "border-[#D6AD55] bg-[#16345c]" : "border-[#2b4a73] bg-[#080C14]"}`}
              accessibilityLabel={`Provider ${name}`}
              onPress={() => {
                formProvider.set(name);
                if (!formModel() || formModel() === "gpt-6.2-sol" || formModel() === "deepseek-flash") {
                  formModel.set(name === "deepseek" ? "deepseek-flash" : "gpt-6.2-sol");
                }
              }}
            >
              <Text raw class="text-[12px] text-[#E5E7EB]">{name}</Text>
            </View>
          ))}
        </View>
        <Field label="API Key" value={formKey()} masked placeholder={config()?.hasApiKey ? "已保存，留空则保持不变" : "不会写入日志"} onChange={formKey.set} />
        <Field label="Base URL" value={formBase()} placeholder="可留空使用官方默认地址" onChange={formBase.set} />
        <Field label="Model" value={formModel()} placeholder="可编辑模型名称" onChange={formModel.set} />
        <View class="flex-row gap-2">
          <View class="flex-1"><Field label="Temperature" value={formTemp()} onChange={formTemp.set} /></View>
          <View class="flex-1"><Field label="Max Tokens" value={formTokens()} onChange={formTokens.set} /></View>
        </View>
        {notice() ? <Text raw class="text-[12px] text-[#9ad7c2]">{notice()}</Text> : null}
        <View class="flex-row justify-end gap-2">
          <View class="h-8 items-center justify-center border border-[#2b4a73] px-3" accessibilityLabel="测试连接" onPress={() => void testConnection()}>
            <Text class="text-[12px] text-[#60A5FA]">{testing() ? "测试中…" : "测试连接"}</Text>
          </View>
          <View class="h-8 items-center justify-center border border-[#2b4a73] px-3" accessibilityLabel="关闭设置" onPress={() => settingsOpen.set(false)}>
            <Text class="text-[12px] text-[#E5E7EB]">关闭</Text>
          </View>
          <View class="h-8 items-center justify-center bg-[#1d4f91] px-3" accessibilityLabel="保存配置" onPress={() => void saveSettings()}>
            <Text class="text-[12px] text-[#f4f7fb]">保存</Text>
          </View>
        </View>
      </View>
    </View>
  );
}
