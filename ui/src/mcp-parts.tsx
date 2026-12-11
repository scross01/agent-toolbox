import { useMemo } from "react";
import { shortPath, TRANSPORT_WORD } from "./format";
import { PowerIcon, TrashIcon } from "./icons";
import type { McpServer } from "./types";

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

/// MCP servers use the same two-line rows as skills. The state is the group
/// heading (a disabled server is not an error, just off), which leaves the row
/// free for the name, the transport and the file it came from.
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
  const groups = useMemo(() => {
    const by = new Map<boolean, McpServer[]>();
    for (const entry of entries) {
      const list = by.get(entry.enabled) ?? [];
      list.push(entry);
      by.set(entry.enabled, list);
    }
    return [...by.entries()]
      .sort((a, b) => Number(b[0]) - Number(a[0]))
      .map(([enabled, rows]) => ({
        enabled,
        rows: [...rows].sort(
          (a, b) => a.name.localeCompare(b.name) || a.source.file.localeCompare(b.source.file),
        ),
      }));
  }, [entries]);

  return (
    <>
      {groups.map((group) => (
        <div className="inspectgroup" key={String(group.enabled)}>
          <span className="inspectgroup-head">
            <span
              className="statekey"
              style={{
                background: group.enabled ? "var(--lamp-ok)" : "var(--lamp-disabled)",
              }}
            />
            <span className="micro">{group.enabled ? "enabled" : "disabled"}</span>
            <span className="micro dim">{group.rows.length}</span>
          </span>
          {group.rows.map((mcp) => (
            <span className="inspectrow" key={`${mcp.name}:${mcp.source.file}`}>
              <span className="inspecttop">
                <button
                  type="button"
                  className="listname"
                  title={`Open ${mcp.name} in ${mcp.source.file}`}
                  onClick={() => onOpen(mcp)}
                >
                  {mcp.name}
                </button>
                <span className="micro dim">{TRANSPORT_WORD[mcp.transport]}</span>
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
              <span className="inspectpath" title={mcp.source.file}>
                {shortPath(mcp.source.file, "file")}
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
