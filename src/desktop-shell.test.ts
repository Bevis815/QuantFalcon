import { expect, test } from "nsh/test";
import {
  buildTrayOptions,
  createDesktopShell,
  hideWindow,
  MAIN_WINDOW_ID,
  showWindow,
  STARTUP_WINDOW_ID,
  type DesktopHost,
  type WindowHandle,
  type WindowStateLike,
} from "./desktop-shell";

class FakeWindow implements WindowHandle {
  events: string[] = [];
  private current: WindowStateLike | null;

  constructor(state: Partial<WindowStateLike> | null = {}) {
    this.current = state === null ? null : { minimized: false, visible: true, focused: false, ...state };
  }

  state(): WindowStateLike | null {
    return this.current;
  }

  show(): void {
    this.events.push("show");
    if (this.current) this.current = { ...this.current, visible: true };
  }

  hide(): void {
    this.events.push("hide");
    if (this.current) this.current = { ...this.current, visible: false, focused: false };
  }

  focus(): void {
    this.events.push("focus");
    if (this.current) this.current = { ...this.current, visible: true, focused: true };
  }

  restore(): void {
    this.events.push("restore");
    if (this.current) this.current = { ...this.current, minimized: false, visible: true };
  }

  minimize(): void {
    this.events.push("minimize");
    if (this.current) this.current = { ...this.current, minimized: true, visible: false, focused: false };
  }
}

class FakeHost implements DesktopHost {
  quitMode: string | null = null;
  quitCalls = 0;
  reopenListeners: (() => void)[] = [];
  secondInstanceListeners: (() => void)[] = [];
  windows = new Map<string, WindowHandle>();

  setQuitMode(mode: "explicit"): void {
    this.quitMode = mode;
  }

  onReopen(listener: () => void): void {
    this.reopenListeners.push(listener);
  }

  onSecondInstance(listener: () => void): void {
    this.secondInstanceListeners.push(listener);
  }

  quit(): void {
    this.quitCalls += 1;
  }

  window(id: string): WindowHandle | null {
    return this.windows.get(id) ?? null;
  }

  reopen(): void {
    for (const listener of this.reopenListeners) listener();
  }

  secondInstance(): void {
    for (const listener of this.secondInstanceListeners) listener();
  }
}

test("showWindow restores a minimized window and focuses it", () => {
  const win = new FakeWindow({ minimized: true, visible: false });
  expect(showWindow(win)).toBe(true);
  expect(win.events).toEqual(["restore", "focus"]);
  expect(win.state()).toMatchObject({ minimized: false, visible: true, focused: true });
});

test("showWindow shows a hidden window and focuses it", () => {
  const win = new FakeWindow({ minimized: false, visible: false });
  expect(showWindow(win)).toBe(true);
  expect(win.events).toEqual(["show", "focus"]);
  expect(win.state()).toMatchObject({ minimized: false, visible: true, focused: true });
});

test("showWindow focuses an already visible window without showing it again", () => {
  const win = new FakeWindow({ minimized: false, visible: true, focused: false });
  expect(showWindow(win)).toBe(true);
  expect(win.events).toEqual(["focus"]);
  expect(win.state()?.focused).toBe(true);
});

test("showWindow ignores missing or not yet open windows", () => {
  expect(showWindow(null)).toBe(false);
  const unopened = new FakeWindow(null);
  expect(showWindow(unopened)).toBe(false);
  expect(unopened.events).toEqual([]);
});

test("hideWindow hides a visible or minimized window once", () => {
  const visible = new FakeWindow({ minimized: false, visible: true });
  expect(hideWindow(visible)).toBe(true);
  expect(visible.events).toEqual(["hide"]);
  expect(visible.state()?.visible).toBe(false);
  expect(hideWindow(visible)).toBe(false);
  expect(visible.events).toEqual(["hide"]);

  const minimized = new FakeWindow({ minimized: true, visible: false });
  expect(hideWindow(minimized)).toBe(true);
  expect(minimized.events).toEqual(["hide"]);
});

test("hideWindow ignores missing or not yet open windows", () => {
  expect(hideWindow(null)).toBe(false);
  const unopened = new FakeWindow(null);
  expect(hideWindow(unopened)).toBe(false);
  expect(unopened.events).toEqual([]);
});

test("buildTrayOptions exposes show and quit menu items and restores on click", () => {
  const calls: string[] = [];
  const icon = "tray-icon.png";
  const options = buildTrayOptions(
    icon,
    { show: "Open QuantFalcon", quit: "Exit" },
    { show: () => calls.push("show"), quit: () => calls.push("quit") },
  );
  expect(options.icon).toBe(icon);
  expect(options.tooltip).toBe("QuantFalcon");
  const menu = options.menu ?? [];
  expect(menu.length).toBe(3);
  expect(menu[1]).toBe(null);
  const show = menu[0] as { label: string; onSelect: () => void };
  const quit = menu[2] as { label: string; onSelect: () => void };
  expect(show.label).toBe("Open QuantFalcon");
  expect(quit.label).toBe("Exit");

  options.onClick?.({ bounds: null });
  show.onSelect?.();
  quit.onSelect?.();
  expect(calls).toEqual(["show", "show", "quit"]);
});

test("shell lifecycle keeps the app resident and restores the main window on reopen", () => {
  const host = new FakeHost();
  const main = new FakeWindow({ minimized: true, visible: false });
  host.windows.set(MAIN_WINDOW_ID, main);
  const shell = createDesktopShell(host, "icon", () => ({ show: "Show", quit: "Quit" }));
  shell.installLifecycle();

  expect(host.quitMode).toBe("explicit");
  expect(host.reopenListeners.length).toBe(1);
  expect(host.secondInstanceListeners.length).toBe(1);
  expect(main.state()?.minimized).toBe(true);

  host.reopen();
  expect(main.state()).toMatchObject({ minimized: false, visible: true, focused: true });
  expect(main.events).toEqual(["restore", "focus"]);

  main.minimize();
  host.secondInstance();
  expect(main.state()).toMatchObject({ minimized: false, visible: true, focused: true });
  expect(main.events).toEqual(["restore", "focus", "minimize", "restore", "focus"]);
});

test("reopen shows the main window when it was hidden to the tray", () => {
  const host = new FakeHost();
  const main = new FakeWindow({ minimized: false, visible: true });
  host.windows.set(MAIN_WINDOW_ID, main);
  const shell = createDesktopShell(host, "icon", () => ({ show: "Show", quit: "Quit" }));
  shell.installLifecycle();

  expect(shell.hideMainWindow()).toBe(true);
  expect(main.state()?.visible).toBe(false);
  expect(host.quitCalls).toBe(0);

  host.reopen();
  expect(main.state()).toMatchObject({ minimized: false, visible: true, focused: true });
  expect(host.quitCalls).toBe(0);
});

test("reopen during startup restores the startup window when the main window is not open", () => {
  const host = new FakeHost();
  const startup = new FakeWindow({ minimized: true, visible: false });
  host.windows.set(STARTUP_WINDOW_ID, startup);
  const shell = createDesktopShell(host, "icon", () => ({ show: "Show", quit: "Quit" }));
  shell.installLifecycle();

  host.reopen();
  expect(startup.state()).toMatchObject({ minimized: false, visible: true, focused: true });
  expect(shell.hideMainWindow()).toBe(true);
  expect(startup.state()?.visible).toBe(false);
});

test("the main window takes precedence over the startup window once both exist", () => {
  const host = new FakeHost();
  const main = new FakeWindow({ minimized: false, visible: false });
  const startup = new FakeWindow({ minimized: true, visible: false });
  host.windows.set(MAIN_WINDOW_ID, main);
  host.windows.set(STARTUP_WINDOW_ID, startup);
  const shell = createDesktopShell(host, "icon", () => ({ show: "Show", quit: "Quit" }));
  shell.installLifecycle();

  host.reopen();
  expect(main.state()).toMatchObject({ minimized: false, visible: true, focused: true });
  expect(startup.state()).toMatchObject({ minimized: true, visible: false });
});

test("tray actions restore the window, follow label changes and quit explicitly", () => {
  const host = new FakeHost();
  const main = new FakeWindow({ minimized: false, visible: true });
  host.windows.set(MAIN_WINDOW_ID, main);
  let labels = { show: "Open QuantFalcon", quit: "Exit" };
  const shell = createDesktopShell(host, "icon", () => labels);
  shell.installLifecycle();

  const first = shell.trayOptions();
  const menu = first.menu ?? [];
  expect((menu[0] as { label: string }).label).toBe("Open QuantFalcon");
  expect((menu[2] as { label: string }).label).toBe("Exit");

  expect(shell.hideMainWindow()).toBe(true);
  first.onClick?.({ bounds: null });
  expect(main.state()).toMatchObject({ visible: true, focused: true });

  main.minimize();
  (menu[0] as { onSelect: () => void }).onSelect();
  expect(main.state()).toMatchObject({ minimized: false, visible: true, focused: true });

  labels = { show: "打开 QuantFalcon", quit: "退出" };
  const second = shell.trayOptions();
  const secondMenu = second.menu ?? [];
  expect((secondMenu[0] as { label: string }).label).toBe("打开 QuantFalcon");
  expect((secondMenu[2] as { label: string }).label).toBe("退出");
  (secondMenu[2] as { onSelect: () => void }).onSelect();
  expect(host.quitCalls).toBe(1);
  expect(host.quitMode).toBe("explicit");
});

test("showMainWindow and hideMainWindow are safe without a window", () => {
  const host = new FakeHost();
  const shell = createDesktopShell(host, "icon", () => ({ show: "Show", quit: "Quit" }));
  expect(shell.showMainWindow()).toBe(false);
  expect(shell.hideMainWindow()).toBe(false);
  expect(host.quitCalls).toBe(0);
});
