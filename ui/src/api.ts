import type {
  Agent,
  InstallVerification,
  Plan,
  SkillManifest,
  Snapshot,
  UsageState,
} from "./types";

declare global {
  interface Window {
    __TAURI__?: {
      core?: { invoke: <T>(cmd: string, args?: Record<string, unknown>) => Promise<T> };
    };
  }
}

const tauri = () => window.__TAURI__?.core?.invoke;

/** A shell refusal or io failure crosses as `{ kind, message | detail }`. */
function shellMessage(error: unknown): string {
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
async function invokeShell<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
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
    const response = await fetch(url, { headers: { Accept: "application/json" } });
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
  startedAt: number;
}

export async function loadSnapshot(): Promise<Loaded> {
  const startedAt = performance.now();
  if (tauri()) {
    try {
      const snapshot = await invokeShell<Snapshot>("snapshot");
      return { snapshot, source: "tauri", startedAt };
    } catch {
      /* fall through to HTTP */
    }
  }

  const served = await getJson<Snapshot>("/api/snapshot");
  if (served) return { snapshot: served, source: "server", startedAt };

  const staticSnap = await getJson<Snapshot>("./snapshot.json");
  if (staticSnap) return { snapshot: staticSnap, source: "static", startedAt };

  // Sample data is a development aid and is not in the production bundle, so a
  // static host with nothing to read says so instead of inventing a machine.
  if (import.meta.env.DEV) {
    const { demoSnapshot } = await import("./demo");
    return { snapshot: demoSnapshot(), source: "demo", startedAt };
  }
  return { snapshot: emptySnapshot(), source: "empty", startedAt };
}

/// The honest shape when no source answered: zeroed counters, no rows, and a
/// host name the rail shows as such.
function emptySnapshot(): Snapshot {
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
      mcp_servers: 0,
      mcp_declarations: 0,
      skills: 0,
      findings: 0,
      blockers: 0,
      attention: 0,
      notes: 0,
    },
    agents: [],
    mcp: [],
    skills: [],
    findings: [],
    probes: [],
  };
}

/// Usage is its own request: the snapshot renders first, and this fills in when
/// Agents View answers. A request that could not be made resolves to an
/// unavailable state, never to null: null left the destination stuck on
/// "reading Agents View…" with no cause and no retry.
export async function loadUsage(): Promise<UsageState> {
  if (tauri()) {
    try {
      return await invokeShell<UsageState>("usage");
    } catch (error) {
      return unreachableUsage(`the desktop shell could not read Agents View: ${String(error)}`);
    }
  }
  const served = await getJson<UsageState>("/api/usage");
  return served ?? unreachableUsage("could not reach the local server (GET /api/usage)");
}

/// The state to render when no local source could answer. The core is the
/// authority on causes whenever it can answer; here it could not be asked, so
/// the cause is the closest one and the detail names what failed.
function unreachableUsage(detail: string): UsageState {
  return { available: false, cause: "daemon_not_running", detail, by_agent: {} };
}

/// The fleet session total, or null when any agent the daemon reports has no
/// count: an unknown added as zero is a wrong number, not a small one.
export function sessionTotal(usage: UsageState, agents: Agent[]): number | null {
  const reported = agents.filter((agent) => usage.by_agent[agent.id] !== undefined);
  if (reported.length === 0) return null;
  if (!reported.every((agent) => agent.sessions !== undefined)) return null;
  return reported.reduce((sum, agent) => sum + (agent.sessions ?? 0), 0);
}

/// Fold a usage response back into the snapshot so every destination reads one
/// shape. The snapshot itself never carried this data.
export function mergeUsage(snapshot: Snapshot, usage: UsageState): Snapshot {
  const monitored = usage.monitored ? new Set(usage.monitored) : null;
  const agents = snapshot.agents.map((agent) => {
    const entry = usage.by_agent[agent.id];
    const merged: Agent = monitored ? { ...agent, monitored: monitored.has(agent.id) } : agent;
    // Spread, not a field list: a field the core adds later must not vanish at
    // this boundary.
    return entry ? { ...merged, ...entry } : merged;
  });
  return { ...snapshot, agents, usage };
}

async function postJson<T>(url: string, body: unknown): Promise<T> {
  const response = await fetch(url, {
    method: "POST",
    headers: { "Content-Type": "application/json" },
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
    return invokeShell<Plan>("mcp_plan", { agent, name, file, enabled });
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
    return invokeShell<Plan>("mcp_delete_plan", { agent, name, file });
  }
  return postJson<Plan>("/api/mcp/delete", { agent, name, file });
}

/// Plan the removal of one skill file and every symlink that points at it. The
/// preview lists each path, so the sheet shows the whole change.
export async function planSkillDelete(path: string): Promise<Plan> {
  if (tauri()) {
    return invokeShell<Plan>("skill_delete_plan", { path });
  }
  return postJson<Plan>("/api/skills/delete", { path });
}

/// Plan the removal of one symlink; the file it points at stays.
export async function planSkillUnlink(path: string): Promise<Plan> {
  if (tauri()) {
    return invokeShell<Plan>("skill_unlink_plan", { path });
  }
  return postJson<Plan>("/api/skills/unlink", { path });
}

/// One skill's SKILL.md: the core reads it and the sheet renders it. The UI
/// never opens a file itself.
export async function loadSkillManifest(path: string): Promise<SkillManifest> {
  if (tauri()) {
    return invokeShell<SkillManifest>("skill_manifest", { path });
  }
  return postJson<SkillManifest>("/api/skills/manifest", { path });
}

/// Check one skill against the upstream tree its record names. The core does
/// the network read; the UI only shows the answer. Never called by a scan.
export async function verifySkill(path: string): Promise<InstallVerification> {
  if (tauri()) {
    return invokeShell<InstallVerification>("skill_verify", { path });
  }
  return postJson<InstallVerification>("/api/skills/verify", { path });
}

export interface Applied {
  applied: boolean;
  id: string;
  target: string;
  backup: string;
}

export async function applyPlan(planId: string): Promise<Applied> {
  if (tauri()) {
    return invokeShell<Applied>("mcp_apply", { id: planId });
  }
  return postJson<Applied>("/api/mcp/apply", { id: planId });
}

export interface AppConfig {
  /** Absent when nothing is set, so the probe uses the daemon's own record. */
  agentsview_url: string | null;
  default_url: string;
  config_file: string;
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

export async function saveConfig(agentsviewUrl: string | null): Promise<AppConfig> {
  if (tauri()) {
    return invokeShell<AppConfig>("save_config", { url: agentsviewUrl });
  }
  return postJson<AppConfig>("/api/config", { agentsview_url: agentsviewUrl });
}
