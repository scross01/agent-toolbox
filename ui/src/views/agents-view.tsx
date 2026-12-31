import { useMemo, useState } from "react";
import { AgentMark } from "../agent-mark";
import { EmptyState } from "../empty-state";
import { SURFACE_WORD, shortBinary } from "../format";
import { Stamp } from "../lamps";
import { Dash } from "../mono";
import { reveal } from "../reveal";
import type { Agent, Selection, Surface, UsageState } from "../types";
import {
  compareRows,
  FilterBar,
  FilterChips,
  SortHeader,
  ViewProps,
  useRowKeys,
} from "../view-shared";

/// Which surfaces are installed, side by side: `CLI`, `Desktop`, `CLI Desktop`.
/// A vendor that ships both is the case this column exists for.
function SurfaceChips({ agent }: { agent: Agent }) {
  const installed = agent.surfaces.filter((s) => s.state === "installed");
  const configured = agent.surfaces.filter((s) => s.state === "config_only");
  const shown = installed.length ? installed : configured;
  if (shown.length === 0) return <Dash />;
  return (
    <span className="surfaces">
      {shown.map((surface) => (
        <span
          key={surface.surface}
          className={`stamp ${installed.length ? "installed" : "config_only"}`}
        >
          {SURFACE_WORD[surface.surface]}
        </span>
      ))}
    </span>
  );
}

/// The tooltip of a count that may be unknown: an absent number is either a
/// source this build cannot read or one that failed.
function countTitle(count: number | null | undefined, source: string): string {
  if (count === null) return `Unknown: ${source} that could declare these could not be read`;
  if (count === undefined) return `Unknown: this snapshot does not carry the count`;
  return `${count} in this agent's own files`;
}

/// A count cell. A real zero prints as `0`; a dash means the count is unknown,
/// with the reason in the title, so the two are never read as each other.
function CountCell({
  count,
  title,
  suffix,
}: {
  count: number | null | undefined;
  title: string;
  suffix?: number;
}) {
  const shared = suffix !== undefined && suffix > 0;
  return (
    <td className="num" title={title}>
      {count == null ? (
        <span role="img" aria-label="unknown">
          <Dash />
        </span>
      ) : (
        count
      )}
      {shared ? <span className="micro"> +{suffix}</span> : null}
    </td>
  );
}

export function AgentTable({
  agents,
  selection,
  onSelect,
  usage,
}: {
  agents: Agent[];
  selection: Selection;
  onSelect: (selection: Selection) => void;
  usage?: UsageState;
}) {
  const [sort, setSort] = useState<{ key: keyof Agent | "state"; dir: 1 | -1 }>({ key: "name", dir: 1 });
  // With Agents View unavailable there is nothing to report: every cell would
  // be a dash or an unwatched mark, so the Sessions and Last used columns go
  // rather than repeating the same unknown down the table.
  const showUsage = usage?.available === true;

  const rows = useMemo(() => {
    const copy = [...agents];
    copy.sort((a, b) =>
      compareRows(
        a,
        b,
        (row) => row[sort.key as keyof Agent] as string | number | null | undefined,
        sort.dir,
        (x, y) => x.name.localeCompare(y.name),
      ),
    );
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
    <SortHeader
      label={label}
      numeric={numeric}
      active={sort.key === key}
      dir={sort.dir}
      onClick={() => setSort((s) => ({ key, dir: s.key === key ? (s.dir === 1 ? -1 : 1) : 1 }))}
    />
  );

  return (
    <div className="tablewrap">
      <table className="data">
        <thead>
          <tr>
            {header("name", "Agent")}
            {header("state", "State")}
            <th scope="col">Surfaces</th>
            {header("model_providers", "Providers", true)}
            {header("skills", "Skills", true)}
            {header("mcp_servers", "MCP", true)}
            {header("plugins", "Plugins", true)}
            {header("hooks", "Hooks", true)}
            <th scope="col">Binary</th>
            {showUsage ? header("sessions", "Sessions", true) : null}
            {showUsage ? header("last_used", "Last used") : null}
          </tr>
        </thead>
        <tbody>
          {rows.map((agent) => {
            const isSelected = selection?.kind === "agent" && selection.id === agent.id;
            // A not-found agent has no configuration to count: the cell reads
            // as a dash, where a zero would claim the sources were read and
            // held nothing. Installed and config-only rows keep real zeros.
            const notFound = agent.state === "not_found";
            const count = (
              value: number | null | undefined,
              title: string,
              suffix?: number,
            ) => (
              <CountCell
                count={notFound ? null : value}
                title={
                  notFound
                    ? "Not found: this agent is not installed, so there is nothing to count"
                    : title
                }
                suffix={notFound ? undefined : suffix}
              />
            );
            return (
              <tr
                key={agent.id}
                ref={isSelected ? reveal : undefined}
                className={[isSelected ? "selected" : "", agent.discontinued ? "muted" : ""]
                  .filter(Boolean)
                  .join(" ")}
                tabIndex={0}
                aria-current={isSelected ? "true" : undefined}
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
                {count(
                  agent.model_providers,
                  agent.model_providers === null || agent.model_providers === undefined
                    ? "Unknown: this agent's model-provider configuration cannot be queried from a local file"
                    : "Model providers this agent declares itself; see the Providers view",
                )}
                {count(
                  agent.skills,
                  `${agent.skills_shared} read in from shared directories`,
                  agent.skills_shared,
                )}
                {count(
                  agent.mcp_servers,
                  agent.mcp_servers === null
                    ? "Unknown: this agent's MCP configuration could not be read, or it is stored in an app database Agent Toolbox does not open"
                    : `${agent.mcp_shared} read in from other agents`,
                  agent.mcp_shared,
                )}
                {count(agent.plugins, countTitle(agent.plugins, "a plugin source"))}
                {count(agent.hooks, countTitle(agent.hooks, "a hook source"))}
                <td className="mono" title={agent.binary ?? undefined}>
                  {agent.binary ? shortBinary(agent.binary) : <Dash />}
                </td>
                {showUsage ? (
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
                      <span
                        role="img"
                        aria-label="unknown"
                        title="Agents View did not report a session count"
                      >
                        <Dash />
                      </span>
                    )}
                  </td>
                ) : null}
                {showUsage ? (
                  <td className="mono">{agent.last_used ?? <Dash />}</td>
                ) : null}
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
    <div className="canvas-inner maxw-none">
      <div className="page-head">
        <h1 className="page-title">Agents</h1>
        <span className="micro meta">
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
        <span className="micro self-center faint">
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

      <div className="section stack-5">
        <AgentTable
          agents={agents}
          selection={selection}
          onSelect={onSelect}
          usage={snapshot.usage}
        />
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
