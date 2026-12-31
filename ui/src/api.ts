import { invoke } from "@tauri-apps/api/core";
import type {
  IgnoreRequest,
  IgnoredFinding,
  InstallVerification,
  JournalEntry,
  Plan,
  SkillManifest,
  Snapshot,
  UsageState,
} from "./types";

/// True inside the desktop shell. Tauri 2 sets `__TAURI_INTERNALS__` before the
/// page's own script runs; the app no longer exposes the global API object.
export const inDesktop = () =>
  typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

const tauri = () => (inDesktop() ? invoke : undefined);

/// This run's token out of the URL fragment (`#token=…`). A fragment is never
/// sent to the server, so it does not appear in its request log.
export function takeToken(hash: string): string | null {
  return new URLSearchParams(hash.replace(/^#/, "")).get("token");
}

let serverToken: string | null | undefined;
function token(): string | null {
  if (serverToken !== undefined) return serverToken;
  serverToken = typeof location === "undefined" ? null : takeToken(location.hash);
  return serverToken;
}

/// After the first successful load: take the token out of the address bar, but
/// keep it in memory for the next fetch.
export function dropTokenFromUrl(): void {
  if (token() && typeof history !== "undefined") {
    history.replaceState(null, "", location.pathname + location.search);
  }
}

function authHeaders(extra?: Record<string, string>): Record<string, string> {
  const headers = { ...extra };
  const value = token();
  if (value) headers.Authorization = `Bearer ${value}`;
  return headers;
}

/** A shell refusal or io failure crosses as `{ kind, message | detail }`. */
export function shellMessage(error: unknown): string {
  if (typeof error === "string") return error;
  if (error && typeof error === "object") {
    const candidate = error as { message?: unknown; detail?: unknown };
    if (typeof candidate.message === "string") return candidate.message;
    if (typeof candidate.detail === "string") return candidate.detail;
  }
  return String(error);
}

/// Invoke one desktop command, turning a refusal into an Error the UI already
/// knows how to show. The commands return `{ kind, message }` on failure, not a
/// bare string, so the message is read here once.
export async function invokeShell<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  const invoke = tauri();
  if (!invoke) throw new Error("the desktop shell is not available");
  try {
    return await invoke<T>(cmd, args);
  } catch (error) {
    throw new Error(shellMessage(error));
  }
}

async function getJson<T>(url: string): Promise<T | null> {
  try {
    const response = await fetch(url, {
      headers: authHeaders({ Accept: "application/json" }),
    });
    if (!response.ok) return null;
    return (await response.json()) as T;
  } catch {
    return null;
  }
}

export interface Loaded {
  snapshot: Snapshot;
  /** `empty` is the production fallback: no source answered and no demo ships. */
  source: "tauri" | "server" | "static" | "demo" | "empty";
}

/// `fresh` is the explicit Rescan: it bypasses the shell's snapshot cache.
export async function loadSnapshot(fresh = false): Promise<Loaded> {
  if (tauri()) {
    try {
      const snapshot = await invokeShell<Snapshot>("snapshot", { fresh });
      return { snapshot, source: "tauri" };
    } catch (error) {
      // The shell answered and failed. The HTTP fallbacks below cannot help
      // in the desktop app, and a real scan error must not read as "no data".
      throw new Error(shellMessage(error));
    }
  }

  const served = await getJson<Snapshot>(`/api/snapshot${fresh ? "?fresh=1" : ""}`);
  if (served) {
    dropTokenFromUrl();
    return { snapshot: served, source: "server" };
  }

  const staticSnap = await getJson<Snapshot>("./snapshot.json");
  if (staticSnap) {
    dropTokenFromUrl();
    return { snapshot: staticSnap, source: "static" };
  }

  // Sample data is a development aid and is not in the production bundle, so a
  // static host with nothing to read says so instead of inventing a machine.
  if (import.meta.env.DEV) {
    const { demoSnapshot } = await import("./demo");
    return { snapshot: demoSnapshot(), source: "demo" };
  }
  return { snapshot: emptySnapshot(), source: "empty" };
}

/// The honest shape when no source answered: zeroed counters, no rows, and a
/// host name the rail shows as such.
export function emptySnapshot(): Snapshot {
  return {
    schema: 1,
    generated_at: new Date().toISOString(),
    host: "no data source",
    duration_ms: 0,
    counters: {
      agents: 0,
      agents_installed: 0,
      agents_cli: 0,
      agents_desktop: 0,
      agents_orchestrators: 0,
      mcp_servers: 0,
      mcp_declarations: 0,
      model_providers: 0,
      provider_declarations: 0,
      skills: 0,
      findings: 0,
      ignored: 0,
      broken: 0,
      credentials: 0,
      attention: 0,
      notes: 0,
    },
    agents: [],
    mcp: [],
    providers: [],
    skills: [],
    built_in_skills: [],
    plugins: [],
    hooks: [],
    findings: [],
    ignored_findings: [],
    probes: [],
    usage: { available: false, by_agent: {} },
  };
}

/// Add the one fact the core snapshot cannot carry: whether Agents View watches
/// an agent at all. Counts stay as the core computed them, beside the findings
/// those same counts produced. Replacing them here would let the rows disagree
/// with `atb doctor`.
export function mergeUsage(snapshot: Snapshot, usage: UsageState): Snapshot {
  const monitored = usage.monitored ? new Set(usage.monitored) : null;
  const agents = snapshot.agents.map((agent) =>
    monitored ? { ...agent, monitored: monitored.has(agent.id) } : agent,
  );
  return { ...snapshot, agents, usage };
}

async function postJson<T>(url: string, body: unknown): Promise<T> {
  const response = await fetch(url, {
    method: "POST",
    headers: authHeaders({ "Content-Type": "application/json" }),
    body: JSON.stringify(body),
  });
  if (!response.ok) {
    // The server explains refusals (a non-loopback endpoint, a read-only
    // server); show that instead of a bare status code.
    const detail = await response
      .json()
      .then((payload: { error?: string }) => payload.error)
      .catch(() => undefined);
    throw new Error(detail ?? `${url} returned ${response.status}`);
  }
  return (await response.json()) as T;
}

/// The file the row shows goes with the request: a server declared twice for one
/// agent can only be planned against the file the user pressed. The core refuses
/// an ambiguous request rather than picking the first row.
export async function planMcpToggle(
  agent: string,
  name: string,
  file: string | undefined,
  enabled: boolean,
): Promise<Plan> {
  if (tauri()) {
    return invokeShell<Plan>("mcp_plan", { request: { agent, name, file, enabled } });
  }
  return postJson<Plan>("/api/mcp/plan", { agent, name, file, enabled });
}

/// Plan the removal of one agent's entry for a server. The preview is the same
/// diff sheet a toggle uses, so nothing is written before the user applies it.
export async function planMcpDelete(
  agent: string,
  name: string,
  file: string | undefined,
): Promise<Plan> {
  if (tauri()) {
    return invokeShell<Plan>("mcp_delete_plan", { request: { agent, name, file } });
  }
  return postJson<Plan>("/api/mcp/delete", { agent, name, file });
}

/// Plan the removal of one skill file and every symlink that points at it. The
/// preview lists each path, so the sheet shows the whole change.
export async function planSkillDelete(path: string): Promise<Plan> {
  if (tauri()) {
    return invokeShell<Plan>("skill_delete_plan", { request: { path } });
  }
  return postJson<Plan>("/api/skills/delete", { path });
}

/// Plan the removal of one symlink; the file it points at stays.
export async function planSkillUnlink(path: string): Promise<Plan> {
  if (tauri()) {
    return invokeShell<Plan>("skill_unlink_plan", { request: { path } });
  }
  return postJson<Plan>("/api/skills/unlink", { path });
}

/// One skill's SKILL.md: the core reads it and the sheet renders it. The UI
/// never opens a file itself.
export async function loadSkillManifest(path: string): Promise<SkillManifest> {
  if (tauri()) {
    return invokeShell<SkillManifest>("skill_manifest", { request: { path } });
  }
  return postJson<SkillManifest>("/api/skills/manifest", { path });
}

/// Check one skill against the upstream tree its record names. The core does
/// the network read; the UI only shows the answer. Never called by a scan.
export async function verifySkill(path: string): Promise<InstallVerification> {
  if (tauri()) {
    return invokeShell<InstallVerification>("skill_verify", { request: { path } });
  }
  return postJson<InstallVerification>("/api/skills/verify", { path });
}

/// The contract is `atb_core::write::AppliedView`: the same four keys on the
/// server and the desktop shell. Types are not generated, so a core change
/// must be mirrored here.
export interface Applied {
  applied: boolean;
  id: string;
  target: string;
  backup: string;
}

export async function applyPlan(planId: string): Promise<Applied> {
  if (tauri()) {
    return invokeShell<Applied>("mcp_apply", { request: { id: planId } });
  }
  return postJson<Applied>("/api/mcp/apply", { id: planId });
}

/// Every reversible write this machine has applied, newest last.
export async function loadJournal(): Promise<JournalEntry[]> {
  if (tauri()) return invokeShell<JournalEntry[]>("journal");
  return postJson<JournalEntry[]>("/api/journal", {});
}

/// Restore one applied plan, or the newest when no id is given. Returns how
/// many plans were restored: 0 means the id was spent or unknown.
export async function undoWrite(id?: string): Promise<number> {
  if (tauri()) return invokeShell<number>("undo_write", { id });
  return postJson<number>("/api/undo", { id });
}

export interface AppConfig {
  /** Absent when nothing is set, so the probe uses the daemon's own record. */
  agentsview_url: string | null;
  /** Whether a token is stored; the token itself is never sent to a client. */
  agentsview_token_set: boolean;
  default_url: string;
  config_file: string;
  token_file: string;
}

/** Null when no local server or desktop shell can read/write the config. */
export async function loadConfig(): Promise<AppConfig | null> {
  if (tauri()) {
    try {
      return await invokeShell<AppConfig>("config");
    } catch {
      return null;
    }
  }
  return getJson<AppConfig>("/api/config");
}

/// Start the Agents View daemon. Only the Usage panel's explicit button calls
/// this; the core owns the command line on both shells.
export async function startAgentsView(): Promise<void> {
  if (tauri()) {
    await invokeShell<void>("start_agents_view");
    return;
  }
  await postJson<{ started: boolean }>("/api/usage/start", {});
}

/// `agentsviewToken` absent leaves the stored token alone; an empty string
/// clears it. The token is write-only: the reply only says whether one is set.
export async function saveConfig(
  agentsviewUrl: string | null,
  agentsviewToken?: string,
): Promise<AppConfig> {
  const request: { agentsview_url: string | null; agentsview_token?: string } = {
    agentsview_url: agentsviewUrl,
  };
  if (agentsviewToken !== undefined) request.agentsview_token = agentsviewToken;
  if (tauri()) {
    return invokeShell<AppConfig>("save_config", { request });
  }
  return postJson<AppConfig>("/api/config", request);
}

/// Mark one finding ignored or restore it. The reply is the new store.
export async function setFindingIgnored(
  request: IgnoreRequest,
): Promise<IgnoredFinding[]> {
  if (tauri()) {
    return invokeShell<IgnoredFinding[]>("ignore_finding", { request });
  }
  return postJson<IgnoredFinding[]>("/api/findings/ignore", request);
}
