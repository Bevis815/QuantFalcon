import { expect, open, test } from "nsh/test";

const PLATFORMS = ["macos", "windows", "linux"] as const;

const openFixture = (platform: (typeof PLATFORMS)[number]) =>
  open("./src/desktop-shell.fixture.tsx", { width: 640, height: 480, platform });

for (const platform of PLATFORMS) {
  test(`a minimized window is restored by reopen (taskbar/Dock) without quitting (${platform})`, async () => {
    const app = await openFixture(platform);
    await app.waitFor("desktop-shell-fixture");
    const win = app.window("main");
    expect(win.state()?.visible).toBe(true);
    expect(win.state()?.minimized).toBe(false);

    await app.press("fixture-minimize");
    await app.waitUntil(() => win.state()?.minimized === true);
    expect(win.state()?.visible).toBe(false);
    expect(app.quit()).toBe(false);

    await app.reopen();
    await app.waitUntil(() => win.state()?.visible === true && win.state()?.minimized === false);
    expect(win.state()?.focused).toBe(true);
    expect(app.quit()).toBe(false);
    expect(app.windowIds()).toContain("main");
  });

  test(`a tray click restores a minimized window (${platform})`, async () => {
    const app = await openFixture(platform);
    await app.waitFor("desktop-shell-fixture");
    const win = app.window("main");

    await app.press("fixture-minimize-tray");
    await app.waitUntil(() => win.state()?.minimized === false && win.state()?.visible === true);
    expect(win.state()?.focused).toBe(true);
    expect(app.quit()).toBe(false);
  });

  test(`a hidden window is restored by reopen and stays open in the tray meanwhile (${platform})`, async () => {
    const app = await openFixture(platform);
    await app.waitFor("desktop-shell-fixture");
    const win = app.window("main");

    await app.press("fixture-hide");
    await app.waitUntil(() => win.state()?.visible === false);
    expect(app.quit()).toBe(false);
    expect(app.windowIds()).toContain("main");

    await app.reopen();
    await app.waitUntil(() => win.state()?.visible === true && win.state()?.focused === true);
    expect(win.state()?.minimized).toBe(false);
    expect(app.quit()).toBe(false);
  });

  test(`the close button hides the window to the tray instead of closing it (${platform})`, async () => {
    const app = await openFixture(platform);
    await app.waitFor("desktop-shell-fixture");
    const win = app.window("main");

    await win.pressClose();
    await app.waitUntil(() => win.state()?.visible === false);
    expect(app.quit()).toBe(false);
    expect(app.windowIds()).toContain("main");

    await app.reopen();
    await app.waitUntil(() => win.state()?.visible === true && win.state()?.focused === true);
    expect(app.quit()).toBe(false);
  });
}
