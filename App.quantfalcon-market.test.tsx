// SPDX-License-Identifier: GPL-3.0-only
import { expect, open, test } from "nsh/test";

test("QuantFalcon market panel shows login, status and local empty quotes before a live session", async () => {
  const app = await open("./App.tsx", { width: 1280, height: 1200, platform: "windows" });
  await app.waitFor("主力合约");
  await app.press("系统工具");
  await app.press("行情源与QuantFalcon登录");
  await app.waitFor("行情源选择");
  await app.waitFor("QuantFalcon行情登录仅用于行情：可读取本机QuantFalcon已保存的登录状态自动登录，也可手动输入账号密码，直连 8206 行情节点。不包含交易；凭据只在登录时读入内存，不写入日志。");
  await app.waitFor("本地自动登录");
  await app.waitFor("本地登录状态");
  await app.waitFor("Disconnected");
  await app.waitFor("未认证");
  await app.waitFor("未测量");
  await app.waitFor("暂无快照，最新价：—");
  await app.waitFor("暂无盘口数据");
  await app.waitFor("此行情接入模块暂无 K 线数据");
  await app.waitFor("最近帧");

  await app.type("label:QuantFalcon行情账号", "mock-ui-user");
  await app.type("label:QuantFalcon行情密码", "mock-ui-password");
  const texts = app.texts().join("\n");
  expect(texts).toContain("真实QuantFalcon行情");
  expect(texts).toContain("未接入");
  expect(texts).toContain("行情未连接");
  expect(texts).not.toContain("mock-ui-password");

  await app.press("本地数据");
  await app.waitFor("已选择本地数据。请返回行情列表或打开 K 线工作台读取已有本地历史；本地历史不代表实时行情。");
  await app.press("QuantFalcon行情");
  await app.waitFor("行情账号");
  await app.press("返回行情列表");
  await app.waitFor("label:合约行");
});
