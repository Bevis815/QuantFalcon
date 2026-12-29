import { expect, open, test } from "nsh/test";

const PLATFORMS = ["macos", "windows", "linux"] as const;

async function pressMenu(
  app: Awaited<ReturnType<typeof open>>,
  name: string,
  item: string,
) {
  await app.press(`${name} >> nth=0`);
  await app.press(`${item} >> nth=${app.count(item) > 1 ? 1 : 0}`);
}

for (const platform of PLATFORMS) {
  test(`closing the main window hides it to the tray and reopen restores it without quitting (${platform})`, async () => {
    const app = await open("./App.tsx", { width: 1280, height: 900, platform });
    await app.waitFor("主力合约");
    const win = app.window("main");
    expect(win.state()?.visible).toBe(true);
    expect(win.state()?.minimized).toBe(false);
    expect(app.quit()).toBe(false);

    await win.pressClose();
    await app.waitUntil(() => win.state()?.visible === false);
    expect(win.state()?.minimized).toBe(false);
    expect(app.quit()).toBe(false);
    expect(app.windowIds()).toContain("main");

    await app.reopen();
    await app.waitUntil(() => win.state()?.visible === true && win.state()?.focused === true);
    expect(win.state()?.minimized).toBe(false);
    expect(app.quit()).toBe(false);
  });
}

test("Minimize to Background hides the main window to the tray and reopen restores it", async () => {
  const app = await open("./App.tsx", { width: 1280, height: 900, platform: "windows" });
  await app.waitFor("主力合约");
  await pressMenu(app, "系统工具", "收到后台运行");
  const win = app.window("main");
  await app.waitUntil(() => win.state()?.visible === false);
  expect(app.quit()).toBe(false);
  expect(app.windowIds()).toContain("main");

  await app.reopen();
  await app.waitUntil(() => win.state()?.visible === true && win.state()?.focused === true);
  expect(app.quit()).toBe(false);
});

test("the startup window hides to the tray only through the main window handoff", async () => {
  const app = await open("./App.tsx", {
    width: 960,
    height: 531,
    platform: "macos",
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
  const win = app.window("main");
  expect(win.state()?.visible).toBe(true);

  await win.pressClose();
  await app.waitUntil(() => win.state()?.visible === false);
  expect(app.quit()).toBe(false);
  await app.reopen();
  await app.waitUntil(() => win.state()?.visible === true && win.state()?.focused === true);
  expect(app.quit()).toBe(false);
});
