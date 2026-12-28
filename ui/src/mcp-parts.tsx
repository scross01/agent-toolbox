import { useMemo } from "react";
import { TRANSPORT_WORD } from "./format";
import { PowerIcon, TrashIcon } from "./icons";
import { groupByPath, PathRow } from "./mono";
import type { Agent, McpServer, Selection, Transport } from "./types";

/// Every declaration of one server identity for one agent, keyed `${id}:${agent}`.
/// The matrix asks this once per cell and once per arrow-key step, so it is
/// built once per snapshot instead of filtering the whole list each time.
/// Declarations keep their input order: the first is the port's target.
export function indexServers(servers: McpServer[]): Map<string, McpServer[]> {
  const index = new Map<string, McpServer[]>();
  for (const server of servers) {
    const key = `${server.id}:${server.agent}`;
    const rows = index.get(key);
    if (rows) rows.push(server);
    else index.set(key, [server]);
  }
  return index;
}

/// MCP servers use the same two-line rows as skills, grouped by the file that
/// declares them so a shared config file is read and copied once. A disabled
/// server is not an error, just off, so it keeps its row and wears an `Off`
/// stamp rather than moving to a separate section.
///
/// A server the agent owns takes two action icons: a power switch, which plans
/// an enable or a disable, and a bin. The core says whether this file can be
/// edited at all (`writable`), so a row it cannot write carries neither.
export function McpGroups({
  entries,
  onToggle,
  onDelete,
  onOpen,
}: {
  entries: McpServer[];
  onToggle?: (server: McpServer, enabled: boolean) => void;
  onDelete?: (server: McpServer) => void;
  /// A click on the name opens that server's own panel, so a reader can move
  /// from an agent to the entry it declares without using the rail.
  onOpen: (server: McpServer) => void;
}) {
  const groups = useMemo(
    () =>
      groupByPath(
        [...entries].sort(
          (a, b) => a.name.localeCompare(b.name) || a.source.file.localeCompare(b.source.file),
        ),
        (server) => server.source.file,
      ),
    [entries],
  );

  return (
    <>
      {groups.map(([file, rows]) => (
        <div className="extgroup" key={file}>
          <PathRow path={file} label="server file" />
          {rows.map((mcp) => (
            <span className="inspectrow" key={`${mcp.name}:${mcp.source.file}`}>
              <span className="inspecttop">
                <button
                  type="button"
                  className="listname"
                  title={`View ${mcp.name} in ${mcp.source.file}`}
                  onClick={() => onOpen(mcp)}
                >
                  {mcp.name}
                </button>
                <span className="micro dim">{TRANSPORT_WORD[mcp.transport]}</span>
                {!mcp.enabled ? <span className="stamp off">Off</span> : null}
                {mcp.writable && onToggle && onDelete ? (
                  <>
                    <button
                      className="copybtn"
                      title={
                        mcp.enabled
                          ? `Disable ${mcp.name} in ${mcp.source.file}…`
                          : `Enable ${mcp.name} in ${mcp.source.file}…`
                      }
                      aria-label={`${mcp.enabled ? "Disable" : "Enable"} ${mcp.name} in ${mcp.source.file}`}
                      onClick={() => onToggle(mcp, !mcp.enabled)}
                    >
                      <PowerIcon />
                    </button>
                    <button
                      className="copybtn danger"
                      title={`Delete ${mcp.name} from ${mcp.source.file}…`}
                      aria-label={`Delete ${mcp.name} from ${mcp.source.file}`}
                      onClick={() => onDelete(mcp)}
                    >
                      <TrashIcon />
                    </button>
                  </>
                ) : null}
              </span>
            </span>
          ))}
        </div>
      ))}
    </>
  );
}

export type PortState = "wired" | "disabled" | "absent" | "divergent";

export function portState(server: McpServer | undefined, divergent: boolean): PortState {
  if (!server) return "absent";
  if (!server.enabled) return "disabled";
  return divergent ? "divergent" : "wired";
}

/// The row a port stands for. A selection that names one declaration keeps it,
/// so the port does not jump to another declaration while the panel is open;
/// a declaration that is gone falls back to the first.
export function portTarget(
  rows: McpServer[],
  selected: { name: string; file: string } | undefined,
): McpServer | undefined {
  if (selected !== undefined) {
    return (
      rows.find(
        (server) => server.name === selected.name && server.source.file === selected.file,
      ) ?? rows[0]
    );
  }
  return rows[0];
}

/// The transports keep the fixed order the matrix reads in, whatever order
/// the declarations arrived in.
export const TRANSPORT_ORDER: Transport[] = ["http", "sse", "stdio", "in_process"];

/// The transports to show, one toggle each. A row is visible when any of its
/// transports is on, so a server declared over both http and sse stays while
/// either of those is on.
export type TransportOn = Record<Transport, boolean>;

export function allTransportsOn(): TransportOn {
  return { http: true, sse: true, stdio: true, in_process: true };
}

export function rowShown(row: ServerRow, on: TransportOn): boolean {
  return row.transports.some((kind) => on[kind]);
}

/// One matrix row per identity, labelled by the core's canonical display name
/// and sorted case-insensitively. When two rows share a display name, each
/// carries the core's subtitle so they can be told apart; the UI never parses
/// URLs or commands to compute one. Transports come from the declarations, so
/// a row whose agents disagree still names each transport it uses.
export interface ServerRow {
  id: string;
  displayName: string;
  subtitle?: string;
  transports: Transport[];
}

export function serverRows(servers: McpServer[]): ServerRow[] {
  const rows = new Map<string, ServerRow>();
  const transports = new Map<string, Set<Transport>>();
  for (const server of servers) {
    let row = rows.get(server.id);
    if (!row) {
      row = { id: server.id, displayName: server.display_name, transports: [] };
      rows.set(server.id, row);
      transports.set(server.id, new Set());
    }
    transports.get(server.id)?.add(server.transport);
  }
  const list = Array.from(rows.values());
  const counts = new Map<string, number>();
  for (const row of list) {
    const key = row.displayName.toLowerCase();
    counts.set(key, (counts.get(key) ?? 0) + 1);
  }
  for (const row of list) {
    if ((counts.get(row.displayName.toLowerCase()) ?? 0) > 1) {
      const source = servers.find((server) => server.id === row.id);
      if (source) row.subtitle = source.subtitle;
    }
    const kinds = transports.get(row.id);
    row.transports = TRANSPORT_ORDER.filter((kind) => kinds?.has(kind));
  }
  return list.sort(
    (a, b) =>
      a.displayName.localeCompare(b.displayName, undefined, { sensitivity: "base" }) ||
      a.id.localeCompare(b.id),
  );
}

/// The columns the matrix can show: agents that declare an MCP server and have
/// an MCP config to show. A not-found agent has no config, so it is never a
/// column even when a shared reader attributes a server to it.
export function mcpColumnAgents(agents: Agent[], servers: McpServer[]): Agent[] {
  const withServers = new Set(servers.map((server) => server.agent));
  return agents
    .filter((agent) => agent.state !== "not_found" && withServers.has(agent.id))
    .sort((a, b) => a.name.localeCompare(b.name));
}

/// The columns without the config-only agents: a column filter that leaves
/// only agents installed on this machine.
export function withoutConfigOnly(agents: Agent[]): Agent[] {
  return agents.filter((agent) => agent.state !== "config_only");
}

/// The columns, in the same order, that still declare at least one of `rows`.
export function agentsWithRows(
  agents: Agent[],
  rows: ServerRow[],
  index: Map<string, McpServer[]>,
): Agent[] {
  return agents.filter((agent) =>
    rows.some((row) => (index.get(`${row.id}:${agent.id}`)?.length ?? 0) > 0),
  );
}

/// A port is marked only for the declaration the panel is showing: same name,
/// same agent, same file.
export function portSelected(server: McpServer | undefined, selection: Selection | null): boolean {
  return Boolean(
    server &&
      selection?.kind === "server" &&
      selection.name === server.name &&
      selection.agent === server.agent &&
      selection.file === server.source.file,
  );
}

/// The fields on which the core found the declarations differ, keyed by
/// server identity. The comparison is a fact, so the core makes it and this
/// only reads it; two implementations of the same rule could disagree.
export function divergenceFields(servers: McpServer[]): Map<string, string[]> {
  const out = new Map<string, string[]>();
  for (const server of servers) {
    if (server.divergent?.length && !out.has(server.id)) {
      out.set(server.id, server.divergent);
    }
  }
  return out;
}
