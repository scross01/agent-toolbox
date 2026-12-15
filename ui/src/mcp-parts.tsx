import { useMemo } from "react";
import { TRANSPORT_WORD } from "./format";
import { PowerIcon, TrashIcon } from "./icons";
import { groupByPath, PathRow } from "./mono";
import type { McpServer, Selection } from "./types";

/// Every declaration of one server name for one agent, keyed `${name}:${agent}`.
/// The matrix asks this once per cell and once per arrow-key step, so it is
/// built once per snapshot instead of filtering the whole list each time.
/// Declarations keep their input order: the first is the port's target.
export function indexServers(servers: McpServer[]): Map<string, McpServer[]> {
  const index = new Map<string, McpServer[]>();
  for (const server of servers) {
    const key = `${server.name}:${server.agent}`;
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

/// The row a port stands for. A selection that names this cell keeps its file,
/// so the port does not jump to the other declaration while the panel is open;
/// an unknown file falls back to the first declaration.
export function portTarget(rows: McpServer[], selectedFile: string | undefined): McpServer | undefined {
  if (selectedFile !== undefined) {
    return rows.find((server) => server.source.file === selectedFile) ?? rows[0];
  }
  return rows[0];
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

/// The fields on which the core found the declarations differ. The comparison
/// is a fact, so the core makes it and this only reads it; two implementations
/// of the same rule could disagree.
export function divergenceFields(servers: McpServer[]): Map<string, string[]> {
  const out = new Map<string, string[]>();
  for (const server of servers) {
    if (server.divergent?.length && !out.has(server.name)) {
      out.set(server.name, server.divergent);
    }
  }
  return out;
}
