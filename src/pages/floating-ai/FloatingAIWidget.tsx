// SPDX-License-Identifier: GPL-3.0-only
import { View } from "nsh";
import { currentWorkspace } from "../../store";
import { options } from "../../menus/state";
import { FloatingChatWindow } from "./FloatingChatWindow";
import {
  cancelFalconPointer,
  endFalconPointer,
  falconPointerActive,
  FloatingFalcon,
  moveFalconPointer,
} from "./FloatingFalcon";
import {
  chatPointerActive,
  endChatPointer,
  moveChatPointer,
} from "./FloatingAIHeader";
import {
  chatDragging,
  chatOpen,
  chatPos,
  chatSize,
  FALCON_SIZE,
  falconDragging,
  falconPos,
  placeChatNearFalcon,
  setWorkspaceBox,
  workspaceBox,
} from "./FloatingPositionController";
import { bootChat } from "./chat-state";

const SIDEBAR = 108;

function sideInset() {
  return currentWorkspace() === "quotes" && options.get().sideBar ? SIDEBAR : 0;
}

export function openFloatingAi() {
  chatOpen.set(true);
  placeChatNearFalcon();
  void bootChat();
}

function capturing() {
  return falconDragging() || chatDragging();
}

function moveCapture(pageX: number, pageY: number) {
  if (falconPointerActive()) moveFalconPointer(pageX, pageY);
  else if (chatPointerActive()) moveChatPointer(pageX, pageY);
}

function endCapture() {
  if (falconPointerActive()) endFalconPointer();
  if (chatPointerActive()) endChatPointer();
}

export function FloatingAIWidget() {
  return (
    <View
      class="absolute inset-0"
      style={{ zIndex: 20, pointerEvents: "box-none" }}
      onLayout={({ bounds }) => {
        setWorkspaceBox({
          width: bounds.size.width,
          height: bounds.size.height,
          left: sideInset(),
        });
      }}
    >
      {workspaceBox().width > 0 ? (
        <>
          {chatOpen() && chatPos() ? (
            <View
              class="absolute"
              style={{
                left: chatPos()!.x,
                top: chatPos()!.y,
                width: chatSize(workspaceBox()).width,
                height: chatSize(workspaceBox()).height,
                zIndex: 40,
              }}
            >
              <FloatingChatWindow />
            </View>
          ) : null}
          <View
            class="absolute"
            style={{
              left: falconPos().x,
              top: falconPos().y,
              width: FALCON_SIZE,
              height: FALCON_SIZE,
              zIndex: 30,
              pointerEvents: "box-none",
            }}
          >
            <FloatingFalcon />
          </View>
          {capturing() ? (
            <View
              class="absolute inset-0"
              style={{ zIndex: 50, cursor: "grabbing" }}
              accessibilityLabel="拖动捕获层"
              onTouchMove={(event) => {
                event.stopPropagation();
                moveCapture(event.pageX, event.pageY);
              }}
              onTouchEnd={() => endCapture()}
              onTouchCancel={() => {
                if (falconPointerActive()) cancelFalconPointer();
                if (chatPointerActive()) endChatPointer();
              }}
              onMouseMove={(event) => moveCapture(event.pagePosition.x, event.pagePosition.y)}
              onMouseUp={() => endCapture()}
              onPanEnd={(event) => {
                moveCapture(event.origin.x + event.translation.x, event.origin.y + event.translation.y);
                endCapture();
              }}
            />
          ) : null}
        </>
      ) : null}
    </View>
  );
}
