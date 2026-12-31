import type { Concern, DifferenceKind, InstallState, Surface, Transport } from "./types";

/// The words for one way a file differs, as DESIGN.md names them. The CLI prints
/// the same phrases from its own copy of this table, so the two surfaces read
/// alike wherever a reader meets them.
export const DIFFERENCE_WORD: Record<DifferenceKind, string> = {
  content: "content differs",
  line_endings: "line endings only",
  whitespace: "whitespace only",
  mode: "executable bit differs",
  kind: "file where the source has a link",
};

export const TRANSPORT_WORD: Record<Transport, string> = {
  stdio: "stdio",
  http: "http",
  sse: "sse",
  in_process: "in-process",
};

export const SURFACE_WORD: Record<Surface, string> = {
  cli: "CLI",
  desktop: "Desktop",
  ide: "IDE",
};

export const SURFACE_STATE_WORD: Record<InstallState, string> = {
  installed: "installed",
  config_only: "config only",
  not_found: "not found",
};

export const CONCERN_GLYPH: Record<Concern, string> = {
  broken: "✕",
  credentials: "✕",
  attention: "⚠",
  note: "○",
};

export const CONCERN_WORD: Record<Concern, string> = {
  broken: "Broken",
  credentials: "Credentials",
  attention: "Attention",
  note: "Note",
};

/// A count, or the word unknown when the core could not read a source.
export function countWord(count: number | null | undefined, word: string): string {
  if (count === null || count === undefined) return `${word}s unknown`;
  return `${count} ${word}${count === 1 ? "" : "s"}`;
}

export function relativeTime(iso: string): string {
  const then = new Date(iso).getTime();
  // A stamp that does not parse reads as the text it is: "just now" would
  // claim a freshness the snapshot never had.
  if (Number.isNaN(then)) return iso;
  const seconds = Math.max(0, Math.round((Date.now() - then) / 1000));
  if (seconds < 5) return "just now";
  if (seconds < 60) return `${seconds}s ago`;
  const minutes = Math.round(seconds / 60);
  if (minutes < 60) return `${minutes} min ago`;
  const hours = Math.round(minutes / 60);
  if (hours < 24) return `${hours} h ago`;
  return `${Math.round(hours / 24)} d ago`;
}

/// A path short enough for the inspector column: app-support boilerplate is
/// collapsed, and a skill shows the directory it sits in (its name is already
/// on the line above) while an MCP server shows the file it came from.
export function shortPath(path: string, kind: "file" | "dir") {
  const cut = path.lastIndexOf("/");
  const base = kind === "dir" && cut > 0 ? path.slice(0, cut) : path;
  return base.replace(/^~\/Library\/Application Support\//, "~/…/");
}

/// The directory that holds a path, or the path itself when it has no
/// separator. The skills lists group copies by it: the panel showed this
/// parent under every row already, so it is read once instead.
export function parentDir(path: string) {
  const cut = path.lastIndexOf("/");
  return cut > 0 ? path.slice(0, cut) : path;
}

/// The name a narrow column can carry: the first word of the display name.
/// "Claude Code" reads as "Claude" under its mark; the full name stays in the
/// row, the panel and the tooltip.
export function shortName(name: string): string {
  return name.trim().split(/\s+/)[0] ?? name;
}

/// The binary column's path. A macOS app's binary sits inside its bundle, and
/// the bundle is what was installed, so the path stops at `.app`. A CLI and a
/// Linux AppImage are one file already, so they show as they stand. The CLI's
/// `short_binary` keeps the same rule.
export function shortBinary(path: string) {
  const bundle = path.indexOf(".app/");
  return bundle === -1 ? path : path.slice(0, bundle + 4);
}

/// The button names the file manager the shell opens: Finder on macOS, Explorer
/// on Windows, and the containing folder on Linux. `darwin` is matched first
/// because it contains `win`.
export function revealLabel(platform: string): string {
  if (/mac|darwin/i.test(platform)) return "Reveal in Finder";
  if (/win/i.test(platform)) return "Show in Explorer";
  return "Show in folder";
}
