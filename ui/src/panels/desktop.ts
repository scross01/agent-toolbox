import { shellMessage } from "../api";
import { revealLabel } from "../format";

/// The file manager has a different name on each platform, and the shell opens
/// the one this build runs on.
export const REVEAL_LABEL = revealLabel(navigator.platform || navigator.userAgent);

/// The desktop shell's own commands, when this build runs inside Tauri. The
/// browser build has no file manager to open, so the two buttons are absent.
export const desktopInvoke = window.__TAURI__?.core?.invoke;

/// Open a path in the desktop's file manager (`reveal`) or its default app
/// (`edit`). The shell refuses a path that is not absolute or does not exist;
/// the caller shows that error instead of leaving it in the console.
export async function openOnDisk(command: "reveal" | "edit", path: string): Promise<void> {
  const invoke = desktopInvoke;
  if (!invoke) return;
  try {
    await invoke(command, { path });
  } catch (error) {
    throw new Error(shellMessage(error));
  }
}
