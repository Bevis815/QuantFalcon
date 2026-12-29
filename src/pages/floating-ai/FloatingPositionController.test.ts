// SPDX-License-Identifier: GPL-3.0-only
import { expect, test } from "nsh/test";
import {
  CHAT_WIDTH,
  defaultFalconPos,
  falconBounds,
  FALCON_FOOTER_CLEARANCE,
  FALCON_MARGIN,
  FALCON_SIZE,
  normFromPos,
  posFromNorm,
} from "./FloatingPositionController";

test("default falcon sits at the workspace lower-right above the quote footer", () => {
  const box = { width: 1200, height: 800, left: 108 };
  const pos = defaultFalconPos(box);
  expect(pos.x).toBe(1200 - FALCON_SIZE - FALCON_MARGIN);
  expect(pos.y).toBe(800 - FALCON_SIZE - FALCON_MARGIN - FALCON_FOOTER_CLEARANCE);
});

test("falcon stays inside the workspace and off the left rail", () => {
  const box = { width: 900, height: 600, left: 108 };
  const bounds = falconBounds(box);
  expect(bounds.minX).toBe(108);
  expect(bounds.maxX).toBe(900 - FALCON_SIZE);
  expect(bounds.maxY).toBe(600 - FALCON_SIZE);
  const clamped = posFromNorm({ x: -1, y: 2 }, box);
  expect(clamped.x).toBe(108);
  expect(clamped.y).toBe(600 - FALCON_SIZE);
});

test("normalized position survives a workspace resize", () => {
  const before = { width: 1000, height: 700, left: 108 };
  const after = { width: 800, height: 500, left: 108 };
  const start = defaultFalconPos(before);
  const norm = normFromPos(start, before);
  const next = posFromNorm(norm, after);
  const bounds = falconBounds(after);
  expect(next.x).toBeGreaterThanOrEqual(bounds.minX);
  expect(next.x).toBeLessThanOrEqual(bounds.maxX);
  expect(next.y).toBeGreaterThanOrEqual(bounds.minY);
  expect(next.y).toBeLessThanOrEqual(bounds.maxY);
  expect(CHAT_WIDTH).toBe(420);
});
