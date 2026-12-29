import type { TrayOptions } from "nsh/desktop";

/** The part of a window's state the shell acts on. */
export interface WindowStateLike {
  minimized: boolean;
  visible: boolean;
  focused?: boolean;
}

/** What the shell needs of an app window (`nsh/desktop` `WindowRef`). */
export interface WindowHandle {
  state(): WindowStateLike | null;
  show(): void;
  hide(): void;
  focus(): void;
  restore(): void;
}

/** The desktop services the shell drives; tests substitute a fake host. */
export interface DesktopHost {
  setQuitMode(mode: "explicit"): void;
  onReopen(listener: () => void): void;
  onSecondInstance(listener: () => void): void;
  quit(): void;
  window(id: string): WindowHandle | null;
}

export interface TrayLabels {
  show: string;
  quit: string;
}

export const MAIN_WINDOW_ID = "main";
export const STARTUP_WINDOW_ID = "startup";

/**
 * Brings `window` back on screen: restores it when minimized, shows it when
 * hidden, then focuses it.
 */
export function showWindow(window: WindowHandle | null): boolean {
  if (!window) return false;
  const state = window.state();
  if (!state) return false;
  if (state.minimized) window.restore();
  else if (!state.visible) window.show();
  window.focus();
  return true;
}

/**
 * Hides `window` (to the tray). A hidden or not yet open window is left as
 * it is.
 */
export function hideWindow(window: WindowHandle | null): boolean {
  if (!window) return false;
  const state = window.state();
  if (!state || (!state.visible && !state.minimized)) return false;
  window.hide();
  return true;
}

export function buildTrayOptions(
  icon: TrayOptions["icon"],
  labels: TrayLabels,
  actions: { show: () => void; quit: () => void },
): TrayOptions {
  return {
    icon,
    tooltip: "QuantFalcon",
    menu: [
      { label: labels.show, onSelect: actions.show },
      null,
      { label: labels.quit, onSelect: actions.quit },
    ],
    onClick: actions.show,
  };
}

export interface DesktopShell {
  /** Restores the main window, or the startup window before it opens. */
  showMainWindow(): boolean;
  /** Hides the main window (or the startup window) to the tray. */
  hideMainWindow(): boolean;
  trayOptions(): TrayOptions;
  /** Keeps the app running with its windows closed, and restores them on
   * a Dock/taskbar reopen or a second launch. */
  installLifecycle(): void;
}

export function createDesktopShell(
  host: DesktopHost,
  icon: TrayOptions["icon"],
  labels: () => TrayLabels,
): DesktopShell {
  const primaryWindow = (): WindowHandle | null =>
    host.window(MAIN_WINDOW_ID) ?? host.window(STARTUP_WINDOW_ID);

  const showMainWindow = (): boolean => showWindow(primaryWindow());
  const hideMainWindow = (): boolean => hideWindow(primaryWindow());
  const trayOptions = (): TrayOptions =>
    buildTrayOptions(icon, labels(), {
      show: () => {
        showMainWindow();
      },
      quit: () => host.quit(),
    });

  const installLifecycle = (): void => {
    host.setQuitMode("explicit");
    host.onReopen(() => {
      showMainWindow();
    });
    host.onSecondInstance(() => {
      showMainWindow();
    });
  };

  return { showMainWindow, hideMainWindow, trayOptions, installLifecycle };
}
