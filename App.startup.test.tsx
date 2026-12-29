// SPDX-License-Identifier: GPL-3.0-only
import { expect, open, test } from "nsh/test";

test("startup screen shows the background and enters the main window when automatic login is disabled", async () => {
  const app = await open("./App.tsx", {
    width: 960,
    height: 531,
    platform: "windows",
    clock: {},
    modules: {
      "quantfalcon-native": {
        "Core.startupScreenEnabled": true,
      },
    },
  });
  await app.waitFor("label:启动页面");
  expect(app.windowIds()).toContain("startup");
  expect(app.windowIds()).not.toContain("main");
  expect(app.count("label:QuantFalcon 启动背景")).toBe(1);
  await app.waitFor("label:主工具栏");
  await app.waitUntil(() => !app.windowIds().includes("startup"));
  expect(app.windowIds()).toContain("main");
  expect(app.quit()).toBe(false);
});

test("startup screen allows entering the main workspace manually", async () => {
  const app = await open("./App.tsx", {
    width: 960,
    height: 531,
    platform: "windows",
    clock: {},
    modules: {
      "quantfalcon-native": {
        "Core.startupScreenEnabled": true,
      },
    },
  });
  await app.waitFor("label:启动页面");
  await app.press("进入主界面");
  await app.waitFor("label:主工具栏");
  await app.waitUntil(() => !app.windowIds().includes("startup"));
  expect(app.quit()).toBe(false);
});

const sessionRows = (last: string, rest = "authenticated") => [
  { id: "quote", label: "实时行情", state: rest },
  { id: "history", label: "历史行情", state: rest },
  { id: "option", label: "期权行情", state: rest },
  { id: "tas", label: "TAS 数据", state: rest },
  { id: "news", label: "资讯服务", state: last },
];

function openWithSessions(rows: ReturnType<typeof sessionRows>) {
  return open("./App.tsx", {
    width: 960,
    height: 531,
    platform: "windows",
    clock: {},
    modules: {
      "quantfalcon-native": {
        "Core.startupScreenEnabled": true,
        "Core.startupLogin": null,
        "Core.startupLoginStatus": rows,
      },
    },
  });
}

test("startup waits for all data sessions and opens the workspace after success", async () => {
  const app = await openWithSessions(sessionRows("authenticated"));
  await app.waitFor("label:启动页面");
  await app.wait(1200);
  await app.waitFor("label:主工具栏");
  await app.waitUntil(() => !app.windowIds().includes("startup"));
});

test("startup keeps a rejected session connecting until another node can log in", async () => {
  const app = await openWithSessions(sessionRows("rejected"));
  await app.waitFor("label:启动页面");
  await app.wait(2000);
  expect(app.texts()).toContain("连接中");
  expect(app.texts()).not.toContain("登录被拒绝");
  expect(app.texts()).not.toContain("重试登录");
  expect(app.windowIds()).not.toContain("main");
  await app.wait(14000);
  await app.waitFor("重试登录", { timeout: 20000 });
  expect(app.texts()).not.toContain("登录被拒绝");
  expect(app.texts()).toContain("连接超时");
  await app.press("进入主界面");
  await app.waitFor("label:主工具栏");
  expect(app.texts().some((text) => text.includes("部分数据服务尚未登录"))).toBe(true);
});

test("startup reports a failed session and allows retry or entering the workspace", async () => {
  const app = await openWithSessions(sessionRows("failed"));
  await app.waitFor("重试登录");
  expect(app.texts()).toContain("登录失败");
  expect(app.windowIds()).not.toContain("main");
  await app.press("重试登录");
  await app.waitFor("重试登录");
  await app.press("进入主界面");
  await app.waitFor("label:主工具栏");
  expect(app.texts().some((text) => text.includes("部分数据服务尚未登录"))).toBe(true);
});

test("startup stops waiting after a timeout", async () => {
  const app = await openWithSessions(sessionRows("pending", "pending"));
  await app.waitFor("label:启动页面");
  await app.wait(2000);
  expect(app.windowIds()).not.toContain("main");
  await app.wait(14000);
  await app.waitFor("重试登录");
  expect(app.texts()).toContain("连接超时");
  await app.press("进入主界面");
  await app.waitFor("label:主工具栏");
});
