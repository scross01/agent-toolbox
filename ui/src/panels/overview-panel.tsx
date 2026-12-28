import { AgentMark } from "../agent-mark";
import { TRANSPORT_WORD, shortPath } from "../format";
import { PathRow } from "../mono";
import { Lamp } from "../lamps";
import type { McpServer, Selection, Snapshot, View } from "../types";

/// One server across every agent that declares it.
export function OverviewPanel({
  snapshot,
  id,
  onNavigate,
}: {
  snapshot: Snapshot;
  id: string;
  onNavigate: (view: View, selection?: Selection) => void;
}) {
  // A name in the panel goes where its row lives, as the rail would: select it
  // and open the view that holds it.
  const open = (next: Selection, view: View) => onNavigate(view, next);
  const overview = snapshot.mcp.filter((s) => s.id === id);
  const displayName = overview[0]?.display_name;
  // One line per agent, not per declaration: an agent can list the same server
  // in two files, and the overview is about who has it, not how many times.
  const overviewByAgent = Array.from(
    overview.reduce((map, entry) => {
      const list = map.get(entry.agent) ?? [];
      list.push(entry);
      map.set(entry.agent, list);
      return map;
    }, new Map<string, McpServer[]>()),
  ).map(([id, rows]) => ({
    id,
    rows,
    own: rows.some((row) => !row.shared),
    enabled: rows.some((row) => row.enabled),
  }));
  const overviewAgentCount = overviewByAgent.length;
  const overviewAgentsEnabled = overviewByAgent.filter((entry) => entry.enabled).length;
  const overviewTransports = Array.from(
    new Set(overview.map((s) => TRANSPORT_WORD[s.transport])),
  );
  // The core marks every row of a divergent identity, so any row answers for it.
  const overviewDelta = overview.find((row) => row.divergent?.length)?.divergent ?? [];

  return (
    <>
      <div className="chiprow">
        <Lamp
          tone={overviewAgentsEnabled === overviewAgentCount ? "ok" : "attention"}
          glyph={overviewAgentsEnabled === overviewAgentCount ? "●" : "◐"}
        >
          {overviewAgentsEnabled} of {overviewAgentCount} agents enabled
        </Lamp>
        <span className="micro">{overviewTransports.join(" · ")}</span>
      </div>

      {overviewDelta.length ? (
        <div className="field">
          <span className="micro tone-attention">
            ⚠ defined differently
          </span>
          <span className="value plain">Differs in {overviewDelta.join(", ")}.</span>
        </div>
      ) : null}

      <div className="field">
        <span className="micro">
          Installed in {overviewAgentCount} agent{overviewAgentCount === 1 ? "" : "s"}
        </span>
        {overview.length === 0 ? (
          <span className="value plain faint">
            No agent declares this server.
          </span>
        ) : (
          <div className="inspectgroup">
            {overviewByAgent
              .slice()
              .sort((a, b) => a.id.localeCompare(b.id))
              .map((entry) => {
                const owner = snapshot.agents.find((a) => a.id === entry.id);
                const files = Array.from(new Set(entry.rows.map((row) => row.source.file)));
                // Declared spellings that differ from the canonical label are
                // aliases, listed once each beside the files that declare them.
                const aliases = Array.from(
                  new Set(
                    entry.rows
                      .map((row) => row.name)
                      .filter((declared) => declared !== displayName),
                  ),
                );
                return (
                  <span className="inspectrow" key={entry.id}>
                    <span className="inspecttop">
                      <AgentMark
                        id={entry.id}
                        size={12}
                        title={owner?.name ?? entry.id}
                      />
                      <button
                        type="button"
                        className="listname"
                        title={`View ${owner?.name ?? entry.id}`}
                        onClick={() => open({ kind: "agent", id: entry.id }, "agents")}
                      >
                        {owner?.name ?? entry.id}
                      </button>
                      <span className={`stamp ${entry.own ? "" : "config_only"}`}>
                        {entry.own ? "own" : "read in"}
                      </span>
                      <span className={`stamp ${entry.enabled ? "installed" : "disabled"}`}>
                        {entry.enabled ? "enabled" : "disabled"}
                      </span>
                    </span>
                    <PathRow
                      path={files.join("\n")}
                      text={files.length === 1 ? shortPath(files[0], "file") : `${files.length} files`}
                      label={files.length === 1 ? "file path" : "file paths"}
                      title={files.join("\n")}
                    />
                    {aliases.map((alias) => (
                      <span className="micro dim" key={alias}>
                        Configured as {alias}
                      </span>
                    ))}
                  </span>
                );
              })}
          </div>
        )}
      </div>
    </>
  );
}
