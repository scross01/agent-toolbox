import type { Agent, Plan, Skill, Snapshot, UsageState } from "./types";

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
  source: "tauri" | "server" | "static" | "demo";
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

  return { snapshot: demo(), source: "demo", startedAt };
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

export async function planMcpToggle(
  agent: string,
  name: string,
  enabled: boolean,
): Promise<Plan> {
  if (tauri()) {
    return invokeShell<Plan>("mcp_plan", { agent, name, enabled });
  }
  return postJson<Plan>("/api/mcp/plan", { agent, name, enabled });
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

/** Used only when nothing else is reachable; clearly labelled in the UI. */
function demo(): Snapshot {
  const agents = [
    ["claude", "Claude Code", "installed", 2, 9, 4],
    ["codex", "Codex", "installed", 6, 23, 29],
    ["opencode", "OpenCode", "installed", 5, 0, 268],
    ["kilo", "Kilo", "installed", 0, 3, 235],
    ["cursor", "Cursor", "installed", 3, 23, 0],
    ["vibe", "Mistral Vibe", "installed", 0, 7, 8],
    ["poolside", "Poolside", "config_only", 0, 0, 9],
  ] as const;

  return {
    schema: 1,
    generated_at: new Date().toISOString(),
    host: "sample data",
    duration_ms: 0,
    counters: {
      agents: agents.length,
      agents_installed: 6,
      agents_cli: 5,
      agents_desktop: 2,
      mcp_servers: 7,
      mcp_declarations: 7,
      skills: 6,
      findings: 4,
      blockers: 1,
      attention: 2,
      notes: 1,
    },
    agents: agents.map(([id, name, state, mcp_servers, skills, sessions]) => ({
      id,
      name,
      kind: "cli" as const,
      state: state as "installed" | "config_only",
      roots: [],
      surfaces: [
        {
          surface: "cli" as const,
          state: state as "installed" | "config_only",
          roots: [],
        },
      ],
      mcp_servers,
      skills,
      mcp_shared: 0,
      skills_shared: 0,
      sessions,
    })),
    mcp: [
      { name: "context7", agent: "claude", transport: "http" as const, args: [], env: {}, url: "https://mcp.context7.com/mcp", headers: { Authorization: "⟨redacted⟩" }, enabled: true, source: { file: "~/.claude.json", line: 479 }, writable: true, redacted: ["headers.Authorization"] },
      { name: "context7", agent: "codex", transport: "http" as const, args: [], env: {}, url: "https://mcp.context7.com/mcp", headers: {}, enabled: true, source: { file: "~/.codex/config.toml", line: 80 }, writable: true, redacted: [] },
      { name: "firecrawl", agent: "codex", transport: "http" as const, args: [], env: {}, url: "https://mcp.firecrawl.dev/v2/mcp", headers: {}, enabled: true, source: { file: "~/.codex/config.toml", line: 86 }, writable: true, redacted: [] },
      { name: "solidcraft", agent: "codex", transport: "stdio" as const, command: "solidcraft-cli", args: ["mcp"], env: {}, headers: {}, enabled: true, source: { file: "~/.codex/config.toml", line: 90 }, writable: true, redacted: [] },
      { name: "solidcraft", agent: "cursor", transport: "stdio" as const, command: "solidcraft-cli", args: ["mcp"], env: {}, headers: {}, enabled: false, source: { file: "~/.cursor/mcp.json", line: 3 }, writable: true, redacted: [] },
      { name: "node_repl", agent: "codex", transport: "stdio" as const, command: "node_repl", args: [], env: {}, headers: {}, enabled: true, source: { file: "~/.codex/config.toml", line: 50 }, writable: true, redacted: [] },
      { name: "posthog", agent: "opencode", transport: "http" as const, args: [], env: {}, url: "https://mcp.posthog.com/sse", headers: {}, enabled: true, source: { file: "~/.config/opencode/opencode.json", line: 12 }, writable: true, redacted: [] },
    ],
    // `satisfies Skill[]` is the drift guard: every literal below is checked
    // against the model the core produces, including a copy's `place` / `broken`
    // pair, so a flag the core drops fails `npm run build` instead of lingering
    // here.
    skills: [
      { name: "impeccable", description: "Design and critique frontend interfaces.", state: "shared", agents: ["claude", "codex", "zcode"], owners: ["claude"], copies: [{ dir: "~/.claude/skills/impeccable", real_path: "~/.agents/skills/impeccable", hash: "a", agents: ["claude"], owners: ["claude"], is_symlink: true, place: "hub", valid: true }], bytes: 41992, lines: 120 },
      { name: "context7-mcp", description: "Look up library documentation.", state: "duplicate", agents: ["codex"], owners: ["codex"], copies: [{ dir: "~/.agents/skills/context7-mcp", real_path: "~/.agents/skills/context7-mcp", hash: "b", agents: ["codex"], owners: ["codex"], is_symlink: false, place: "hub", valid: true }, { dir: "~/.codex/skills/context7-mcp", real_path: "~/.codex/skills/context7-mcp", hash: "b", agents: ["codex"], owners: ["codex"], is_symlink: false, place: "config", valid: true }], bytes: 3200, lines: 60 },
      { name: "tabletop", description: "Parse space-aligned CLI tables.", state: "drift", agents: ["codex", "vibe"], owners: ["codex", "vibe"], copies: [{ dir: "~/.agents/skills/tabletop", real_path: "~/.agents/skills/tabletop", hash: "c", agents: ["codex"], owners: ["codex"], is_symlink: false, place: "hub", valid: true }, { dir: "~/.vibe/skills/tabletop", real_path: "~/.vibe/skills/tabletop", hash: "d", agents: ["vibe"], owners: ["vibe"], is_symlink: false, place: "config", valid: true }], bytes: 8000, lines: 140 },
      { name: "agent-toolbox-invariants", description: "Binding invariants for this repository.", state: "shared", agents: ["claude", "codex"], owners: ["claude"], copies: [{ dir: ".claude/skills/agent-toolbox-invariants", real_path: ".agents/skills/agent-toolbox-invariants", hash: "e", agents: ["claude"], owners: ["claude"], is_symlink: true, place: "hub", valid: true }], bytes: 8939, lines: 190 },
      // A skill an app has switched off in its own settings: the copy is
      // installed and counted, so the demo must show the `off in app` stamp.
      { name: "openhue", description: "Control Philips Hue lights, scenes, rooms via the OpenHue CLI.", state: "single", agents: ["codex"], owners: ["codex"], disabled_in: ["codex"], copies: [{ dir: "~/.codex/skills/openhue", real_path: "~/.codex/skills/openhue", hash: "f", agents: ["codex"], owners: ["codex"], is_symlink: false, place: "config", valid: true, disabled: true }], bytes: 2140, lines: 52 },
      { name: "handoff", description: "Unused.", state: "single", agents: ["kilo"], owners: ["kilo"], copies: [{ dir: "~/.kilocode/skills/handoff", real_path: "~/.kilocode/skills/handoff", hash: "", agents: ["kilo"], owners: ["kilo"], is_symlink: true, broken: true, valid: false, problem: "does not resolve" }], bytes: 0, lines: 0 },
    ] satisfies Skill[],
    findings: [
      { severity: "blocker" as const, kind: "secret_in_plaintext" as const, title: "context7 holds a plaintext credential", detail: "headers.Authorization in ~/.codex/config.toml. The value is redacted everywhere Agent Toolbox reports it.", evidence: { file: "~/.codex/config.toml", line: 80 } },
      { severity: "attention" as const, kind: "skill_drift" as const, title: "skill `tabletop` has diverged across agents", detail: "2 distinct copies with different content.", evidence: { file: "~/.agents/skills/tabletop" } },
      { severity: "attention" as const, kind: "mcp_divergent" as const, title: "solidcraft is defined differently across agents", detail: "Defined by codex, cursor; differs in command.", evidence: { file: "~/.codex/config.toml", line: 90 } },
      { severity: "note" as const, kind: "unused_agent" as const, title: "Cursor is installed but has no recorded sessions", detail: "No sessions appear in Agents View for this agent.", evidence: { file: "Cursor" } },
    ],
    probes: [
      { path: "~/.claude.json", label: "Claude Code", result: "found" as const },
      { path: "~/.codex/config.toml", label: "Codex", result: "found" as const },
      { path: "~/.cursor/mcp.json", label: "Cursor", result: "found" as const },
      { path: "~/.kilo/kilo.json", label: "Kilo", result: "absent" as const },
    ],
    usage: {
      available: true,
      endpoint: "http://127.0.0.1:8081",
      path: "~/.agentsview",
      by_agent: {
        claude: { sessions: 4, tokens: 0, cost_usd: 0 },
        codex: { sessions: 29, tokens: 0, cost_usd: 0 },
        opencode: { sessions: 268, tokens: 0, cost_usd: 0 },
      },
    },
  };
}
