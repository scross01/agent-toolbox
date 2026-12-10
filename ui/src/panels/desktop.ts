import { revealLabel } from "../format";

/// The file manager has a different name on each platform, and the shell opens
/// the one this build runs on.
export const REVEAL_LABEL = revealLabel(navigator.platform || navigator.userAgent);

/// The desktop shell's own commands, when this build runs inside Tauri. The
/// browser build has no file manager to open, so the two buttons are absent.
export const desktopInvoke = window.__TAURI__?.core?.invoke;

/// Open a path in the desktop's file manager (`reveal`) or its default app
/// (`edit`). The shell refuses a path that is not absolute or does not exist.
export function openOnDisk(command: "reveal" | "edit", path: string) {
  void desktopInvoke?.(command, { path }).catch((error) => {
    console.error("Agent Toolbox could not open", path, error);
  });
}
