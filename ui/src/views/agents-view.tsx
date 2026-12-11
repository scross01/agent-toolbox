import { useMemo, useState } from "react";
import { AgentMark } from "../agent-mark";
import { EmptyState } from "../empty-state";
import { SURFACE_WORD, shortBinary } from "../format";
import { Stamp } from "../lamps";
import { reveal } from "../reveal";
import type { Agent, Selection, Surface } from "../types";
import { FilterBar, FilterChips, ViewProps, useRowKeys } from "../view-shared";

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
          {SURFACE_WORD[surface.surface]}
          {installed.length ? "" : " · config only"}
        </span>
      ))}
    </span>
  );
}

export function AgentTable({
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
      // An unknown MCP or provider count is not a small number: it sorts
      // after every known count, in either direction.
      if (sort.key === "mcp_servers" || sort.key === "model_providers") {
        if (av === null && bv === null) return 0;
        if (av === null) return 1;
        if (bv === null) return -1;
      }
      if (typeof av === "number" && typeof bv === "number") return (av - bv) * sort.dir;
      return String(av ?? "").localeCompare(String(bv ?? "")) * sort.dir;
    });
    return copy;
  }, [agents, sort]);

  // The visible rows, in the order the table draws them, are the ones `j` and
  // `k` walk; a filter or a sort changes the list and the keys follow it.
  const selectedIndex = rows.findIndex(
    (agent) => selection?.kind === "agent" && selection.id === agent.id,
  );
  useRowKeys(rows.length, selectedIndex, (index) =>
    onSelect({ kind: "agent", id: rows[index].id }),
  );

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
        {sort.key === key ? (
          <span aria-hidden="true">{sort.dir === 1 ? " ↑" : " ↓"}</span>
        ) : null}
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
            {header("model_providers", "Providers", true)}
            {header("skills", "Skills", true)}
            {header("sessions", "Sessions", true)}
            {compact ? null : <th scope="col">Binary</th>}
            {compact ? null : header("last_used", "Last used")}
          </tr>
        </thead>
        <tbody>
          {rows.map((agent) => {
            const isSelected = selection?.kind === "agent" && selection.id === agent.id;
            return (
              <tr
                key={agent.id}
                ref={isSelected ? reveal : undefined}
                className={[isSelected ? "selected" : "", agent.discontinued ? "muted" : ""]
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
                    <AgentMark id={agent.id} size={14} />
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
                <td
                  className="num"
                  title={
                    agent.mcp_servers === null
                      ? "Unknown: a source that lists these servers could not be read"
                      : `${agent.mcp_shared} read in from other agents`
                  }
                >
                  {agent.mcp_servers === null ? (
                    <span aria-label="unknown">—</span>
                  ) : (
                    <>
                      {agent.mcp_servers}
                      {agent.mcp_shared > 0 ? (
                        <span className="micro"> +{agent.mcp_shared}</span>
                      ) : null}
                    </>
                  )}
                </td>
                <td
                  className="num"
                  title={
                    agent.model_providers === null || agent.model_providers === undefined
                      ? "Unknown: this agent's model-provider configuration cannot be queried from a local file"
                      : "Model providers this agent declares itself; see the Providers view"
                  }
                >
                  {agent.model_providers === null || agent.model_providers === undefined ? (
                    <span aria-label="unknown">—</span>
                  ) : (
                    agent.model_providers
                  )}
                </td>
                <td
                  className="num"
                  title={`${agent.skills_shared} read in from shared directories`}
                >
                  {agent.skills}
                  {agent.skills_shared > 0 ? (
                    <span className="micro"> +{agent.skills_shared}</span>
                  ) : null}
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
                {compact ? null : (
                  <td className="mono" title={agent.binary ?? undefined}>
                    {agent.binary ? shortBinary(agent.binary) : "—"}
                  </td>
                )}
                {compact ? null : <td className="mono">{agent.last_used ?? "—"}</td>}
              </tr>
            );
          })}
        </tbody>
      </table>
    </div>
  );
}

/// Surfaces an agent can be present on. A registry entry detects all three and
/// marks the ones it is not on as `not_found`, so a filter only counts a
/// surface that is actually installed or configured.
const SURFACE_FILTERS: Surface[] = ["desktop", "cli", "ide"];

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

  // Memoised at the producer: `rows` below memoises a sort over this list, and
  // that memo can never hit while this filter hands it a fresh array.
  const agents = useMemo(() => snapshot.agents.filter((agent) => {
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
  }), [snapshot.agents, filter, surfaces, query]);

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
            key={surface}
            className={`chip ${surfaces.includes(surface) ? "on" : ""}`}
            onClick={() => toggleSurface(surface)}
            aria-pressed={surfaces.includes(surface)}
          >
            {SURFACE_WORD[surface]}
          </button>
        ))}
      </FilterChips>

      {narrowed ? (
        <FilterBar shown={agents.length} total={snapshot.counters.agents}>
          Filter: <b>{filter === "all" ? "all states" : filter.replace("_", " ")}</b>
          {surfaces.length > 0 ? (
            <>
              {" "}
              on <b>{surfaces.map((surface) => SURFACE_WORD[surface]).join(" or ")}</b>
            </>
          ) : null}
          {query.trim() ? (
            <>
              {" "}matching <b>“{query.trim()}”</b>
            </>
          ) : null}
        </FilterBar>
      ) : null}

      <div className="section" style={{ marginTop: "var(--space-5)" }}>
        <AgentTable agents={agents} selection={selection} onSelect={onSelect} />
        {agents.length === 0 ? (
          narrowed ? (
            <EmptyState title="No agent matches this filter">
              {snapshot.counters.agents} agents are in the inventory; none match the current filter.
              Clear it to see them all.
            </EmptyState>
          ) : (
            // A first run with nothing found is not a filter miss: it names
            // what was probed, because an empty inventory is a fact about the
            // machine that the reader can check.
            <EmptyState title="No agents were found">
              {snapshot.probes.length === 0 ? (
                <>No registry location resolved on this machine.</>
              ) : (
                <>
                  These locations were probed:{" "}
                  {snapshot.probes.map((probe, index) => (
                    <span key={probe.path}>
                      {index > 0 ? ", " : null}
                      <span className="mono">{probe.path}</span>{" "}
                      <span className="dim">({probe.result})</span>
                    </span>
                  ))}
                  . Install a harness and rescan.
                </>
              )}
            </EmptyState>
          )
        ) : null}
      </div>
    </div>
  );
}
