import { useEffect, useMemo, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { AgentMark } from "../agent-mark";
import { EmptyState } from "../empty-state";
import { shortName, TRANSPORT_WORD } from "../format";
import {
  agentsWithRows,
  allTransportsOn,
  divergenceFields,
  indexServers,
  mcpColumnAgents,
  portSelected,
  portState,
  portTarget,
  rowShown,
  serverRows,
  withoutConfigOnly,
  TRANSPORT_ORDER,
  type PortState,
} from "../mcp-parts";
import { reveal } from "../reveal";
import type { McpServer } from "../types";
import { agentName as agentNameIn, type ViewProps } from "../view-shared";

export function McpView({
  snapshot,
  selection,
  onSelect,
  onToggleServer,
  onNavigate,
  onRescan,
}: ViewProps) {
  /// Every declaration one agent makes of one identity. A few agents list the
  /// same server in two files, and each declaration is its own target. The
  /// index is built once per snapshot; a cell is a lookup, not a scan.
  const index = useMemo(() => indexServers(snapshot.mcp), [snapshot.mcp]);
  const declaredIn = (id: string, agentId: string) =>
    index.get(`${id}:${agentId}`) ?? [];

  const agents = useMemo(
    () => mcpColumnAgents(snapshot.agents, snapshot.mcp),
    [snapshot],
  );

  const divergent = useMemo(() => divergenceFields(snapshot.mcp), [snapshot.mcp]);

  const rows = useMemo(() => serverRows(snapshot.mcp), [snapshot.mcp]);

  /// Rows whose every declaration belongs to a hidden (not-found) agent are
  /// not shown either: that agent has no config to show a port for.
  const matrixRows = useMemo(
    () =>
      rows.filter((row) =>
        agents.some(
          (agent) => (index.get(`${row.id}:${agent.id}`)?.length ?? 0) > 0,
        ),
      ),
    [rows, agents, index],
  );

  /// Filters are presentation: they narrow the rows and columns drawn, never
  /// the page head count or any core fact. Each transport present in the
  /// snapshot gets a toggle, in the matrix's fixed order.
  const [transportOn, setTransportOn] = useState(allTransportsOn);
  const [hideEmpty, setHideEmpty] = useState(false);
  const [hideConfigOnly, setHideConfigOnly] = useState(false);
  const configOnly = useMemo(
    () => agents.filter((agent) => agent.state === "config_only"),
    [agents],
  );
  const shownAgents = useMemo(
    () => (hideConfigOnly ? withoutConfigOnly(agents) : agents),
    [hideConfigOnly, agents],
  );
  const presentTransports = useMemo(
    () =>
      TRANSPORT_ORDER.filter((kind) =>
        matrixRows.some((row) => row.transports.includes(kind)),
      ),
    [matrixRows],
  );
  const filtered = presentTransports.some((kind) => !transportOn[kind]);
  const transportRows = useMemo(
    () => (filtered ? matrixRows.filter((row) => rowShown(row, transportOn)) : matrixRows),
    [filtered, matrixRows, transportOn],
  );
  /// The columns are filtered first: a row declared only by a hidden
  /// config-only agent has no visible port, so it leaves the table too.
  const visibleRows = useMemo(
    () =>
      hideConfigOnly
        ? transportRows.filter((row) =>
            shownAgents.some(
              (agent) => (index.get(`${row.id}:${agent.id}`)?.length ?? 0) > 0,
            ),
          )
        : transportRows,
    [hideConfigOnly, transportRows, shownAgents, index],
  );
  const visibleAgents = useMemo(
    () => (hideEmpty ? agentsWithRows(shownAgents, visibleRows, index) : shownAgents),
    [hideEmpty, shownAgents, visibleRows, index],
  );
  const toggleTransport = (kind: (typeof TRANSPORT_ORDER)[number]) =>
    setTransportOn((current) => ({ ...current, [kind]: !current[kind] }));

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
    let row = visibleRows.findIndex((entry) => entry.id === id);
    let column = visibleAgents.findIndex((agent) => agent.id === agentId);
    for (;;) {
      row += rowStep;
      column += agentStep;
      if (
        row < 0 ||
        column < 0 ||
        row >= visibleRows.length ||
        column >= visibleAgents.length
      ) {
        return;
      }
      if (declaredIn(visibleRows[row].id, visibleAgents[column].id).length === 0) continue;
      const port = Array.from(
        tableRef.current?.querySelectorAll<HTMLButtonElement>(".port") ?? [],
      ).find(
        (button) =>
          button.dataset.id === visibleRows[row].id &&
          button.dataset.agent === visibleAgents[column].id,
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
          action={
            <button type="button" className="btn" onClick={onRescan}>
              Rescan
            </button>
          }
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
        {presentTransports.length > 1 ||
        filtered ||
        agents.length > 1 ||
        configOnly.length > 0 ||
        hideConfigOnly ? (
          <div className="mcp-filter" role="group" aria-label="Filter MCP table">
            {presentTransports.length > 1 || filtered ? (
              <>
                <span className="micro faint">transport</span>
                {presentTransports.map((kind) => (
                  <button
                    type="button"
                    key={kind}
                    className={`chip ${transportOn[kind] ? "on" : ""}`}
                    aria-pressed={transportOn[kind]}
                    onClick={() => toggleTransport(kind)}
                  >
                    {TRANSPORT_WORD[kind]}
                  </button>
                ))}
              </>
            ) : null}
            {configOnly.length > 0 || hideConfigOnly ? (
              <>
                {presentTransports.length > 1 || filtered ? (
                  <span className="chip-sep" aria-hidden="true" />
                ) : null}
                <button
                  type="button"
                  className={`chip ${hideConfigOnly ? "on" : ""}`}
                  aria-pressed={hideConfigOnly}
                  title="Hide agent columns that have config only and are not installed"
                  onClick={() => setHideConfigOnly((current) => !current)}
                >
                  Hide config-only columns
                </button>
              </>
            ) : null}
            {agents.length > 1 ? (
              <>
                {presentTransports.length > 1 ||
                filtered ||
                configOnly.length > 0 ||
                hideConfigOnly ? (
                  <span className="chip-sep" aria-hidden="true" />
                ) : null}
                <button
                  type="button"
                  className={`chip ${hideEmpty ? "on" : ""}`}
                  aria-pressed={hideEmpty}
                  title="Hide agent columns with no MCP server in the current transport filter"
                  onClick={() => setHideEmpty((current) => !current)}
                >
                  Hide empty columns
                </button>
              </>
            ) : null}
            {filtered ? (
              <span className="mcp-filter-count micro dim">
                Showing {visibleRows.length} of {matrixRows.length}
                <button
                  type="button"
                  className="btn"
                  onClick={() => setTransportOn(allTransportsOn())}
                >
                  Show all
                </button>
              </span>
            ) : null}
          </div>
        ) : null}
        <div className="matrix-wrap">
          <table className="jack" ref={tableRef} onKeyDown={onPortKey}>
            <caption className="sr-only">MCP servers by agent</caption>
            <thead>
              <tr>
                <th className="corner" scope="col">
                  <span className="micro">Server</span>
                </th>
                <th className="transport-col" scope="col">
                  <span className="micro">Transport</span>
                </th>
                {visibleAgents.map((agent) => (
                  <th
                    key={agent.id}
                    scope="col"
                    className={`agent-col state-${agent.state} ${agentSelected(agent.id) ? "on" : ""}`}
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
              {visibleRows.length === 0 ? (
                <tr>
                  <td className="matrix-empty" colSpan={visibleAgents.length + 2}>
                    {filtered
                      ? "No servers use the selected transports."
                      : "No servers are declared by the installed agents."}
                  </td>
                </tr>
              ) : null}
              {visibleRows.map((row) => {
                const fields = divergent.get(row.id);
                return (
                <tr key={row.id} className={rowSelected(row.id) ? "rowsel" : ""}>
                  <th scope="row" className="name">
                    <span className="servercell">
                      <button
                        className="servername"
                        title={
                          fields
                            ? `Overview of ${row.displayName}. Differs in ${fields.join(", ")}`
                            : `Overview of ${row.displayName}`
                        }
                        onClick={() => onSelect({ kind: "server_overview", id: row.id })}
                      >
                        {row.displayName}
                      </button>
                      {row.subtitle ? (
                        <span className="serversub" title={row.subtitle}>
                          {row.subtitle}
                        </span>
                      ) : null}
                    </span>
                  </th>
                  <td className="transport-col">
                    <span className="micro">
                      {row.transports.map((kind) => TRANSPORT_WORD[kind]).join(" · ")}
                    </span>
                  </td>
                  {visibleAgents.map((agent) => {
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
                    const state: PortState = portState(server, fields !== undefined);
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
