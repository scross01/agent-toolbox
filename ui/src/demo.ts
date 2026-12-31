import type { Hook, Plugin, Skill, Snapshot } from "./types";

/// The sample machine, used only in development when nothing else answers. Kept
/// out of the production bundle: a static host with no snapshot must show "no
/// data", never invented rows.
export function demoSnapshot(): Snapshot {
  const agents = [
    ["claude", "Claude Code", "installed", 2, 9, 4],
    ["codex", "Codex", "installed", 6, 23, 29],
    ["opencode", "OpenCode", "installed", 5, 0, 268],
    ["kilo", "Kilo", "installed", 0, 3, 235],
    ["cursor", "Cursor", "installed", 3, 23, 0],
    ["vibe", "Mistral Vibe", "installed", 0, 7, 8],
    ["poolside", "Poolside", "config_only", 0, 0, 9],
    // Two orchestrators so the sample machine shows the role stamps, the Runs
    // column and the no-own-list dashes: one pure, one dual with a configured
    // host and a capable host.
    ["codenomad", "CodeNomad", "installed", 0, 0, 0],
    ["paseo", "Paseo", "installed", 0, 0, 0],
  ] as const;

  // Read-only extension points. A plugin name that would be a credential is
  // shown redacted, as the core reports it; hooks are presence rows only.
  const plugins: Plugin[] = [
    { name: "context7", agent: "claude", marketplace: "claude-plugins", enabled: true, source: { file: "~/.claude/settings.json" }, redacted: [] },
    { name: "impeccable", agent: "claude", marketplace: "claude-plugins", enabled: false, source: { file: "~/.claude/settings.json" }, redacted: [] },
    { name: "pdf", agent: "codex", marketplace: "openai-bundled", enabled: true, source: { file: "~/.codex/config.toml" }, redacted: [] },
    { name: "vibeguard", agent: "opencode", marketplace: "1.2.0", enabled: true, source: { file: "~/.config/opencode/opencode.json" }, redacted: [] },
  ];
  const hooks: Hook[] = [
    { agent: "claude", event: "SessionStart", source: { file: "~/.claude/settings.json" } },
    { agent: "claude", event: "Stop", enabled: false, source: { file: "~/.claude/settings.json" } },
    { agent: "codex", event: "beforeShellExecution", source: { file: "~/.codex/hooks.json" } },
  ];

  // The one ignored row: declared once so the store beside the findings is
  // derived from it rather than retyped.
  const ignoredFinding = {
    id: "F-1a2b3c05",
    severity: "note" as const,
    concern: "note" as const,
    kind: "unused_agent" as const,
    category: "agent" as const,
    also_in: [],
    target: { kind: "agent" as const, id: "cursor" },
    title: "Cursor has no recorded sessions",
    detail: "No sessions appear in Agents View for this agent.",
    evidence: { file: "Cursor" },
    ignored: true,
  };

  // The rows are written once and every counter is derived from them: a
  // hand-written total beside a hand-written row is how they drift apart.
  const rows: Omit<Snapshot, "counters"> = {
    schema: 1,
    generated_at: new Date().toISOString(),
    host: "sample data",
    duration_ms: 0,
    agents: agents.map(([id, name, state, mcp_servers, skills, sessions]) => {
      const orchestrator = id === "codenomad" || id === "paseo";
      const dual = id === "paseo";
      return {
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
        model_providers:
          id === "codex" ? 2 : id === "opencode" ? 2 : id === "claude" || id === "vibe" ? 1 : 0,
        skills,
        plugins: plugins.filter((entry) => entry.agent === id).length,
        hooks: hooks.filter((entry) => entry.agent === id).length,
        mcp_shared: 0,
        skills_shared: 0,
        sessions,
        ...(orchestrator
          ? {
              roles: (dual ? ["harness", "orchestrator"] : ["orchestrator"]) as (
                | "harness"
                | "orchestrator"
              )[],
              hosts: dual
                ? [
                    {
                      agent: "opencode",
                      state: "configured" as const,
                      source: { file: "~/.paseo/config.json", line: 6 },
                    },
                    { agent: "claude", state: "capable" as const },
                  ]
                : [
                    {
                      agent: "opencode",
                      state: "configured" as const,
                      source: { file: "~/.config/codenomad/config.yaml", line: 2 },
                    },
                  ],
              no_own_counts: (dual
                ? ["providers", "skills", "mcp", "hooks"]
                : ["providers", "skills", "mcp", "plugins", "hooks"]) as (
                | "providers"
                | "skills"
                | "mcp"
                | "plugins"
                | "hooks"
              )[],
            }
          : {}),
      };
    }),
    mcp: [
      { name: "context7", id: "remote:demo-context7", display_name: "context7", subtitle: "mcp.context7.com/mcp", agent: "claude", transport: "http" as const, args: [], env: {}, url: "https://mcp.context7.com/mcp", headers: { Authorization: "⟨redacted⟩" }, enabled: true, source: { file: "~/.claude.json", line: 479 }, writable: true, snippet: "{\"context7\":{\"url\":\"https://mcp.context7.com/mcp\",\"headers\":{\"Authorization\":\"⟨redacted⟩\"}}}", redacted: ["headers.Authorization"] },
      { name: "context7", id: "remote:demo-context7", display_name: "context7", subtitle: "mcp.context7.com/mcp", agent: "codex", transport: "http" as const, args: [], env: {}, url: "https://mcp.context7.com/mcp", headers: {}, enabled: true, source: { file: "~/.codex/config.toml", line: 80 }, writable: true, snippet: "[mcp_servers.context7]\nurl = \"https://mcp.context7.com/mcp\"", redacted: [] },
      { name: "firecrawl", id: "remote:demo-firecrawl", display_name: "firecrawl", subtitle: "mcp.firecrawl.dev/v2/mcp", agent: "codex", transport: "http" as const, args: [], env: {}, url: "https://mcp.firecrawl.dev/v2/mcp", headers: {}, enabled: true, source: { file: "~/.codex/config.toml", line: 86 }, writable: true, snippet: "[mcp_servers.firecrawl]\nurl = \"https://mcp.firecrawl.dev/v2/mcp\"", redacted: [] },
      { name: "solidcraft", id: "stdio:demo-solidcraft", display_name: "solidcraft", subtitle: "solidcraft-cli", agent: "codex", transport: "stdio" as const, command: "solidcraft-cli", args: ["mcp"], env: {}, headers: {}, enabled: true, source: { file: "~/.codex/config.toml", line: 90 }, writable: true, snippet: "[mcp_servers.solidcraft]\ncommand = \"solidcraft-cli\"\nargs = [\"mcp\"]", redacted: [] },
      { name: "solidcraft", id: "stdio:demo-solidcraft", display_name: "solidcraft", subtitle: "solidcraft-cli", agent: "cursor", transport: "stdio" as const, command: "solidcraft-cli", args: ["mcp"], env: {}, headers: {}, enabled: false, source: { file: "~/.cursor/mcp.json", line: 3 }, writable: true, snippet: "{\"solidcraft\":{\"command\":\"solidcraft-cli\",\"args\":[\"mcp\"],\"enabled\":false}}", redacted: [] },
      { name: "node_repl", id: "stdio:demo-node_repl", display_name: "node_repl", subtitle: "node_repl", agent: "codex", transport: "stdio" as const, command: "node_repl", args: [], env: {}, headers: {}, enabled: true, source: { file: "~/.codex/config.toml", line: 50 }, writable: true, snippet: "[mcp_servers.node_repl]\ncommand = \"node_repl\"", redacted: [] },
      { name: "posthog", id: "remote:demo-posthog", display_name: "posthog", subtitle: "mcp.posthog.com/sse", agent: "opencode", transport: "http" as const, args: [], env: {}, url: "https://mcp.posthog.com/sse", headers: {}, enabled: true, source: { file: "~/.config/opencode/opencode.json", line: 12 }, writable: true, snippet: "{\"posthog\":{\"type\":\"remote\",\"url\":\"https://mcp.posthog.com/sse\"}}", redacted: [] },
    ],
    providers: [
      {
        key: "https://api.openai.com",
        endpoint: "https://api.openai.com",
        name: "OpenAI",
        agents: ["codex"],
        declarations: [
          { agent: "codex", name: "OpenAI", endpoint: "https://api.openai.com", auth: "oauth" as const, active: true, source: { file: "~/.codex/config.toml", line: 1 }, snippet: "model = \"gpt-5.5\"", redacted: [] },
        ],
      },
      {
        key: "https://api.anthropic.com",
        endpoint: "https://api.anthropic.com",
        name: "Anthropic",
        agents: ["claude"],
        declarations: [
          { agent: "claude", name: "Anthropic", endpoint: "https://api.anthropic.com", auth: "oauth" as const, active: true, source: { file: "~/.claude.json", line: 40 }, snippet: "\"oauthAccount\":", redacted: [] },
        ],
      },
      {
        key: "https://llm.corp.example",
        endpoint: "https://llm.corp.example",
        name: "Corp",
        agents: ["codex", "opencode"],
        declarations: [
          { agent: "codex", name: "Corp", endpoint: "https://llm.corp.example", auth: "env_key" as const, auth_ref: "CORP_KEY", active: false, source: { file: "~/.codex/config.toml", line: 5 }, snippet: "[model_providers.corp]\nbase_url = \"https://llm.corp.example/v1\"\nenv_key = \"CORP_KEY\"", redacted: [] },
          { agent: "opencode", name: "Corp", endpoint: "https://llm.corp.example", auth: "env_key" as const, auth_ref: "CORP_KEY", active: false, source: { file: "~/.config/opencode/opencode.json", line: 3 }, snippet: "\"corp\": { \"options\": { \"baseURL\": \"https://llm.corp.example/v1\" } }", redacted: [] },
        ],
      },
      {
        key: "http://127.0.0.1:11434",
        endpoint: "http://127.0.0.1:11434",
        name: "Ollama",
        agents: ["opencode"],
        declarations: [
          { agent: "opencode", name: "Ollama", endpoint: "http://127.0.0.1:11434", auth: "none" as const, active: false, source: { file: "~/.local/share/opencode/auth.json", line: 2 }, snippet: "\"ollama\": { \"type\": \"api\" }", redacted: [] },
        ],
      },
      {
        key: "http://127.0.0.1:8080",
        endpoint: "http://127.0.0.1:8080",
        name: "llama.cpp",
        agents: ["vibe"],
        declarations: [
          { agent: "vibe", name: "llama.cpp", endpoint: "http://127.0.0.1:8080", auth: "none" as const, active: false, source: { file: "~/.vibe/config.toml", line: 12 }, snippet: "name = \"llamacpp\"\napi_base = \"http://127.0.0.1:8080/v1\"", redacted: [] },
        ],
      },
    ],
    // `satisfies Skill[]` is the drift guard: every literal below is checked
    // against the model the core produces, including a copy's `place` / `broken`
    // pair, so a flag the core drops fails `npm run build` instead of lingering
    // here.
    skills: [
      { name: "impeccable", description: "Design and critique frontend interfaces.", state: "shared", agents: ["claude", "codex", "zcode"], owners: ["claude"], copies: [{ dir: "~/.claude/skills/impeccable", real_path: "~/.agents/skills/impeccable", hash: "a", bytes: 0, agents: ["claude"], owners: ["claude"], is_symlink: true, place: "hub", valid: true, removable: true }], bytes: 41992, lines: 120 },
      { name: "context7-mcp", description: "Look up library documentation.", state: "duplicate", agents: ["codex"], owners: ["codex"], installed_from: { source: "upstash/context7", commit: "3f9c2a1b0d4e5f60718293a4b5c6d7e8f901234567", skill_path: "context7-mcp/SKILL.md" }, install_check: "changed", copies: [{ dir: "~/.agents/skills/context7-mcp", real_path: "~/.agents/skills/context7-mcp", hash: "b", bytes: 0, agents: ["codex"], owners: ["codex"], is_symlink: false, place: "hub", valid: true, removable: true }, { dir: "~/.codex/skills/context7-mcp", real_path: "~/.codex/skills/context7-mcp", hash: "b", bytes: 0, agents: ["codex"], owners: ["codex"], is_symlink: false, place: "config", valid: true, removable: true }], bytes: 3200, lines: 60 },
      { name: "tabletop", description: "Parse space-aligned CLI tables.", state: "drift", agents: ["codex", "vibe"], owners: ["codex", "vibe"], copies: [{ dir: "~/.agents/skills/tabletop", real_path: "~/.agents/skills/tabletop", hash: "c", bytes: 0, agents: ["codex"], owners: ["codex"], is_symlink: false, place: "hub", valid: true, removable: true }, { dir: "~/.vibe/skills/tabletop", real_path: "~/.vibe/skills/tabletop", hash: "d", bytes: 0, agents: ["vibe"], owners: ["vibe"], is_symlink: false, place: "config", valid: true, removable: true }], bytes: 8000, lines: 140 },
      { name: "agent-toolbox-invariants", description: "Binding invariants for this repository.", state: "shared", agents: ["claude", "codex"], owners: ["claude"], copies: [{ dir: ".claude/skills/agent-toolbox-invariants", real_path: ".agents/skills/agent-toolbox-invariants", hash: "e", bytes: 0, agents: ["claude"], owners: ["claude"], is_symlink: true, place: "hub", valid: true, removable: false }], bytes: 8939, lines: 190 },
      // A skill an app has switched off in its own settings: the copy is
      // installed and counted, so the demo must show the `off in app` stamp.
      { name: "openhue", description: "Control Philips Hue lights, scenes, rooms via the OpenHue CLI.", state: "single", agents: ["codex"], owners: ["codex"], disabled_in: ["codex"], copies: [{ dir: "~/.codex/skills/openhue", real_path: "~/.codex/skills/openhue", hash: "f", bytes: 0, agents: ["codex"], owners: ["codex"], is_symlink: false, place: "config", valid: true, disabled: true, removable: true }], bytes: 2140, lines: 52 },
      { name: "handoff", description: "Unused.", state: "single", agents: ["kilo"], owners: ["kilo"], copies: [{ dir: "~/.kilocode/skills/handoff", real_path: "~/.kilocode/skills/handoff", hash: "", bytes: 0, agents: ["kilo"], owners: ["kilo"], is_symlink: true, broken: true, valid: false, problem: "does not resolve", removable: true }], bytes: 0, lines: 0 },
    ] satisfies Skill[],
    // Vendor-shipped skills: rows of the same table, outside the skill total. The
    // fixture carries one of each shape — shipped only, shipped and switched
    // off, and shipped alongside an install, which doubles that agent's mark.
    built_in_skills: [
      { name: "skill-creator", description: "Create and edit skills.", agent: "codex", dir: "~/.codex/skills/.system/skill-creator", bytes: 5120, lines: 96 },
      { name: "review-agent", description: "Review a change before it lands.", agent: "codex", dir: "~/.codex/skills/.system/review-agent", disabled: true, bytes: 3440, lines: 71 },
      { name: "impeccable", description: "Design and critique frontend interfaces.", agent: "claude", dir: "~/.claude/builtin/skills/impeccable", bytes: 3940, lines: 88 },
    ],
    plugins,
    hooks,
    findings: [
      { id: "F-1a2b3c01", severity: "blocker" as const, concern: "credentials" as const, kind: "secret_in_plaintext" as const, category: "mcp" as const, also_in: [], target: { kind: "mcp_server" as const, agent: "codex", name: "context7", file: "~/.codex/config.toml" }, title: "context7 holds a plaintext credential", detail: "headers.Authorization in ~/.codex/config.toml.", evidence: { file: "~/.codex/config.toml", line: 80 } },
      { id: "F-1a2b3c02", severity: "attention" as const, concern: "attention" as const, kind: "skill_drift" as const, category: "skill" as const, also_in: [], target: { kind: "skill" as const, name: "tabletop" }, title: "skill `tabletop` has diverged across agents", detail: "2 distinct copies with different content.", evidence: { file: "~/.agents/skills/tabletop" } },
      { id: "F-1a2b3c03", severity: "attention" as const, concern: "attention" as const, kind: "mcp_divergent" as const, category: "mcp" as const, also_in: [], target: { kind: "mcp_server_overview" as const, id: "stdio:demo-solidcraft", name: "solidcraft" }, title: "solidcraft is defined differently across agents", detail: "Defined by codex, cursor; differs in command.", evidence: { file: "~/.codex/config.toml", line: 90 } },
      { id: "F-1a2b3c04", severity: "note" as const, concern: "note" as const, kind: "unused_agent" as const, category: "agent" as const, also_in: [], target: { kind: "agent" as const, id: "cursor" }, title: "Cursor is installed but has no recorded sessions", detail: "No sessions appear in Agents View for this agent.", evidence: { file: "Cursor" } },
      ignoredFinding,
    ],
    // One entry per ignored row, named so the Ignored view can still show and
    // un-ignore it if the finding itself is gone.
    ignored_findings: [
      {
        id: ignoredFinding.id,
        title: ignoredFinding.title,
        file: ignoredFinding.evidence.file,
      },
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
        claude: { sessions: 4, tokens: 12000, cost_usd: 0.4, windows: { d7: { tokens: 3000, cost_usd: 0.1 }, d30: { tokens: 8000, cost_usd: 0.3 }, d365: { tokens: 12000, cost_usd: 0.4 } } },
        codex: { sessions: 29, tokens: 48000, cost_usd: 1.2, windows: { d7: { tokens: 9000, cost_usd: 0.3 }, d30: { tokens: 21000, cost_usd: 0.6 }, d365: { tokens: 45000, cost_usd: 1.1 } } },
        opencode: { sessions: 268, tokens: 320000, cost_usd: 9.6, windows: { d7: { tokens: 41000, cost_usd: 1.4 }, d30: { tokens: 150000, cost_usd: 4.8 }, d365: { tokens: 300000, cost_usd: 9.1 } } },
      },
    },
  };

  const providers = rows.providers ?? [];
  const installed = rows.agents.filter((agent) => agent.state === "installed");
  const surfaceCount = (surface: string) =>
    rows.agents.filter((agent) =>
      agent.surfaces.some((entry) => entry.surface === surface && entry.state === "installed"),
    ).length;
  // Ignored rows are not active: the counters and the concern groups describe
  // what still needs attention, the ignored count is stated beside them.
  const active = rows.findings.filter((finding) => !finding.ignored);
  const ofConcern = (concern: string) =>
    active.filter((finding) => finding.concern === concern).length;
  const counters: Snapshot["counters"] = {
    agents: rows.agents.length,
    agents_installed: installed.length,
    agents_cli: surfaceCount("cli"),
    agents_desktop: surfaceCount("desktop"),
    agents_orchestrators: rows.agents.filter((agent) =>
      (agent.roles ?? ["harness"]).includes("orchestrator"),
    ).length,
    mcp_servers: new Set(rows.mcp.map((server) => server.id)).size,
    mcp_declarations: rows.mcp.length,
    model_providers: providers.length,
    provider_declarations: providers.reduce(
      (sum, provider) => sum + (provider.declarations?.length ?? 0),
      0,
    ),
    skills: rows.skills.length,
    findings: active.length,
    ignored: rows.findings.length - active.length,
    broken: ofConcern("broken"),
    credentials: ofConcern("credentials"),
    attention: ofConcern("attention"),
    notes: ofConcern("note"),
  };
  // The fleet session total is the sum of the rows the daemon reported, so the
  // counter and the table cannot disagree.
  const usage = rows.usage ?? { available: false, by_agent: {} };
  const sessions = Object.values(usage.by_agent).reduce(
    (sum, entry) => sum + (entry.sessions ?? 0),
    0,
  );
  return {
    ...rows,
    counters,
    usage: { ...usage, total_sessions: sessions },
  };
}
