// SPDX-License-Identifier: GPL-3.0-only
import { signal } from "nsh";

export const FALCON_SIZE = 76;
export const FALCON_MIN = 56;
export const FALCON_MAX = 96;
export const FALCON_MARGIN = 24;
/** Keep the default icon above the quote footer actions such as 清空自选. */
export const FALCON_FOOTER_CLEARANCE = 64;
export const DRAG_THRESHOLD = 5;
export const CHAT_WIDTH = 420;
export const CHAT_HEIGHT = 600;
export const CHAT_MIN_WIDTH = 360;
export const CHAT_MAX_WIDTH = 520;
export const CHAT_MAX_HEIGHT = 720;
export const CHAT_GAP = 12;

export type WorkspaceBox = {
  width: number;
  height: number;
  left: number;
};

export type Point = { x: number; y: number };

export const workspaceBox = signal<WorkspaceBox>({ width: 0, height: 0, left: 0 });
export const falconNorm = signal<Point>({ x: 1, y: 1 });
export const falconDragging = signal(false);
export const chatOpen = signal(false);
export const chatPos = signal<Point | null>(null);
export const chatDragging = signal(false);

let placed = false;

export function clamp(value: number, min: number, max: number) {
  if (max < min) return min;
  return Math.min(max, Math.max(min, value));
}

export function falconBounds(box = workspaceBox()) {
  const size = FALCON_SIZE;
  const minX = box.left;
  const minY = 0;
  const maxX = Math.max(minX, box.width - size);
  const maxY = Math.max(minY, box.height - size);
  return { minX, minY, maxX, maxY, size };
}

export function defaultFalconPos(box = workspaceBox()): Point {
  const { maxX, maxY } = falconBounds(box);
  return {
    x: clamp(box.width - FALCON_SIZE - FALCON_MARGIN, falconBounds(box).minX, maxX),
    y: clamp(box.height - FALCON_SIZE - FALCON_MARGIN - FALCON_FOOTER_CLEARANCE, 0, maxY),
  };
}

export function posFromNorm(norm: Point, box = workspaceBox()): Point {
  const { minX, minY, maxX, maxY } = falconBounds(box);
  const spanX = Math.max(1, maxX - minX);
  const spanY = Math.max(1, maxY - minY);
  return {
    x: clamp(minX + norm.x * spanX, minX, maxX),
    y: clamp(minY + norm.y * spanY, minY, maxY),
  };
}

export function normFromPos(pos: Point, box = workspaceBox()): Point {
  const { minX, minY, maxX, maxY } = falconBounds(box);
  const spanX = Math.max(1, maxX - minX);
  const spanY = Math.max(1, maxY - minY);
  return {
    x: clamp((pos.x - minX) / spanX, 0, 1),
    y: clamp((pos.y - minY) / spanY, 0, 1),
  };
}

export function falconPos(): Point {
  return posFromNorm(falconNorm());
}

export function setWorkspaceBox(next: WorkspaceBox) {
  const prev = workspaceBox();
  if (prev.width === next.width && prev.height === next.height && prev.left === next.left) return;
  workspaceBox.set(next);
  if (!placed && next.width > 0 && next.height > 0) {
    falconNorm.set(normFromPos(defaultFalconPos(next), next));
    placed = true;
  } else if (placed && prev.width > 0 && prev.height > 0 && next.width > 0 && next.height > 0) {
    falconNorm.set(normFromPos(posFromNorm(falconNorm(), prev), next));
  }
  if (chatOpen()) placeChatNearFalcon();
}

export function moveFalconTo(pos: Point) {
  const box = workspaceBox();
  const { minX, minY, maxX, maxY } = falconBounds(box);
  const next = { x: clamp(pos.x, minX, maxX), y: clamp(pos.y, minY, maxY) };
  falconNorm.set(normFromPos(next, box));
  if (chatOpen() && !chatDragging()) placeChatNearFalcon();
}

export function persistFalconPos() {
  // Keep the dragged position in memory for this run.
}

export async function restoreFalconPos() {
  // No saved UI preference store is used in this stage.
}

export function chatSize(box = workspaceBox()) {
  const width = clamp(Math.min(CHAT_WIDTH, Math.max(CHAT_MIN_WIDTH, box.width - 16)), CHAT_MIN_WIDTH, CHAT_MAX_WIDTH);
  const height = clamp(Math.min(CHAT_HEIGHT, Math.max(280, box.height - 16)), 280, CHAT_MAX_HEIGHT);
  return {
    width: Math.min(width, Math.max(240, box.width - 8)),
    height: Math.min(height, Math.max(240, box.height - 8)),
  };
}

export function placeChatNearFalcon() {
  const box = workspaceBox();
  const falcon = falconPos();
  const size = chatSize(box);
  const right = falcon.x + FALCON_SIZE + CHAT_GAP;
  const left = falcon.x - size.width - CHAT_GAP;
  let x = right + size.width <= box.width ? right : left;
  if (x < box.left) x = box.left;
  if (x + size.width > box.width) x = Math.max(box.left, box.width - size.width);
  let y = falcon.y + FALCON_SIZE - size.height;
  if (y < 0) y = 0;
  if (y + size.height > box.height) y = Math.max(0, box.height - size.height);
  chatPos.set({ x, y });
}

export function moveChatTo(pos: Point) {
  const box = workspaceBox();
  const size = chatSize(box);
  chatPos.set({
    x: clamp(pos.x, box.left, Math.max(box.left, box.width - size.width)),
    y: clamp(pos.y, 0, Math.max(0, box.height - size.height)),
  });
}

export function toggleChat() {
  const open = !chatOpen();
  chatOpen.set(open);
  if (open) placeChatNearFalcon();
}

export function closeChat() {
  chatOpen.set(false);
}
