import { useEffect, useMemo, useState, type CSSProperties } from "react";
import { AgentMark } from "./agent-mark";
import { loadConfig, saveConfig, sessionTotal } from "./api";
import type { AppConfig } from "./api";
import type { Agent, McpServer, Selection, Skill, Snapshot, Surface, UsageCause } from "./types";
import {
  EmptyState,
  FindingList,
  Lamp,
  MonoBlock,
  NameMismatch,
  PortState,
  Reach,
  SkillStateLamp,
  StateStrip,
  Stamp,
  copyText,
  divergenceFields,
  glyphFor,
  portState,
  relativeTime,
  shortName,
} from "./parts";

interface ViewProps {
  snapshot: Snapshot;
  selection: Selection;
  onSelect: (selection: Selection) => void;
  onToggleServer: (server: McpServer, enabled: boolean) => void;
  onRescan: () => void;
  onNavigate: (view: "overview" | "agents" | "mcp" | "skills" | "usage" | "findings") => void;
}

/* ---------- overview ---------- */

/// How many findings the Overview shows; the list keeps the full array so a
/// selection index means the same thing on both destinations.
const OVERVIEW_FINDINGS = 6;

export function Overview({ snapshot, selection, onSelect, onRescan, onNavigate }: ViewProps) {
  const totals = {
    blocker: snapshot.counters.blockers,
    attention: snapshot.counters.attention,
    note: snapshot.counters.notes,
  } as const;
  const agents = snapshot.agents.filter((a) => a.state !== "not_found");

  return (
    <div className="canvas-inner">
      <div className="page-head">
        <h1 className="page-title">Overview</h1>
        <span className="micro" style={{ marginLeft: "auto", color: "var(--ink-faint)" }}>
          {snapshot.host}
        </span>
      </div>

      <StateStrip counters={snapshot.counters} />

      <p className="provenance-line">
        Scanned <span className="mono">{snapshot.probes.length}</span> locations in{" "}
        <span className="mono">{snapshot.duration_ms}ms</span> at{" "}
        <span className="mono">{snapshot.generated_at}</span>.{" "}
        {snapshot.usage?.available ? (
          <>
            Usage read from <span className="mono">{snapshot.usage.endpoint}</span>.
          </>
        ) : (
          "Usage is fetched when the Usage destination opens."
        )}
      </p>

      <div className="section">
        {snapshot.findings.length === 0 ? (
          <EmptyState
            title="No findings"
            action={
              <button className="btn primary" onClick={onRescan}>
                Rescan
              </button>
            }
          >
            Every probed configuration parsed, no credentials sit in plaintext, and no skill has
            drifted. The full probe list is in the inspector.
          </EmptyState>
        ) : (
          <FindingList
            findings={snapshot.findings}
            limit={OVERVIEW_FINDINGS}
            agents={snapshot.agents}
            totals={totals}
            selection={selection}
            onSelect={(index) => onSelect({ kind: "finding", index })}
            onAction={(finding) => copyText(finding.remediation ?? finding.evidence.file)}
          />
        )}
        {snapshot.findings.length > OVERVIEW_FINDINGS ? (
          <button className="iconbtn" style={{ marginTop: 10 }} onClick={() => onNavigate("findings")}>
            {snapshot.findings.length - OVERVIEW_FINDINGS} more in Findings →
          </button>
        ) : null}
      </div>

      <div className="section">
        <div className="section-head">
          <span className="title">Agents</span>
          <span className="micro" style={{ marginLeft: "auto" }}>
            {agents.length} detected
          </span>
        </div>
        <AgentTable
          agents={agents}
          selection={selection}
          onSelect={onSelect}
          compact
        />
      </div>
    </div>
  );
}

/* ---------- agents ---------- */

/// Which surfaces are installed, side by side: `CLI`, `Desktop`, `CLI Desktop`.
/// A vendor that ships both is the case this column exists for.
function SurfaceChips({ agent }: { agent: Agent }) {
  const installed = (agent.surfaces ?? []).filter((s) => s.state === "installed");
  const configured = (agent.surfaces ?? []).filter((s) => s.state === "config_only");
  const shown = installed.length ? installed : configured;
  if (shown.length === 0) return <span className="dim">—</span>;
  return (
    <span style={{ display: "inline-flex", gap: 4 }}>
      {shown.map((surface) => (
        <span
          key={surface.surface}
          className={`stamp ${installed.length ? "installed" : "config_only"}`}
        >
          {surface.surface === "cli" ? "CLI" : surface.surface === "desktop" ? "Desktop" : "IDE"}
        </span>
      ))}
    </span>
  );
}

function AgentTable({
  agents,
  selection,
  onSelect,
  compact,
}: {
  agents: Agent[];
  selection: Selection;
  onSelect: (selection: Selection) => void;
  compact?: boolean;
}) {
  const [sort, setSort] = useState<{ key: keyof Agent | "state"; dir: 1 | -1 }>({ key: "name", dir: 1 });

  const rows = useMemo(() => {
    const copy = [...agents];
    copy.sort((a, b) => {
      const av = a[sort.key as keyof Agent];
      const bv = b[sort.key as keyof Agent];
      if (typeof av === "number" && typeof bv === "number") return (av - bv) * sort.dir;
      return String(av ?? "").localeCompare(String(bv ?? "")) * sort.dir;
    });
    return copy;
  }, [agents, sort]);

  const header = (key: keyof Agent | "state", label: string, numeric = false) => (
    <th
      scope="col"
      className={numeric ? "num" : ""}
      aria-sort={sort.key === key ? (sort.dir === 1 ? "ascending" : "descending") : "none"}
    >
      <button
        type="button"
        className="th-sort"
        onClick={() => setSort((s) => ({ key, dir: s.key === key ? (s.dir === 1 ? -1 : 1) : 1 }))}
      >
        {label}
        {sort.key === key ? (sort.dir === 1 ? " ↑" : " ↓") : ""}
      </button>
    </th>
  );

  return (
    <div className="tablewrap">
      <table className="data">
        <thead>
          <tr>
            {header("name", "Agent")}
            {header("state", "State")}
            <th scope="col">Surfaces</th>
            {header("mcp_servers", "MCP", true)}
            {header("skills", "Skills", true)}
            {header("sessions", "Sessions", true)}
            {compact ? null : <th scope="col">Binary</th>}
            {compact ? null : header("last_used", "Last used")}
          </tr>
        </thead>
        <tbody>
          {rows.map((agent) => (
            <tr
              key={agent.id}
              className={[
                selection?.kind === "agent" && selection.id === agent.id ? "selected" : "",
                agent.discontinued ? "muted" : "",
              ]
                .filter(Boolean)
                .join(" ")}
              tabIndex={0}
              onClick={() => onSelect({ kind: "agent", id: agent.id })}
              onKeyDown={(event) => {
                if (event.key === "Enter" || event.key === " ") {
                  event.preventDefault();
                  onSelect({ kind: "agent", id: agent.id });
                }
              }}
            >
              <td className="strong">
                <span className="namecell">
                  <AgentMark id={agent.id} size={14} title={agent.name} />
                  {agent.name}
                  {agent.discontinued ? (
                    <span className="micro">discontinued</span>
                  ) : null}
                </span>
              </td>
                              <td>
                <Stamp state={agent.state} />
              </td>
              <td>
                <SurfaceChips agent={agent} />
              </td>
              <td className="num" title={`${agent.mcp_shared} read in from other agents`}>
                {agent.mcp_servers}
                {agent.mcp_shared > 0 ? <span className="micro"> +{agent.mcp_shared}</span> : null}
              </td>
              <td className="num" title={`${agent.skills_shared} read in from shared directories`}>
                {agent.skills}
                {agent.skills_shared > 0 ? <span className="micro"> +{agent.skills_shared}</span> : null}
              </td>
              <td className="num">
                {agent.sessions !== undefined ? (
                  agent.sessions
                ) : agent.monitored === false ? (
                  <span
                    className="monitored-x"
                    role="img"
                    title="Agents View does not monitor this agent"
                    aria-label="Not monitored by Agents View"
                  >
                    ×
                  </span>
                ) : (
                  "—"
                )}
              </td>
              {compact ? null : <td className="mono">{agent.binary ?? "—"}</td>}
              {compact ? null : <td className="mono">{agent.last_used ?? "—"}</td>}
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}

/// Surfaces an agent can be present on. A registry entry detects all three and
/// marks the ones it is not on as `not_found`, so a filter only counts a
/// surface that is actually installed or configured.
const SURFACE_FILTERS: { id: Surface; word: string }[] = [
  { id: "desktop", word: "Desktop" },
  { id: "cli", word: "CLI" },
  { id: "ide", word: "IDE" },
];

/// The search field both inventory tables carry; one object so the two cannot
/// drift in height or frame.
const FILTER_INPUT_STYLE: CSSProperties = {
  height: 24,
  padding: "0 8px",
  background: "var(--panel-inset)",
  border: "1px solid var(--rule)",
  borderRadius: 3,
  color: "var(--ink)",
  fontFamily: "var(--ui)",
  fontSize: 12,
  // Its own full-width line under the chips: the canvas is narrow, and a field
  // that jumps between one line and two reads as misplaced.
  width: "100%",
  outline: "none",
};

/// The chip row and its search field. The chips differ per view (two groups on
/// Agents, one on Skills), so they arrive as children; the frame and the field
/// are written once.
function FilterChips({
  children,
  query,
  onQuery,
  label,
  placeholder,
}: {
  children: React.ReactNode;
  query: string;
  onQuery: (value: string) => void;
  label: string;
  placeholder: string;
}) {
  return (
    <div className="chips">
      {children}
      <input
        value={query}
        onChange={(event) => onQuery(event.target.value)}
        placeholder={placeholder}
        aria-label={label}
        style={FILTER_INPUT_STYLE}
      />
    </div>
  );
}

/// The narrowed-view line. Rail counts and findings come from the whole
/// snapshot, so this sentence is written once and cannot drift between views.
function FilterBar({
  children,
  shown,
  total,
}: {
  children: React.ReactNode;
  shown: number;
  total: number;
}) {
  return (
    <div className="filterbar">
      {children}
      <span className="dim">
        · {shown} shown of {total}. Rail counts and findings are unfiltered.
      </span>
    </div>
  );
}

export function AgentsView({ snapshot, selection, onSelect }: ViewProps) {
  const [filter, setFilter] = useState<"all" | "installed" | "config_only" | "not_found">("all");
  const [surfaces, setSurfaces] = useState<Surface[]>([]);
  const [query, setQuery] = useState("");

  const toggleSurface = (surface: Surface) =>
    setSurfaces((current) =>
      current.includes(surface)
        ? current.filter((item) => item !== surface)
        : [...current, surface],
    );

  const agents = snapshot.agents.filter((agent) => {
    if (filter !== "all" && agent.state !== filter) return false;
    if (
      surfaces.length > 0 &&
      !agent.surfaces.some(
        (entry) => surfaces.includes(entry.surface) && entry.state !== "not_found",
      )
    ) {
      return false;
    }
    const q = query.trim().toLowerCase();
    if (!q) return true;
    return (
      agent.name.toLowerCase().includes(q) ||
      (agent.binary ?? "").toLowerCase().includes(q) ||
      agent.roots.some((root) => root.path.toLowerCase().includes(q))
    );
  });

  const narrowed = filter !== "all" || surfaces.length > 0 || query.trim().length > 0;

  return (
    <div className="canvas-inner">
      <div className="page-head">
        <h1 className="page-title">Agents</h1>
        <span className="micro" style={{ marginLeft: "auto", color: "var(--ink-faint)" }}>
          {snapshot.counters.agents} in inventory
        </span>
      </div>

      <FilterChips
        query={query}
        onQuery={setQuery}
        label="Filter agents"
        placeholder="Filter by name or path"
      >
        {(["all", "installed", "config_only", "not_found"] as const).map((state) => (
          <button
            key={state}
            className={`chip ${filter === state ? "on" : ""}`}
            onClick={() => setFilter(state)}
            aria-pressed={filter === state}
          >
            {state === "all" ? "All" : state === "config_only" ? "Config only" : state === "not_found" ? "Not found" : "Installed"}
          </button>
        ))}
        <span className="chip-sep" aria-hidden="true" />
        <span className="micro" style={{ alignSelf: "center", color: "var(--ink-faint)" }}>
          surface
        </span>
        {SURFACE_FILTERS.map((surface) => (
          <button
            key={surface.id}
            className={`chip ${surfaces.includes(surface.id) ? "on" : ""}`}
            onClick={() => toggleSurface(surface.id)}
            aria-pressed={surfaces.includes(surface.id)}
          >
            {surface.word}
          </button>
        ))}
      </FilterChips>

      {narrowed ? (
        <FilterBar shown={agents.length} total={snapshot.counters.agents}>
          Filter: <b>{filter === "all" ? "all states" : filter.replace("_", " ")}</b>
          {surfaces.length > 0 ? (
            <>
              {" "}
              on <b>{surfaces.map((surface) => SURFACE_FILTERS.find((f) => f.id === surface)!.word).join(" or ")}</b>
            </>
          ) : null}
          {query.trim() ? (
            <>
              {" "}matching <b>“{query.trim()}”</b>
            </>
          ) : null}
        </FilterBar>
      ) : null}

      <div className="section" style={{ marginTop: 16 }}>
        <AgentTable agents={agents} selection={selection} onSelect={onSelect} />
        {agents.length === 0 ? (
          <EmptyState title="No agent matches this filter">
            {snapshot.counters.agents} agents are in the inventory; none match the current filter.
            Clear it to see them all.
          </EmptyState>
        ) : null}
      </div>
    </div>
  );
}

/* ---------- MCP jack field ---------- */

export function McpView({ snapshot, selection, onSelect, onToggleServer }: ViewProps) {
  const [filter, setFilter] = useState<string | null>(null);

  const agents = useMemo(() => {
    const withServers = new Set(snapshot.mcp.map((server) => server.agent));
    return snapshot.agents
      .filter((agent) => withServers.has(agent.id))
      .sort((a, b) => a.name.localeCompare(b.name));
  }, [snapshot]);

  const divergent = useMemo(() => divergenceFields(snapshot.mcp), [snapshot.mcp]);

  const names = useMemo(() => {
    const set = new Set(snapshot.mcp.map((server) => server.name));
    return Array.from(set).sort();
  }, [snapshot.mcp]);

  const servers = useMemo(() => {
    if (!filter) return snapshot.mcp;
    return snapshot.mcp.filter((server) => server.name === filter);
  }, [snapshot.mcp, filter]);

  const visibleNames = filter ? [filter] : names;
  const visibleAgents = filter
    ? agents.filter((agent) => servers.some((server) => server.agent === agent.id))
    : agents;

  const lookup = (name: string, agentId: string) =>
    snapshot.mcp.find((server) => server.name === name && server.agent === agentId);

  const isSelected = (server?: McpServer) =>
    Boolean(
      server &&
        selection?.kind === "server" &&
        selection.name === server.name &&
        selection.agent === server.agent,
    );

  const agentSelected = (agentId: string) =>
    selection?.kind === "agent" && selection.id === agentId;

  /// A row is a server across every agent, so its panel is the overview; one
  /// agent's config stays a click on that agent's port.
  const rowSelected = (name: string) =>
    selection?.kind === "server_overview" && selection.name === name;

  if (snapshot.mcp.length === 0) {
    return (
      <div className="canvas-inner">
        <h1 className="page-title">MCP</h1>
        <EmptyState
          title="No MCP servers are configured"
          action={<button className="btn">Add a harness</button>}
        >
          Checked {snapshot.probes.filter((probe) => probe.path.includes("mcp")).length} MCP locations,
          including <span className="mono">~/.claude.json</span>,{" "}
          <span className="mono">~/.codex/config.toml</span> and{" "}
          <span className="mono">~/.cursor/mcp.json</span>. None declared a server.
        </EmptyState>
      </div>
    );
  }

  return (
    <div className="canvas-inner" style={{ maxWidth: "none" }}>
      <div className="page-head">
        <h1 className="page-title">MCP</h1>
        <span className="micro" style={{ marginLeft: "auto", color: "var(--ink-faint)" }}>
          {names.length} servers · {agents.length} agents
        </span>
      </div>

      {filter ? (
        <div className="filterbar">
          Showing only <b>{filter}</b>
          <span className="dim">· rail counts and findings are unfiltered</span>
          <button className="iconbtn" style={{ marginLeft: "auto" }} onClick={() => setFilter(null)}>
            Clear
          </button>
        </div>
      ) : null}

      <div className="section" style={{ marginTop: 12 }}>
        <div className="matrix-wrap">
          <table className="jack">
            <thead>
              <tr>
                <th className="corner" scope="col">
                  <span className="micro">Server</span>
                </th>
                {visibleAgents.map((agent) => (
                  <th
                    key={agent.id}
                    scope="col"
                    className={`agent-col ${agentSelected(agent.id) ? "on" : ""}`}
                  >
                    <button
                      className="agent-head"
                      title={`Open ${agent.name}`}
                      aria-label={`Open ${agent.name}`}
                      aria-pressed={agentSelected(agent.id)}
                      onClick={() => onSelect({ kind: "agent", id: agent.id })}
                    >
                      <AgentMark id={agent.id} size={16} title={agent.name} />
                    </button>
                  </th>
                ))}
              </tr>
            </thead>
            <tbody>
              {visibleNames.map((name) => {
                return (
                <tr key={name} className={rowSelected(name) ? "rowsel" : ""}>
                  <td className="name">
                    <button
                      className="servername"
                      title={`Overview of ${name}`}
                      aria-pressed={rowSelected(name)}
                      onClick={() => onSelect({ kind: "server_overview", name })}
                    >
                      {name}
                    </button>
                    {divergent.has(name) ? (
                      <span
                        style={{ marginLeft: 8 }}
                        title={`differs in ${divergent.get(name)!.join(", ")}`}
                      >
                        <Lamp tone="attention" glyph="⚠">
                          <span className="micro" style={{ color: "var(--lamp-attention)" }}>
                            divergent
                          </span>
                        </Lamp>
                      </span>
                    ) : null}
                  </td>
                  {visibleAgents.map((agent) => {
                    const server = lookup(name, agent.id);
                    const state: PortState = portState(server, divergent.has(name));
                    const word =
                      state === "wired"
                        ? "wired"
                        : state === "disabled"
                          ? "disabled"
                          : state === "divergent"
                            ? "divergent"
                            : "absent";
                    return (
                      <td className="port-cell" key={agent.id}>
                        <button
                          className={`port ${state} ${isSelected(server) ? "selected" : ""}`}
                          aria-label={`${name}, ${agent.name}, ${word}`}
                          title={
                            server
                              ? `${agent.name} · ${server.source.file}${
                                  server.read_only
                                    ? " · manage inside the app"
                                    : server.writable
                                      ? ""
                                      : server.shared
                                        ? " · owned by another agent"
                                        : " · read-only file"
                                }${
                                  divergent.has(name)
                                    ? ` · differs in ${divergent.get(name)!.join(", ")}`
                                    : ""
                                }`
                              : `${agent.name} · not declared`
                          }
                          disabled={!server}
                          onClick={() => {
                            if (!server) return;
                            onSelect({ kind: "server", name, agent: agent.id });
                          }}
                          onDoubleClick={() => {
                            if (server?.writable) onToggleServer(server, !server.enabled);
                          }}
                        >
                          <span className="hole" />
                        </button>
                      </td>
                    );
                  })}
                </tr>
                );
              })}
            </tbody>
          </table>
        </div>
        <div className="legend">
          <span className="item">
            <span className="hole wired" /> <span className="micro">Wired</span>
          </span>
          <span className="item">
            <span className="hole disabled" /> <span className="micro">Disabled</span>
          </span>
          <span className="item">
            <span className="hole divergent" /> <span className="micro">Divergent</span>
          </span>
          <span className="item">
            <span className="hole absent" /> <span className="micro">Absent</span>
          </span>
        </div>
        <p className="dim" style={{ fontSize: 11.5, marginTop: 10 }}>
          Select a port to open its source in the inspector. Double-click toggles a server, always
          behind a diff.
        </p>
      </div>
    </div>
  );
}

/* ---------- skills ---------- */

type SkillFilter = "all" | Skill["state"];

const SKILL_FILTERS: { id: SkillFilter; word: string }[] = [
  { id: "all", word: "All" },
  { id: "single", word: "Single" },
  { id: "shared", word: "Shared" },
  { id: "drift", word: "Drift" },
  { id: "duplicate", word: "Duplicate" },
];

export function SkillsView({ snapshot, selection, onSelect }: ViewProps) {
  const [filter, setFilter] = useState<SkillFilter>("all");
  const [query, setQuery] = useState("");

  if (snapshot.skills.length === 0) {
    return (
      <div className="canvas-inner">
        <h1 className="page-title">Skills</h1>
        <EmptyState title="No skills are installed">
          Checked {snapshot.probes.filter((probe) => probe.path.includes("skill")).length} skill
          directories across the registry. None contained a <span className="mono">SKILL.md</span>.
        </EmptyState>
      </div>
    );
  }

  // The search covers what the row shows: the name, the copies' paths and the
  // agents in Reach. Description stays out — it is not on the table.
  const q = query.trim().toLowerCase();
  const skills = snapshot.skills.filter((skill) => {
    if (filter !== "all" && skill.state !== filter) return false;
    if (!q) return true;
    if (skill.name.toLowerCase().includes(q)) return true;
    if (
      (skill.copies ?? []).some(
        (copy) => copy.dir.toLowerCase().includes(q) || copy.real_path.toLowerCase().includes(q),
      )
    ) {
      return true;
    }
    return (skill.agents ?? []).some((id) =>
      (snapshot.agents.find((agent) => agent.id === id)?.name ?? id).toLowerCase().includes(q),
    );
  });

  const narrowed = filter !== "all" || q.length > 0;

  return (
    <div className="canvas-inner">
      <div className="page-head">
        <h1 className="page-title">Skills</h1>
        <span className="micro" style={{ marginLeft: "auto", color: "var(--ink-faint)" }}>
          {snapshot.counters.skills} names
        </span>
      </div>

      <FilterChips
        query={query}
        onQuery={setQuery}
        label="Filter skills"
        placeholder="Filter by name, path or agent"
      >
        {SKILL_FILTERS.map((state) => (
          <button
            key={state.id}
            className={`chip ${filter === state.id ? "on" : ""}`}
            onClick={() => setFilter(state.id)}
            aria-pressed={filter === state.id}
          >
            {state.word}
          </button>
        ))}
      </FilterChips>

      {narrowed ? (
        <FilterBar shown={skills.length} total={snapshot.counters.skills}>
          Filter: <b>{filter === "all" ? "all states" : filter}</b>
          {q ? (
            <>
              {" "}matching <b>“{query.trim()}”</b>
            </>
          ) : null}
        </FilterBar>
      ) : null}

      <div className="tablewrap" style={{ marginTop: 16 }}>
        <table className="data">
          <thead>
            <tr>
              <th scope="col">Skill</th>
              <th scope="col">State</th>
              <th scope="col">Reach</th>
              <th scope="col">Copies</th>
              <th scope="col">Path</th>
            </tr>
          </thead>
          <tbody>
            {skills.map((skill) => {
              // The shared hub first, as in the agent panels: a skill reachable
              // through ~/.agents should not be named by another vendor's copy.
              const shown =
                (skill.copies ?? []).find((copy) => !copy.owners.length && copy.place === "hub") ??
                skill.copies?.[0];
              return (
                <tr
                  key={skill.name}
                  className={
                    selection?.kind === "skill" && selection.name === skill.name ? "selected" : ""
                  }
                  tabIndex={0}
                  onClick={() => onSelect({ kind: "skill", name: skill.name })}
                  onKeyDown={(event) => {
                    if (event.key === "Enter" || event.key === " ") {
                      event.preventDefault();
                      onSelect({ kind: "skill", name: skill.name });
                    }
                  }}
                >
                  <td className="strong">
                    {skill.name}
                    <NameMismatch skill={skill} />
                  </td>
                  <td>
                    <SkillStateLamp skill={skill} />
                  </td>
                  <td>
                    <Reach skill={skill} allAgents={snapshot.agents} />
                  </td>
                  <td className="num">{(skill.copies ?? []).length}</td>
                  <td className="mono">
                    {shown?.broken ? shown.dir : (shown?.real_path ?? "—")}
                  </td>
                </tr>
              );
            })}
          </tbody>
        </table>
      </div>

      {skills.length === 0 ? (
        <EmptyState title="No skill matches this filter">
          {snapshot.counters.skills} names are in the inventory; none match the current filter. Clear
          it to see them all.
        </EmptyState>
      ) : null}
    </div>
  );
}

/* ---------- usage ---------- */

const CAUSE_COPY: Record<
  UsageCause,
  { title: string; body: string; commands: string[]; note: string }
> = {
  not_installed: {
    title: "Agents View is not installed",
    body: "Usage is read from its HTTP API, so nothing else on this panel is affected.",
    commands: ["npm install -g agentsview"],
    note: "After installing, start it once with `agentsview serve --background`.",
  },
  daemon_not_running: {
    title: "Agents View is installed but its daemon isn't running",
    body: "Usage comes from its API, not its database. Agent Toolbox probed /api/ping and got no answer.",
    commands: ["agentsview serve --background"],
    note: "This starts a background service. It is never started from a scan.",
  },
  token_rejected: {
    title: "Agents View rejected the token",
    body: "Its auth_token may have changed since this build read it from ~/.agentsview/config.toml.",
    commands: ["agentsview token --show"],
    note: "The token is held in memory only and never written to the snapshot or logs.",
  },
  api_version_not_understood: {
    title: "Agents View answered with an API version this build does not understand",
    body: "Ping succeeded, but the advertised version falls outside the supported range.",
    commands: ["agentsview --version"],
    note: "A newer Agent Toolbox may know this API; an older one may not.",
  },
  timeout: {
    title: "Agents View did not answer in time",
    body: "The probe to /api/ping timed out. The daemon may be starting or wedged.",
    commands: ["agentsview status"],
    note: "Nothing was started on your behalf.",
  },
};

/// Agents View moves between ports, so its address is a setting, not a constant.
/// It is written to the user's config file through the same core the CLI reads,
/// and disappears in demo/static mode where nothing can write it.
function EndpointSetting({ onRescan }: { onRescan: () => void }) {
  const [config, setConfig] = useState<AppConfig | null>(null);
  const [value, setValue] = useState("");
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [saved, setSaved] = useState(false);

  useEffect(() => {
    let live = true;
    void loadConfig().then((next) => {
      if (!live || !next) return;
      setConfig(next);
      setValue(next.agentsview_url ?? "");
    });
    return () => {
      live = false;
    };
  }, []);

  if (!config) return null;

  const store = async (next: string | null) => {
    setSaving(true);
    setError(null);
    setSaved(false);
    try {
      const reply = await saveConfig(next);
      setConfig(reply);
      setValue(reply.agentsview_url ?? "");
      setSaved(true);
      onRescan();
    } catch (failure) {
      setError(failure instanceof Error ? failure.message : String(failure));
    } finally {
      setSaving(false);
    }
  };

  return (
    <div className="section" style={{ marginTop: 24 }}>
      <div className="section-head">
        <span className="title">Agents View endpoint</span>
        <span className="micro" style={{ marginLeft: "auto", color: "var(--ink-faint)" }}>
          {config.agentsview_url ? "set in config" : "auto-detected"}
        </span>
      </div>
      <p className="dim" style={{ marginTop: 8 }}>
        Agents View usually answers on {config.default_url}. Point this at wherever its daemon is
        running now; the value is saved to <span className="mono">{config.config_file}</span> and
        read by the next scan.
      </p>
      <form
        className="endpoint-form"
        onSubmit={(event) => {
          event.preventDefault();
          void store(value.trim() ? value.trim() : null);
        }}
      >
        <input
          aria-label="Agents View endpoint"
          className="endpoint-input"
          placeholder={config.default_url}
          spellCheck={false}
          value={value}
          onChange={(event) => {
            setValue(event.target.value);
            setSaved(false);
          }}
        />
        <button className="btn primary" type="submit" disabled={saving}>
          {saving ? "Saving…" : "Save endpoint"}
        </button>
        <button
          className="btn"
          type="button"
          disabled={saving || !config.agentsview_url}
          onClick={() => void store(null)}
        >
          Clear override
        </button>
      </form>
      {error ? (
        <p className="faint" style={{ marginTop: 8, color: "var(--lamp-broken)" }}>
          {error}
        </p>
      ) : saved ? (
        <p className="faint" style={{ marginTop: 8 }}>
          Saved. The endpoint takes effect on the next scan.
        </p>
      ) : null}
    </div>
  );
}

export function UsageView({ snapshot, onRescan }: ViewProps) {
  const usage = snapshot.usage;

  if (!usage) {
    return (
      <div className="canvas-inner">
        <div className="page-head">
          <h1 className="page-title">Usage</h1>
          <span className="micro" style={{ marginLeft: "auto", color: "var(--ink-faint)" }}>
            reading Agents View…
          </span>
        </div>
        <p className="dim" style={{ marginTop: 16 }}>
          Usage is read from Agents View's API when this destination opens. The inventory scan is
          already complete without it.
        </p>
        <EndpointSetting onRescan={onRescan} />
      </div>
    );
  }

  if (!usage.available) {
    const copy = CAUSE_COPY[usage.cause ?? "daemon_not_running"];
    return (
      <div className="canvas-inner">
        <div className="page-head">
          <h1 className="page-title">Usage</h1>
          <span className="micro" style={{ marginLeft: "auto", color: "var(--ink-faint)" }}>
            unavailable
          </span>
        </div>

        <div className="section" style={{ marginTop: 16 }}>
          <div className="section-head">
            <span className="title">{copy.title}</span>
          </div>
          <p className="dim" style={{ marginTop: 10 }}>
            {copy.body}
          </p>
          <dl className="kv" style={{ marginTop: 12 }}>
            {usage.endpoint ? (
              <>
                <dt>Endpoint called</dt>
                <dd>{usage.endpoint}/api/ping</dd>
              </>
            ) : null}
            {usage.path ? (
              <>
                <dt>Path probed</dt>
                <dd>{usage.path}</dd>
              </>
            ) : null}
            {usage.detail ? (
              <>
                <dt>Detail</dt>
                <dd>{usage.detail}</dd>
              </>
            ) : null}
          </dl>
          <div className="usage-actions">
            <button className="btn" onClick={() => copyText(copy.commands[0])}>
              Copy command
            </button>
            <button className="btn" onClick={onRescan}>
              Recheck
            </button>
          </div>
          <p className="faint" style={{ fontSize: 11.5, marginTop: 12 }}>
            {copy.note} Every other destination stays intact, and no count on this panel reads zero
            because of it.
          </p>
        </div>
        <EndpointSetting onRescan={onRescan} />
      </div>
    );
  }

  // Every agent the daemon reported usage for belongs in this table, even when
  // its session count is unknown: a failed agents list still leaves tokens.
  const withUsage = snapshot.agents.filter((agent) => usage.by_agent[agent.id] !== undefined);
  const withTokens = snapshot.agents.filter((agent) => agent.tokens !== undefined);
  // An unknown written as a zero is a lie: an agent without recorded usage is a
  // dash, not zero sessions. The fleet token total is the daemon's own figure
  // when it sends one, because summing rows misses agents with no token data;
  // the session total is only summed when every row has a count to add.
  const totalSessions = sessionTotal(usage, snapshot.agents);
  const summedTokens: number | null = withTokens.length
    ? withTokens.reduce((sum, agent) => sum + (agent.tokens ?? 0), 0)
    : null;
  const totalTokens: number | null = usage.total_tokens ?? summedTokens;

  return (
    <div className="canvas-inner">
      <div className="page-head">
        <h1 className="page-title">Usage</h1>
        <span className="micro" style={{ marginLeft: "auto", color: "var(--ink-faint)" }}>
          read from {usage.endpoint}
        </span>
      </div>

      <div className="state-strip">
        <div className="counter">
          <span className="micro">Sessions</span>
          <span className="num">
            {totalSessions === null ? "—" : totalSessions.toLocaleString()}
          </span>
          <span className="micro" style={{ color: "var(--ink-faint)" }}>
            across {withUsage.length} agents
          </span>
        </div>
        <div className="counter">
          <span className="micro">Output tokens</span>
          <span className="num">
            {totalTokens === null ? "—" : totalTokens.toLocaleString()}
          </span>
          <span className="micro" style={{ color: "var(--ink-faint)" }}>
            {usage.total_tokens !== undefined
              ? "reported by Agents View"
              : totalTokens === null
                ? "not reported per agent"
                : "summed from agents"}
          </span>
        </div>
        <div className="counter">
          <span className="micro">Agents reporting</span>
          <span className="num">{withUsage.length}</span>
          <span className="micro" style={{ color: "var(--ink-faint)" }}>
            of {snapshot.counters.agents} in the registry
          </span>
        </div>
        <div className="counter">
          <span className="micro">API</span>
          <span className="num" style={{ fontSize: 20, lineHeight: "36px" }}>
            v1
          </span>
          <span className="micro" style={{ color: "var(--ink-faint)" }}>
            read-only
          </span>
        </div>
      </div>

      {usage.sessions_detail ? (
        <p className="faint" style={{ fontSize: 11.5, marginTop: 10 }}>
          Session counts are unknown: Agents View {usage.sessions_detail}. Rows without a count show
          a dash, and so does the session total.
        </p>
      ) : null}

      <p className="provenance-line">
        Read-only from Agents View's API at <span className="mono">{usage.endpoint}</span>. Its
        database was not opened. <span className="mono">{withUsage.length}</span> agents reported
        usage, and tokens and cost cover every session in its archive.
      </p>

      <div className="tablewrap" style={{ marginTop: 20 }}>
        <table className="data">
          <thead>
            <tr>
              <th scope="col">Agent</th>
              <th scope="col" className="num">
                Sessions
              </th>
              <th scope="col" className="num">
                Output tokens
              </th>
              <th scope="col" className="num">
                Cost
              </th>
              <th scope="col">Last used</th>
            </tr>
          </thead>
          <tbody>
            {withUsage
              .sort((a, b) => (b.sessions ?? 0) - (a.sessions ?? 0))
              .map((agent) => (
                <tr key={agent.id}>
                  <td className="strong">
                    <span className="namecell">
                      <AgentMark id={agent.id} size={14} title={agent.name} />
                      {agent.name}
                    </span>
                  </td>
                  <td className="num">{agent.sessions ?? "—"}</td>
                  <td className="num">
                    {agent.tokens === undefined ? "—" : agent.tokens.toLocaleString()}
                  </td>
                  <td className="num">
                    {agent.cost_usd === undefined ? "—" : `$${agent.cost_usd.toFixed(2)}`}
                  </td>
                  <td className="mono">{agent.last_used ?? "—"}</td>
                </tr>
              ))}
          </tbody>
        </table>
      </div>

      {usage.unmapped && usage.unmapped.length > 0 ? (
        <p className="faint" style={{ fontSize: 11.5, marginTop: 10 }}>
          Not mapped to a registry row:{" "}
          {usage.unmapped
            .map((harness) => {
              if (harness.sessions === 0 && harness.tokens !== undefined) {
                return `${harness.name} (${harness.tokens.toLocaleString()} tokens)`;
              }
              if (harness.sessions === 1) return `${harness.name} (1 session)`;
              return `${harness.name} (${harness.sessions.toLocaleString()} sessions)`;
            })
            .join(", ")}
          . Their usage is inside the fleet totals but has no agent row here.
        </p>
      ) : null}

      <p className="faint" style={{ fontSize: 11.5, marginTop: 10 }}>
        {totalSessions === null ? "Sessions unknown" : `${totalSessions.toLocaleString()} sessions`}{" "}
        and {totalTokens === null ? "an unreported token total" : `${totalTokens.toLocaleString()} output tokens`}{" "}
        across the fleet. A dash means Agents View did not report a value, not that it is zero.
      </p>

      <EndpointSetting onRescan={onRescan} />
    </div>
  );
}

/* ---------- findings ---------- */

export function FindingsView({ snapshot, selection, onSelect }: ViewProps) {
  if (snapshot.findings.length === 0) {
    return (
      <div className="canvas-inner">
        <h1 className="page-title">Findings</h1>
        <EmptyState title="No findings">
          Every probed configuration parsed, no credential sits in plaintext, and no skill has
          drifted.
        </EmptyState>
      </div>
    );
  }

  return (
    <div className="canvas-inner">
      <div className="page-head">
        <h1 className="page-title">Findings</h1>
        <span className="micro" style={{ marginLeft: "auto", color: "var(--ink-faint)" }}>
          {snapshot.counters.findings} total · unfiltered
        </span>
      </div>
      <div className="section" style={{ marginTop: 12 }}>
        <FindingList
          findings={snapshot.findings}
          agents={snapshot.agents}
          selection={selection}
          showSeverity
          onSelect={(index) => onSelect({ kind: "finding", index })}
          onAction={(finding) => copyText(finding.remediation ?? finding.evidence.file)}
        />
      </div>
    </div>
  );
}
