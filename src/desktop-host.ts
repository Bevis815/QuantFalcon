import { Application, Tray, Window } from "nsh/desktop";
import brandLogo from "./assets/brand/quantfalcon-mark.png";
import { tr } from "./i18n";
import {
  createDesktopShell,
  MAIN_WINDOW_ID,
  type DesktopHost,
  type WindowHandle,
} from "./desktop-shell";

let mainWindow: WindowHandle | null = null;

export function setMainWindow(window: WindowHandle | null): void {
  mainWindow = window;
}

const host: DesktopHost = {
  setQuitMode: (mode) => Application.setQuitMode(mode),
  onReopen: (listener) => {
    Application.on("reopen", listener);
  },
  onSecondInstance: (listener) => {
    Application.on("secondInstance", listener);
  },
  quit: () => Application.quit(),
  window: (id) => {
    if (id === MAIN_WINDOW_ID && mainWindow) return mainWindow;
    return Window.get(id) as WindowHandle | null;
  },
};

export const shell = createDesktopShell(host, brandLogo, () => ({
  show: tr("打开 QuantFalcon"),
  quit: tr("退出"),
}));

export function applyTray(): void {
  Tray.set(shell.trayOptions());
}

export function clearTray(): void {
  Tray.set(null);
}

shell.installLifecycle();
