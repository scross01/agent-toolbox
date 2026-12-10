import { useEffect, useMemo, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { AgentMark } from "../agent-mark";
import { EmptyState } from "../empty-state";
import { Lamp } from "../lamps";
import { divergenceFields, portState, type PortState } from "../mcp-parts";
import { reveal } from "../reveal";
import type { McpServer } from "../types";
import type { ViewProps } from "../view-shared";

export function McpView({ snapshot, selection, onSelect, onToggleServer, onNavigate }: ViewProps) {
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

  /// Every declaration one agent makes of one name. A few agents list the same
  /// server in two files, and each declaration is its own target.
  const declaredIn = (name: string, agentId: string) =>
    snapshot.mcp.filter((server) => server.name === name && server.agent === agentId);

  /// The row a port stands for. A selection that already names a file keeps it,
  /// so the cell does not jump to the other declaration while the panel is open.
  const lookup = (name: string, agentId: string) => {
    const rows = declaredIn(name, agentId);
    if (selection?.kind === "server" && selection.name === name && selection.agent === agentId) {
      return rows.find((server) => server.source.file === selection.file) ?? rows[0];
    }
    return rows[0];
  };

  /// The matrix draws one port per agent and name. A file separates the panel's
  /// target from its sibling declaration, so a port is marked only for its own.
  const isSelected = (server?: McpServer) =>
    Boolean(
      server &&
        selection?.kind === "server" &&
        selection.name === server.name &&
        selection.agent === server.agent &&
        selection.file === server.source.file,
    );

  const agentSelected = (agentId: string) =>
    selection?.kind === "agent" && selection.id === agentId;

  /// A row is a server across every agent, so its panel is the overview; one
  /// agent's config stays a click on that agent's port.
  const rowSelected = (name: string) =>
    selection?.kind === "server_overview" && selection.name === name;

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

  const agentName = (id: string) =>
    snapshot.agents.find((agent) => agent.id === id)?.name ?? id;

  // The same agent may declare the name in another file. The port stands for
  // one of them; the preview names the rest so two declarations are not read
  // as one.
  const previewOthers = preview
    ? declaredIn(preview.server.name, preview.server.agent).filter(
        (row) => row.source.file !== preview.server.source.file,
      )
    : [];

  /// Arrow keys move focus across the declared ports, skipping a cell with no
  /// server. Enter then opens the port, as on any button. The table is the
  /// reference so a query never reaches another matrix.
  const tableRef = useRef<HTMLTableElement>(null);

  const movePortFocus = (
    name: string,
    agentId: string,
    nameStep: number,
    agentStep: number,
  ) => {
    let row = visibleNames.indexOf(name);
    let column = visibleAgents.findIndex((agent) => agent.id === agentId);
    for (;;) {
      row += nameStep;
      column += agentStep;
      if (
        row < 0 ||
        column < 0 ||
        row >= visibleNames.length ||
        column >= visibleAgents.length
      ) {
        return;
      }
      if (!lookup(visibleNames[row], visibleAgents[column].id)) continue;
      const port = Array.from(
        tableRef.current?.querySelectorAll<HTMLButtonElement>(".port") ?? [],
      ).find(
        (button) =>
          button.dataset.name === visibleNames[row] &&
          button.dataset.agent === visibleAgents[column].id,
      );
      port?.focus();
      return;
    }
  };

  const onPortKey = (event: React.KeyboardEvent<HTMLTableElement>) => {
    const port = (event.target as HTMLElement).closest<HTMLButtonElement>(".port");
    const { name, agent } = port?.dataset ?? {};
    if (!port || port.disabled || !name || !agent) return;
    const step: Record<string, [number, number]> = {
      ArrowLeft: [0, -1],
      ArrowRight: [0, 1],
      ArrowUp: [-1, 0],
      ArrowDown: [1, 0],
    };
    const delta = step[event.key];
    if (!delta) return;
    event.preventDefault();
    movePortFocus(name, agent, delta[0], delta[1]);
  };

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

      <div className="section" style={{ marginTop: "var(--space-4)" }}>
        <div className="matrix-wrap">
          <table className="jack" ref={tableRef} onKeyDown={onPortKey}>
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
                      onClick={() => {
                        onSelect({ kind: "agent", id: agent.id });
                        onNavigate("agents");
                      }}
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
                        style={{ marginLeft: "var(--space-2)" }}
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
                      <td
                        className="port-cell"
                        key={agent.id}
                        ref={isSelected(server) ? reveal : undefined}
                      >
                        <button
                          className={`port ${state} ${isSelected(server) ? "selected" : ""}`}
                          data-name={name}
                          data-agent={agent.id}
                          aria-label={`${name}, ${agent.name}, ${word}${
                            server ? `, ${server.source.file}` : ""
                          }`}
                          disabled={!server}
                          onClick={() => {
                            if (!server) return;
                            onSelect({
                              kind: "server",
                              name,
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
        <p className="dim" style={{ fontSize: "var(--font-code)", marginTop: "var(--space-3)" }}>
          Select a port to open its source in the inspector. Double-click toggles a server, always
          behind a diff.
        </p>
      </div>
      {preview
        ? createPortal(
            <div
              className="port-preview"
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
