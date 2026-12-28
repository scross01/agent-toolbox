import { useEffect, useMemo, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { AgentMark } from "../agent-mark";
import { EmptyState } from "../empty-state";
import { shortName } from "../format";
import { Lamp } from "../lamps";
import { divergenceFields, indexServers, portSelected, portState, portTarget, serverRows, type PortState } from "../mcp-parts";
import { reveal } from "../reveal";
import type { McpServer } from "../types";
import { agentName as agentNameIn, type ViewProps } from "../view-shared";

export function McpView({ snapshot, selection, onSelect, onToggleServer, onNavigate }: ViewProps) {
  const agents = useMemo(() => {
    const withServers = new Set(snapshot.mcp.map((server) => server.agent));
    return snapshot.agents
      .filter((agent) => withServers.has(agent.id))
      .sort((a, b) => a.name.localeCompare(b.name));
  }, [snapshot]);

  const divergent = useMemo(() => divergenceFields(snapshot.mcp), [snapshot.mcp]);

  const rows = useMemo(() => serverRows(snapshot.mcp), [snapshot.mcp]);

  /// Every declaration one agent makes of one identity. A few agents list the
  /// same server in two files, and each declaration is its own target. The
  /// index is built once per snapshot; a cell is a lookup, not a scan.
  const index = useMemo(() => indexServers(snapshot.mcp), [snapshot.mcp]);
  const declaredIn = (id: string, agentId: string) =>
    index.get(`${id}:${agentId}`) ?? [];

  const agentSelected = (agentId: string) =>
    selection?.kind === "agent" && selection.id === agentId;

  /// A row is a server across every agent, so its panel is the overview; one
  /// agent's config stays a click on that agent's port.
  const rowSelected = (id: string) =>
    selection?.kind === "server_overview" && selection.id === id;

  /// The snippet a port previews. It is fixed to the window: the matrix scrolls
  /// inside its own box, and a tooltip inside that box would be clipped.
  const [preview, setPreview] = useState<{
    server: McpServer;
    left: number;
    top: number;
  } | null>(null);

  const showPreview = (server: McpServer, port: HTMLElement) => {
    const rect = port.getBoundingClientRect();
    const width = 360;
    const margin = 8;
    const beside = rect.right + margin;
    const left =
      beside + width <= window.innerWidth - margin
        ? beside
        : Math.max(margin, rect.left - width - margin);
    const top = Math.max(margin, Math.min(rect.top - 6, window.innerHeight - 240));
    setPreview({ server, left, top });
  };

  // A wheel scroll moves the port from under the pointer; the preview follows
  // nothing. A scroll from focusing a port is not a wheel, so it keeps its
  // preview.
  useEffect(() => {
    if (!preview) return;
    const clear = () => setPreview(null);
    window.addEventListener("wheel", clear, { capture: true, passive: true });
    return () => window.removeEventListener("wheel", clear, true);
  }, [preview]);

  const agentName = (id: string) => agentNameIn(snapshot.agents, id);

  // The same agent may declare the identity more than once. The port stands
  // for one declaration; the preview names the rest so two are not read as one.
  const previewOthers = preview
    ? declaredIn(preview.server.id, preview.server.agent).filter(
        (row) => row !== preview.server,
      )
    : [];

  /// Arrow keys move focus across the declared ports, skipping a cell with no
  /// server. Enter then opens the port, as on any button. The table is the
  /// reference so a query never reaches another matrix.
  const tableRef = useRef<HTMLTableElement>(null);

  const movePortFocus = (
    id: string,
    agentId: string,
    rowStep: number,
    agentStep: number,
  ) => {
    let row = rows.findIndex((entry) => entry.id === id);
    let column = agents.findIndex((agent) => agent.id === agentId);
    for (;;) {
      row += rowStep;
      column += agentStep;
      if (
        row < 0 ||
        column < 0 ||
        row >= rows.length ||
        column >= agents.length
      ) {
        return;
      }
      if (declaredIn(rows[row].id, agents[column].id).length === 0) continue;
      const port = Array.from(
        tableRef.current?.querySelectorAll<HTMLButtonElement>(".port") ?? [],
      ).find(
        (button) =>
          button.dataset.id === rows[row].id &&
          button.dataset.agent === agents[column].id,
      );
      port?.focus();
      return;
    }
  };

  const onPortKey = (event: React.KeyboardEvent<HTMLTableElement>) => {
    const port = (event.target as HTMLElement).closest<HTMLButtonElement>(".port");
    const { id, agent } = port?.dataset ?? {};
    if (!port || port.disabled || !id || !agent) return;
    const step: Record<string, [number, number]> = {
      ArrowLeft: [0, -1],
      ArrowRight: [0, 1],
      ArrowUp: [-1, 0],
      ArrowDown: [1, 0],
    };
    const delta = step[event.key];
    if (!delta) return;
    event.preventDefault();
    movePortFocus(id, agent, delta[0], delta[1]);
  };

  if (snapshot.mcp.length === 0) {
    return (
      <div className="canvas-inner">
        <h1 className="page-title">MCP</h1>
        <EmptyState
          title="No MCP servers are configured"
          action={<button className="btn">Add a harness</button>}
        >
          {snapshot.probes.length === 0 ? (
            <>No registry location resolved on this machine.</>
          ) : (
            <>
              Checked {snapshot.probes.length} registry locations, including{" "}
              {snapshot.probes.slice(0, 3).map((probe, index) => (
                <span key={probe.path}>
                  {index > 0 ? (index === 2 ? " and " : ", ") : null}
                  <span className="mono">{probe.path}</span>
                </span>
              ))}
              . None declared a server.
            </>
          )}
        </EmptyState>
      </div>
    );
  }

  return (
    <div className="canvas-inner maxw-none">
      <div className="page-head">
        <h1 className="page-title">MCP</h1>
        <span className="micro meta">
          {rows.length} servers · {agents.length} agents
        </span>
      </div>

      <div className="section stack-4">
        <div className="matrix-wrap">
          <table className="jack" ref={tableRef} onKeyDown={onPortKey}>
            <caption className="sr-only">MCP servers by agent</caption>
            <thead>
              <tr>
                <th className="corner" scope="col">
                  <span className="micro">Server</span>
                </th>
                {agents.map((agent) => (
                  <th
                    key={agent.id}
                    scope="col"
                    className={`agent-col ${agentSelected(agent.id) ? "on" : ""}`}
                  >
                    <button
                      className="agent-head"
                      title={`View ${agent.name}`}
                      aria-label={`View ${agent.name}`}
                      onClick={() => onNavigate("agents", { kind: "agent", id: agent.id })}
                    >
                      <AgentMark id={agent.id} size={16} title={agent.name} />
                      <span className="short">{shortName(agent.name)}</span>
                    </button>
                  </th>
                ))}
              </tr>
            </thead>
            <tbody>
              {rows.map((row) => {
                return (
                <tr key={row.id} className={rowSelected(row.id) ? "rowsel" : ""}>
                  <th scope="row" className="name">
                    <button
                      className="servername"
                      title={`Overview of ${row.displayName}`}
                      onClick={() => onSelect({ kind: "server_overview", id: row.id })}
                    >
                      {row.displayName}
                    </button>
                    {row.subtitle ? (
                      <span className="micro dim">{row.subtitle}</span>
                    ) : null}
                    {divergent.has(row.id) ? (
                      <span
                        className="ml-2"
                        title={`differs in ${divergent.get(row.id)!.join(", ")}`}
                      >
                        <Lamp tone="attention" glyph="⚠">
                          <span className="micro">divergent</span>
                        </Lamp>
                      </span>
                    ) : null}
                  </th>
                  {agents.map((agent) => {
                    const declarations = declaredIn(row.id, agent.id);
                    const selectedDeclaration =
                      selection?.kind === "server"
                        ? declarations.find(
                            (entry) =>
                              entry.name === selection.name &&
                              entry.agent === selection.agent &&
                              entry.source.file === selection.file,
                          )
                        : undefined;
                    const server = portTarget(
                      declarations,
                      selectedDeclaration
                        ? {
                            name: selectedDeclaration.name,
                            file: selectedDeclaration.source.file,
                          }
                        : undefined,
                    );
                    const state: PortState = portState(server, divergent.has(row.id));
                    const word =
                      state === "wired"
                        ? "wired"
                        : state === "disabled"
                          ? "disabled"
                          : state === "divergent"
                            ? "divergent"
                            : "absent";
                    return (
                      <td
                        className="port-cell"
                        key={agent.id}
                        ref={portSelected(server, selection) ? reveal : undefined}
                      >
                        <button
                          className={`port ${state} ${portSelected(server, selection) ? "selected" : ""}`}
                          data-id={row.id}
                          data-agent={agent.id}
                          aria-label={`${row.displayName}, ${agent.name}, ${word}${
                            server ? `, ${server.source.file}` : ""
                          }`}
                          disabled={!server}
                          onClick={() => {
                            if (!server) return;
                            onSelect({
                              kind: "server",
                              name: server.name,
                              agent: agent.id,
                              file: server.source.file,
                            });
                          }}
                          onDoubleClick={() => {
                            if (server?.writable) onToggleServer(server, !server.enabled);
                          }}
                          onMouseEnter={(event) => {
                            if (server) showPreview(server, event.currentTarget);
                          }}
                          onMouseLeave={() => setPreview(null)}
                          onFocus={(event) => {
                            if (server) showPreview(server, event.currentTarget);
                          }}
                          onBlur={() => setPreview(null)}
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
        <p className="dim text-code stack-3">
          Select a port to open its source in the inspector. Double-click toggles a server, always
          behind a diff.
        </p>
      </div>
      {preview
        ? createPortal(
            <div
              className="port-preview"
              // inline: the preview sits beside the port it was opened from.
              style={{ left: preview.left, top: preview.top }}
              aria-hidden="true"
            >
              <span className="micro">
                {agentName(preview.server.agent)} · {preview.server.source.file}
                {preview.server.source.line ? "" : " · normalised form"}
              </span>
              {previewOthers.length ? (
                <span className="micro also">
                  Also declared in {previewOthers.map((row) => row.source.file).join(", ")}
                </span>
              ) : null}
              <pre>{preview.server.snippet}</pre>
            </div>,
            document.body,
          )
        : null}
    </div>
  );
}
