// SPDX-License-Identifier: GPL-3.0-only
import { Image, View } from "nsh";
import { Tooltip } from "nsh/base";
import type { GestureResponderEvent, PanEvent } from "nsh";
import { Text } from "../../ui/localized";
import falconIcon from "../../assets/brand/quantfalcon-float.png";
import { bootChat } from "./chat-state";
import {
  chatOpen,
  DRAG_THRESHOLD,
  FALCON_SIZE,
  falconDragging,
  falconPos,
  moveFalconTo,
  persistFalconPos,
  toggleChat,
} from "./FloatingPositionController";

type DragState = {
  startX: number;
  startY: number;
  originX: number;
  originY: number;
  moved: boolean;
};

let drag: DragState | null = null;
let suppressPress = false;

export function falconPointerActive() {
  return drag != null;
}

export function beginFalconPointer(pageX: number, pageY: number) {
  if (drag) return;
  suppressPress = false;
  const pos = falconPos();
  drag = {
    startX: pageX,
    startY: pageY,
    originX: pos.x,
    originY: pos.y,
    moved: false,
  };
}

export function moveFalconPointer(pageX: number, pageY: number) {
  if (!drag) return;
  const dx = pageX - drag.startX;
  const dy = pageY - drag.startY;
  if (!drag.moved && Math.hypot(dx, dy) < DRAG_THRESHOLD) return;
  drag.moved = true;
  suppressPress = true;
  if (!falconDragging()) falconDragging.set(true);
  moveFalconTo({ x: drag.originX + dx, y: drag.originY + dy });
}

export function endFalconPointer() {
  if (!drag) return;
  const moved = drag.moved;
  drag = null;
  falconDragging.set(false);
  if (moved) {
    suppressPress = true;
    persistFalconPos();
  }
}

export function cancelFalconPointer() {
  if (!drag) return;
  const moved = drag.moved;
  drag = null;
  falconDragging.set(false);
  if (moved) {
    suppressPress = true;
    persistFalconPos();
  }
}

function pressFalcon() {
  if (suppressPress) {
    suppressPress = false;
    return;
  }
  toggleChat();
  if (chatOpen()) void bootChat();
}

function onTouchStart(event: GestureResponderEvent) {
  event.stopPropagation();
  beginFalconPointer(event.pageX, event.pageY);
}

function onTouchMove(event: GestureResponderEvent) {
  event.stopPropagation();
  moveFalconPointer(event.pageX, event.pageY);
}

function onTouchEnd(event: GestureResponderEvent) {
  event.stopPropagation();
  if (drag) moveFalconPointer(event.pageX, event.pageY);
  endFalconPointer();
}

function onPanEnd(event: PanEvent) {
  if (drag) {
    moveFalconPointer(event.origin.x + event.translation.x, event.origin.y + event.translation.y);
  }
  endFalconPointer();
}

export function FloatingFalcon() {
  const dragging = falconDragging();
  return (
    <View
      class="h-full w-full items-center justify-center"
      style={{
        width: FALCON_SIZE,
        height: FALCON_SIZE,
        zIndex: 30,
        cursor: dragging ? "grabbing" : "grab",
        userSelect: "none",
        pointerEvents: "auto",
      }}
      hoverStyle={{ transform: "scale(1.06)" }}
      hitSlop={6}
      testID="floating-falcon"
      accessibilityLabel="QuantFalcon AI"
      onPress={pressFalcon}
      onTouchStart={onTouchStart}
      onTouchMove={onTouchMove}
      onTouchEnd={onTouchEnd}
      onTouchCancel={() => cancelFalconPointer()}
      onStartShouldSetResponder={() => true}
      onMoveShouldSetResponder={() => true}
      onResponderGrant={(event) => {
        beginFalconPointer(event.pageX, event.pageY);
        return true;
      }}
      onResponderMove={(event) => moveFalconPointer(event.pageX, event.pageY)}
      onResponderRelease={(event) => {
        moveFalconPointer(event.pageX, event.pageY);
        endFalconPointer();
      }}
      onResponderTerminate={() => cancelFalconPointer()}
      onResponderTerminationRequest={() => false}
      onPanStart={(event) => beginFalconPointer(event.origin.x, event.origin.y)}
      onPanEnd={onPanEnd}
      onMouseMove={(event) => {
        if (!falconPointerActive()) return;
        moveFalconPointer(event.pagePosition.x, event.pagePosition.y);
      }}
      onMouseUp={() => endFalconPointer()}
      tooltip={
        <Tooltip class="border border-[#3B82F6] bg-[#101A2B] px-2 py-1" delay={400}>
          <Text class="text-xs text-[#E5E7EB]">QuantFalcon AI</Text>
        </Tooltip>
      }
    >
      <View
        class="absolute rounded-full"
        style={{
          width: FALCON_SIZE,
          height: FALCON_SIZE,
          borderWidth: dragging ? 2 : 1,
          borderColor: dragging ? "#60A5FA" : "#3B82F666",
          boxShadow: dragging ? "0 0 18px #3B82F6aa" : "0 0 10px #3B82F655",
          pointerEvents: "none",
        }}
      />
      <View
        class="absolute rounded-full"
        style={{
          width: 8,
          height: 8,
          right: 24,
          top: 30,
          backgroundColor: "#60A5FA",
          opacity: 0.85,
          pointerEvents: "none",
        }}
      />
      <Image
        src={falconIcon}
        fadeDuration={0}
        accessibilityLabel="QuantFalcon 机械猎鹰"
        style={{ width: FALCON_SIZE, height: FALCON_SIZE, objectFit: "contain", pointerEvents: "none" }}
      />
    </View>
  );
}
