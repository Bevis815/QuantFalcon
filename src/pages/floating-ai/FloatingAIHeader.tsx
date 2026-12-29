// SPDX-License-Identifier: GPL-3.0-only
import { Image, View } from "nsh";
import type { GestureResponderEvent, PanEvent } from "nsh";
import { Text } from "../../ui/localized";
import falconIcon from "../../assets/brand/quantfalcon-float.png";
import { closeChat, chatDragging, chatPos, moveChatTo } from "./FloatingPositionController";
import {
  config,
  historyOpen,
  newSession,
  openSettings,
  stateLabel,
  status,
} from "./chat-state";

type DragState = { startX: number; startY: number; originX: number; originY: number };

let drag: DragState | null = null;

export function chatPointerActive() {
  return drag != null;
}

export function beginChatPointer(pageX: number, pageY: number) {
  if (drag) return;
  const pos = chatPos();
  if (!pos) return;
  drag = { startX: pageX, startY: pageY, originX: pos.x, originY: pos.y };
  chatDragging.set(true);
}

export function moveChatPointer(pageX: number, pageY: number) {
  if (!drag) return;
  moveChatTo({
    x: drag.originX + (pageX - drag.startX),
    y: drag.originY + (pageY - drag.startY),
  });
}

export function endChatPointer() {
  drag = null;
  chatDragging.set(false);
}

function onTouchStart(event: GestureResponderEvent) {
  event.stopPropagation();
  beginChatPointer(event.pageX, event.pageY);
}

function onTouchMove(event: GestureResponderEvent) {
  event.stopPropagation();
  moveChatPointer(event.pageX, event.pageY);
}

function onTouchEnd(event: GestureResponderEvent) {
  event.stopPropagation();
  if (drag) moveChatPointer(event.pageX, event.pageY);
  endChatPointer();
}

function onPanEnd(event: PanEvent) {
  if (drag) moveChatPointer(event.origin.x + event.translation.x, event.origin.y + event.translation.y);
  endChatPointer();
}

export function FloatingAIHeader() {
  return (
    <View class="shrink-0 border-b border-[#1e3a5f] bg-[#101A2B] px-3 py-2">
      <View
        class="flex-row items-center gap-2"
        accessibilityLabel="拖动 QuantFalcon AI 窗口"
        style={{ cursor: chatDragging() ? "grabbing" : "grab", userSelect: "none" }}
        onTouchStart={onTouchStart}
        onTouchMove={onTouchMove}
        onTouchEnd={onTouchEnd}
        onTouchCancel={() => endChatPointer()}
        onStartShouldSetResponder={() => true}
        onMoveShouldSetResponder={() => true}
        onResponderGrant={(event) => {
          beginChatPointer(event.pageX, event.pageY);
          return true;
        }}
        onResponderMove={(event) => moveChatPointer(event.pageX, event.pageY)}
        onResponderRelease={(event) => {
          moveChatPointer(event.pageX, event.pageY);
          endChatPointer();
        }}
        onResponderTerminate={() => endChatPointer()}
        onResponderTerminationRequest={() => false}
        onPanStart={(event) => beginChatPointer(event.origin.x, event.origin.y)}
        onPanEnd={onPanEnd}
        onMouseMove={(event) => {
          if (!chatPointerActive()) return;
          moveChatPointer(event.pagePosition.x, event.pagePosition.y);
        }}
        onMouseUp={() => endChatPointer()}
      >
        <Image src={falconIcon} fadeDuration={0} style={{ width: 28, height: 28, objectFit: "contain", pointerEvents: "none" }} />
        <View class="min-w-0 flex-1" style={{ pointerEvents: "none" }}>
          <Text class="text-[14px] font-bold text-[#D6AD55]">QuantFalcon AI</Text>
          <Text raw class="text-[11px] text-[#94A3B8]">{`${status()?.provider || config()?.provider || "deepseek"} · ${status()?.model || config()?.model || "未选择模型"} · ${stateLabel()}`}</Text>
        </View>
      </View>
      <View class="mt-2 flex-row items-center justify-end gap-1">
        <HeaderButton label="新建会话" onPress={() => void newSession()} />
        <HeaderButton label="会话历史" onPress={() => historyOpen.set(!historyOpen())} />
        <HeaderButton label="设置" onPress={openSettings} />
        <HeaderButton label="关闭" onPress={closeChat} />
      </View>
    </View>
  );
}

function HeaderButton(props: { label: string; onPress: () => void }) {
  return (
    <View
      class="h-7 items-center justify-center border border-[#2b4a73] px-2 hover:border-[#3B82F6]"
      accessibilityLabel={props.label}
      onPress={props.onPress}
    >
      <Text class="text-[11px] text-[#E5E7EB]">{props.label}</Text>
    </View>
  );
}
