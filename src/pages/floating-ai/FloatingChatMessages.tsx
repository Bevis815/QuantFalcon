// SPDX-License-Identifier: GPL-3.0-only
import { Scroll, View } from "nsh";
import { Text } from "../../ui/localized";
import { MarkdownBody } from "../ai-markdown";
import { FloatingMarketContext } from "./FloatingMarketContext";
import {
  bindChatScroll,
  currentMessages,
  error,
  generating,
  QUICK_PROMPTS,
  ready,
  retryLast,
  send,
} from "./chat-state";

export function FloatingChatMessages() {
  return (
    <Scroll class="min-h-0 flex-1 px-3 py-3" ref={(node) => bindChatScroll(node)}>
      {!ready() ? (
        <Text class="text-[13px] text-[#94A3B8]">正在初始化 QuantFalcon AI…</Text>
      ) : currentMessages().length === 0 ? (
        <View class="gap-3 py-2">
          <Text class="text-[20px] font-bold text-[#D6AD55]">QuantFalcon AI</Text>
          <Text class="text-[13px] text-[#E5E7EB]">你的智能量化研究助手。</Text>
          <Text class="text-[12px] text-[#94A3B8]">行情分析 · 指标研究 · 策略设计 · 代码生成</Text>
          <View class="gap-2">
            {QUICK_PROMPTS.map((prompt) => (
              <View
                class="border border-[#2b4a73] bg-[#17243A] px-3 py-2 hover:border-[#D6AD55]"
                accessibilityLabel={prompt}
                onPress={() => void send(prompt)}
              >
                <Text class="text-[12px] text-[#E5E7EB]">{prompt}</Text>
              </View>
            ))}
          </View>
          <FloatingMarketContext />
        </View>
      ) : (
        <View class="gap-2">
          {currentMessages().map((row) => (
            <View
              class={`max-w-full border px-3 py-2 ${row.role === "user" ? "self-end border-[#2b4a73] bg-[#16345c]" : "self-start border-[#1e3a5f] bg-[#17243A]"}`}
            >
              <Text class="mb-1 text-[11px] text-[#D6AD55]">{row.role === "user" ? "我" : "QuantFalcon AI"}</Text>
              {row.role === "assistant" ? (
                <MarkdownBody text={row.text || (row.error ? row.error : generating() ? "…" : "")} />
              ) : (
                <Text raw class="text-[13px] text-[#E5E7EB]">{row.text}</Text>
              )}
            </View>
          ))}
          {error() ? (
            <View class="flex-row items-center justify-between border border-[#7a3030] bg-[#2a1418] px-2 py-2">
              <Text raw class="min-w-0 flex-1 text-[12px] text-[#ffb4b4]">{error()}</Text>
              <View class="ml-2 h-7 items-center justify-center border border-[#D6AD55] px-2" accessibilityLabel="重试" onPress={() => void retryLast()}>
                <Text class="text-[11px] text-[#D6AD55]">重试</Text>
              </View>
            </View>
          ) : null}
          <FloatingMarketContext />
        </View>
      )}
    </Scroll>
  );
}
