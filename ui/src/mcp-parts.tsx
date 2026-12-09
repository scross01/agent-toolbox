import { useMemo } from "react";
import { shortPath, TRANSPORT_WORD } from "./format";
import { PowerIcon, TrashIcon } from "./icons";
import type { McpServer } from "./types";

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

/// Which config values actually differ between the agents declaring a server.
/// Mirrors the Rust detector: normalised transport, command, args, URL, env and
/// headers only — never the file, since every agent writes a different format.
function differingMapKeys(
  rows: McpServer[],
  pick: (server: McpServer) => Record<string, string> | undefined,
): string[] {
  const keys = new Set(rows.flatMap((row) => Object.keys(pick(row) ?? {})));
  return Array.from(keys).filter(
    (key) => new Set(rows.map((row) => (pick(row) ?? {})[key] ?? "")).size > 1,
  );
}

export function divergenceFields(servers: McpServer[]): Map<string, string[]> {
  const groups = new Map<string, McpServer[]>();
  for (const server of servers) {
    const rows = groups.get(server.name) ?? [];
    rows.push(server);
    groups.set(server.name, rows);
  }
  const out = new Map<string, string[]>();
  for (const [name, rows] of groups) {
    if (rows.length < 2) continue;
    const differs = (values: string[]) => new Set(values).size > 1;
    const fields: string[] = [];
    if (differs(rows.map((row) => row.transport))) fields.push("transport");
    if (differs(rows.map((row) => row.command ?? ""))) fields.push("command");
    if (differs(rows.map((row) => (row.args ?? []).join(" ")))) fields.push("args");
    if (differs(rows.map((row) => row.url ?? ""))) fields.push("url");
    const env = differingMapKeys(rows, (row) => row.env);
    if (env.length) fields.push(`env (${env.join(", ")})`);
    const headers = differingMapKeys(rows, (row) => row.headers);
    if (headers.length) fields.push(`headers (${headers.join(", ")})`);
    if (fields.length) out.set(name, fields);
  }
  return out;
}
