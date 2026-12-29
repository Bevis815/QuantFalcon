// SPDX-License-Identifier: GPL-3.0-only
import { View } from "nsh";
import { Input } from "nsh/base";
import { Text } from "../../ui/localized";
import { draft, generating, send, stop } from "./chat-state";
import { contextEnabled } from "./FloatingMarketContext";

export function FloatingChatInput() {
  return (
    <View class="shrink-0 gap-2 border-t border-[#1e3a5f] bg-[#101A2B] px-3 py-2">
      <Input
        multiline
        submitBehavior="submit"
        value={draft()}
        placeholder="输入问题，Enter 发送，Shift + Enter 换行"
        accessibilityLabel="AI 输入框"
        onChange={({ value }) => draft.set(value)}
        onSubmit={() => void send()}
        class="min-h-[64px] border border-[#2b4a73] bg-[#080C14] px-2 py-2 text-[13px] text-[#E5E7EB]"
      />
      <View class="flex-row items-center justify-between gap-2">
        <View
          class={`h-8 items-center justify-center border px-2 ${contextEnabled() ? "border-[#3B82F6] bg-[#16345c]" : "border-[#2b4a73]"}`}
          accessibilityLabel="当前上下文开关"
          onPress={() => contextEnabled.set(!contextEnabled())}
        >
          <Text class="text-[11px] text-[#E5E7EB]">{contextEnabled() ? "当前上下文：开" : "当前上下文：关"}</Text>
        </View>
        <View class="flex-row gap-2">
        <View
          class={`h-8 items-center justify-center border px-3 ${generating() ? "border-[#D6AD55]" : "border-[#2b4a73]"}`}
          accessibilityLabel="停止生成"
          onPress={() => void stop()}
        >
          <Text class="text-[12px] text-[#D6AD55]">停止生成</Text>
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
  );
}
