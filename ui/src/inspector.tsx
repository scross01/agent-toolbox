import { AgentMark } from "./agent-mark";
import {
  SEVERITY_GLYPH,
  SEVERITY_WORD,
  SURFACE_STATE_WORD,
  SURFACE_WORD,
  TRANSPORT_WORD,
  shortPath,
} from "./format";
import { Lamp, SkillStateLamp, Stamp } from "./lamps";
import { McpGroups, divergenceFields } from "./mcp-parts";
import { CopyPath, MonoBlock, PathLine, copyText } from "./mono";
import { SkillList, copyKind } from "./skill-parts";
import type { McpServer, Plan, Probe, Selection, Snapshot } from "./types";

/// The vendor whose own database holds a finding's evidence, if any: those rows
/// cannot be edited from here, so the panel says where the change belongs. The
/// snapshot already carries it as the read-only server rows read from that file.
function appDatabaseFor(snapshot: Snapshot, file: string): string | null {
  const server = snapshot.mcp.find((entry) => entry.read_only && entry.source.file === file);
  if (!server) return null;
  return snapshot.agents.find((agent) => agent.id === server.agent)?.name ?? server.agent;
}

function nativeForm(server: McpServer): string {
  const args = server.args ?? [];
  const env = server.env ?? {};
  const headers = server.headers ?? {};
  if (server.source.file.endsWith(".toml")) {
    const lines = [`[mcp_servers.${server.name}]`];
    if (server.command) lines.push(`command = "${server.command}"`);
    if (args.length) lines.push(`args = [${args.map((a) => `"${a}"`).join(", ")}]`);
    if (server.url) lines.push(`url = "${server.url}"`);
    if (!server.enabled) lines.push("enabled = false");
    if ((server.redacted ?? []).length) lines.push("# credential present and redacted");
    return lines.join("\n");
  }
  const body: Record<string, unknown> = {};
  if (server.transport === "stdio") {
    body.command = server.command;
    if (args.length) body.args = args;
  } else {
    body.url = server.url;
  }
  if (Object.keys(env).length) body.env = env;
  if (Object.keys(headers).length) body.headers = headers;
  if (!server.enabled) body.enabled = false;
  return JSON.stringify({ [server.name]: body }, null, 2);
}

export function Inspector({
  snapshot,
  selection,
  onClose,
  onToggleServer,
  onAskApply,
}: {
  snapshot: Snapshot;
  selection: Selection;
  onClose: () => void;
  onToggleServer: (server: McpServer, enabled: boolean) => void;
  onAskApply: (plan: Plan) => void;
}) {
  const agent = selection?.kind === "agent" ? snapshot.agents.find((a) => a.id === selection.id) : undefined;
  const server =
    selection?.kind === "server"
      ? snapshot.mcp.find((s) => s.name === selection.name && s.agent === selection.agent)
      : undefined;
  const overviewName = selection?.kind === "server_overview" ? selection.name : undefined;
  const overview = overviewName ? snapshot.mcp.filter((s) => s.name === overviewName) : [];
  const overviewEnabled = overview.filter((s) => s.enabled).length;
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
  const overviewDelta = overviewName
    ? (divergenceFields(snapshot.mcp).get(overviewName) ?? [])
    : [];
  const serverOwner = server
    ? (snapshot.agents.find((entry) => entry.id === server.agent)?.name ?? server.agent)
    : "";
  const skill = selection?.kind === "skill" ? snapshot.skills.find((s) => s.name === selection.name) : undefined;
  const finding =
    selection?.kind === "finding" ? snapshot.findings[selection.index] : undefined;
  const appDatabase = finding ? appDatabaseFor(snapshot, finding.evidence.file) : null;
  const agentName = (id: string) => snapshot.agents.find((entry) => entry.id === id)?.name ?? id;
  // Own configuration first, then what the agent merely also reads.
  const agentMcp = agent
    ? snapshot.mcp.filter((server) => server.agent === agent.id && !server.shared)
    : [];
  const agentMcpShared = agent
    ? snapshot.mcp.filter((server) => server.agent === agent.id && server.shared)
    : [];
  const agentSkills = agent
    ? snapshot.skills.filter((entry) => entry.owners.includes(agent.id))
    : [];
  const agentSkillsShared = agent
    ? snapshot.skills.filter(
        (entry) => entry.agents.includes(agent.id) && !entry.owners.includes(agent.id),
      )
    : [];

  if (!selection) {
    return (
      <aside className="inspector" aria-label="Scan provenance">
        <div className="inspector-head">
          <span className="title">Scan provenance</span>
          <span className="micro" style={{ marginLeft: "auto" }}>
            {snapshot.probes.length} probes
          </span>
        </div>
        <div className="inspector-body">
          <div className="field">
            <span className="micro">Generated</span>
            <span className="value">
              {snapshot.generated_at} · {snapshot.duration_ms}ms
            </span>
          </div>
          <div className="field">
            <span className="micro">Probed paths</span>
            <div style={{ display: "flex", flexDirection: "column", gap: 2, marginTop: 4 }}>
              {snapshot.probes.slice(0, 40).map((probe: Probe) => (
                <div key={probe.path} style={{ display: "flex", gap: 8, alignItems: "baseline" }}>
                  <span
                    aria-hidden="true"
                    style={{
                      color:
                        probe.result === "found"
                          ? "var(--lamp-ok)"
                          : probe.result === "absent"
                            ? "var(--ink-faint)"
                            : "var(--lamp-broken)",
                    }}
                  >
                    {probe.result === "found" ? "●" : probe.result === "absent" ? "○" : "✕"}
                  </span>
                  <span className="mono" style={{ color: "var(--ink-muted)", wordBreak: "break-all" }}>
                    {probe.path}
                  </span>
                </div>
              ))}
            </div>
          </div>
          <p className="dim" style={{ margin: 0, fontSize: 12 }}>
            Select a row to see the file and line it came from.
          </p>
        </div>
      </aside>
    );
  }

  return (
    <aside className="inspector" aria-label="Inspector">
      <div className="inspector-head">
        <span className="title">
          {agent?.name ?? server?.name ?? overviewName ?? skill?.name ?? finding?.title ?? "Selection"}
        </span>
        <button className="iconbtn" style={{ marginLeft: "auto" }} onClick={onClose} aria-label="Close inspector">
          ✕
        </button>
      </div>
      <div className="inspector-body">
        {agent ? (
          <>
            <div className="chiprow">
              <Stamp state={agent.state} />
              {(agent.surfaces ?? [])
                .filter((surface) => surface.state !== "not_found")
                .map((surface) => (
                  <span key={surface.surface} className={`stamp ${surface.state}`}>
                    {SURFACE_WORD[surface.surface]}
                  </span>
                ))}
            </div>

            {agent.sessions !== undefined ? (
              <div className="field">
                <span className="micro">Usage · Agents View</span>
                <span className="value plain">
                  {agent.sessions.toLocaleString()} sessions
                  {agent.tokens !== undefined ? ` · ${agent.tokens.toLocaleString()} tokens` : ""}
                  {agent.cost_usd !== undefined ? ` · $${agent.cost_usd.toFixed(2)}` : ""}
                  {agent.last_used ? ` · last ${agent.last_used}` : ""}
                </span>
              </div>
            ) : null}

            {(agent.surfaces ?? []).map((surface) => (
              <div className="field" key={surface.surface}>
                <span className="micro">
                  {SURFACE_WORD[surface.surface]} · {SURFACE_STATE_WORD[surface.state]}
                </span>
                {surface.binary ? (
                  <PathLine
                    label={surface.surface === "cli" ? "binary" : "app binary"}
                    text={surface.binary}
                  />
                ) : null}
                {surface.app ? <PathLine label="bundle" text={surface.app} /> : null}
                {(surface.roots ?? []).map((root) => (
                  <PathLine
                    key={root.path}
                    label="config"
                    marker={root.exists ? "●" : "○"}
                    tone={root.exists ? "var(--lamp-ok)" : "var(--ink-faint)"}
                    text={root.path}
                  />
                ))}
                {!surface.binary && !surface.app && (surface.roots ?? []).length === 0 ? (
                  <span className="value">No path registered for this surface</span>
                ) : null}
              </div>
            ))}

            <div className="field">
              <span className="micro">Wiring</span>
              <span className="value plain">
                {agentMcp.length} own MCP · {agentMcpShared.length} read in · {agentSkills.length} own
                skills · {agentSkillsShared.length} read in
              </span>
            </div>

            <div className="field">
              <span className="micro">MCP servers · {agentMcp.length} own</span>
              {agentMcp.length === 0 ? (
                <span className="value plain" style={{ color: "var(--ink-faint)" }}>
                  None configured in this agent's own files.
                </span>
              ) : (
                <McpGroups entries={agentMcp} />
              )}
            </div>

            <div className="field">
              <span className="micro">
                Also reads · {agentMcpShared.length} MCP{" "}
                {agentMcpShared.length === 1 ? "server" : "servers"}
              </span>
              {agentMcpShared.length === 0 ? (
                <span className="value plain" style={{ color: "var(--ink-faint)" }}>
                  No other agent's MCP file is read.
                </span>
              ) : (
                <McpGroups entries={agentMcpShared} />
              )}
            </div>

            <div className="field">
              <span className="micro">Skills · {agentSkills.length} own</span>
              {agentSkills.length === 0 ? (
                <span className="value plain" style={{ color: "var(--ink-faint)" }}>
                  None installed in this agent's own directories.
                </span>
              ) : (
                <SkillList entries={agentSkills} agentId={agent.id} appName={agent.name} />
              )}
            </div>

            <div className="field">
              <span className="micro">Also reads · {agentSkillsShared.length} skills</span>
              {agentSkillsShared.length === 0 ? (
                <span className="value plain" style={{ color: "var(--ink-faint)" }}>
                  No other agent's skills directory is read.
                </span>
              ) : (
                <SkillList
                  entries={agentSkillsShared}
                  agentId={agent.id}
                  appName={agent.name}
                />
              )}
            </div>
          </>
        ) : null}

        {server ? (
          <>
            <div style={{ display: "flex", gap: 8, alignItems: "center" }}>
              <Lamp
                tone={server.enabled ? "ok" : "attention"}
                glyph={server.enabled ? "●" : "◐"}
              >
                {server.enabled ? "Wired" : "Disabled"}
              </Lamp>
              <span className="micro">{TRANSPORT_WORD[server.transport]}</span>
            </div>
            <div className="field">
              <span className="micro">Source</span>
              <span className="value">
                {server.source.file}
                {server.source.line ? `:${server.source.line}` : ""}
              </span>
            </div>
            {server.command ? (
              <div className="field">
                <span className="micro">Command</span>
                <span className="value">
                  {server.command} {(server.args ?? []).join(" ")}
                </span>
              </div>
            ) : null}
            {server.url ? (
              <div className="field">
                <span className="micro">Endpoint</span>
                <span className="value">{server.url}</span>
              </div>
            ) : null}
            {Object.keys(server.env ?? {}).length ? (
              <div className="field">
                <span className="micro">Environment</span>
                {Object.entries(server.env ?? {}).map(([key, value]) => (
                  <span className="value" key={key}>
                    {key}=
                    {value === "⟨redacted⟩" ? <span className="redaction">redacted value</span> : value}
                  </span>
                ))}
              </div>
            ) : null}
            {Object.keys(server.headers ?? {}).length ? (
              <div className="field">
                <span className="micro">Headers</span>
                {Object.entries(server.headers ?? {}).map(([key, value]) => (
                  <span className="value" key={key}>
                    {key}:{" "}
                    {value === "⟨redacted⟩" ? (
                      <span className="redaction" aria-label="redacted value">
                        ⟨redacted⟩
                      </span>
                    ) : (
                      value
                    )}
                  </span>
                ))}
              </div>
            ) : null}
            <div className="field">
              <span className="micro">Native form · values redacted</span>
              <MonoBlock text={nativeForm(server)} />
            </div>
            <div className="actions">
              {server.read_only ? (
                <span className="value plain" style={{ color: "var(--ink-muted)" }}>
                  {serverOwner} keeps this server in its own database. Enable or disable it inside the
                  app — there is no config file for Agent Toolbox to edit.
                </span>
              ) : !server.writable ? (
                <span className="value plain" style={{ color: "var(--ink-muted)" }}>
                  {server.shared
                    ? `${serverOwner} declares this server; Agent Toolbox edits it in that agent's own file.`
                    : `${server.source.file} is a file Agent Toolbox reads but cannot edit. Change it in the file.`}
                </span>
              ) : (
                <button className="btn" onClick={() => onToggleServer(server, !server.enabled)}>
                  {server.enabled ? "Disable…" : "Enable…"}
                </button>
              )}
              <button
                className="btn"
                onClick={() => copyText(`${server.source.file}${server.source.line ? `:${server.source.line}` : ""}`)}
              >
                Copy path
              </button>
            </div>
          </>
        ) : null}

        {overviewName ? (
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
                <span className="micro" style={{ color: "var(--lamp-attention)" }}>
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
                <span className="value plain" style={{ color: "var(--ink-faint)" }}>
                  No agent declares this server.
                </span>
              ) : (
                <div className="inspectgroup">
                  {overviewByAgent
                    .slice()
                    .sort((a, b) => a.id.localeCompare(b.id))
                    .map((entry) => {
                      const owner = snapshot.agents.find((a) => a.id === entry.id);
                      const files = entry.rows.map((row) => row.source.file);
                      return (
                        <span className="inspectrow" key={entry.id}>
                          <span className="inspecttop">
                            <AgentMark
                              id={entry.id}
                              size={12}
                              title={owner?.name ?? entry.id}
                            />
                            <span className="listname">{owner?.name ?? entry.id}</span>
                            <span className={`stamp ${entry.own ? "" : "config_only"}`}>
                              {entry.own ? "own" : "read in"}
                            </span>
                            <span
                              className={`stamp ${entry.enabled ? "installed" : "config_only"}`}
                            >
                              {entry.enabled ? "enabled" : "disabled"}
                            </span>
                          </span>
                          <span className="inspectpath" title={files.join("\n")}>
                            {files.length === 1
                              ? shortPath(files[0], "file")
                              : `${files.length} files`}
                          </span>
                        </span>
                      );
                    })}
                </div>
              )}
            </div>
          </>
        ) : null}

        {skill ? (
          <>
            <div style={{ display: "flex", gap: 8, alignItems: "center" }}>
              <SkillStateLamp skill={skill} />
              <span className="micro">
                {skill.copies.length} {skill.copies.length === 1 ? "copy" : "copies"}
              </span>
            </div>
            {skill.description ? (
              <div className="field">
                <span className="micro">Description</span>
                <span className="value plain">{skill.description}</span>
              </div>
            ) : null}
            <div className="field">
              <span className="micro">Copies</span>
              {(skill.copies ?? []).map((copy) => {
                const readers = copy.agents.filter((id) => !copy.owners.includes(id));
                const kind = copyKind(copy);
                // The setting belongs to the app, so a shared copy can be off for
                // one of its readers: name every agent whose settings name it.
                const offHere = copy.agents.filter((id) =>
                  (skill.disabled_in ?? []).includes(id),
                );
                return (
                <div key={copy.dir} className="copyblock">
                  <span className="pathrow">
                    <span className={`stamp ${kind.tone}`} title={kind.note}>
                      {kind.word}
                    </span>
                    <span className="value" style={{ flex: 1, minWidth: 0 }}>
                      {copy.dir}
                    </span>
                    <CopyPath text={copy.dir} label="copy path" />
                  </span>
                  {copy.is_symlink ? (
                    <span className="pathrow">
                      <span
                        className="value"
                        style={{ flex: 1, minWidth: 0, color: "var(--ink-faint)" }}
                      >
                        → {copy.real_path}
                      </span>
                      <CopyPath text={copy.real_path} label="target path" />
                    </span>
                  ) : null}
                  <span className="micro" style={{ color: "var(--ink-faint)" }}>
                    {copy.owners.length
                      ? `owned by ${copy.owners.map(agentName).join(", ")}`
                      : "shared directory"}
                    {readers.length
                      ? ` · read by ${readers.length} agent${readers.length === 1 ? "" : "s"}`
                      : ""}
                    {!copy.valid ? " · invalid" : ""}
                    {offHere.length
                      ? ` · switched off in ${offHere.map(agentName).join(", ")}`
                      : ""}
                  </span>
                  {copy.problem && !copy.valid ? (
                    <Lamp tone="broken" glyph="✕">
                      {copy.problem}
                    </Lamp>
                  ) : null}
                  {copy.mismatch && copy.valid ? (
                    <span className="mismatch" title={copy.problem}>
                      name ≠ dir
                    </span>
                  ) : null}
                </div>
                );
              })}
            </div>
            <div className="field">
              <span className="micro">Size</span>
              <span className="value">
                {skill.lines} lines · {(skill.bytes / 1024).toFixed(1)} KB
              </span>
            </div>
            <div className="actions">
              <button className="btn" onClick={() => copyText(skill.copies[0]?.real_path ?? skill.name)}>
                Copy path
              </button>
              <button className="btn" onClick={() => copyText(`npx skills add ${skill.name}`)}>
                Copy command
              </button>
            </div>
          </>
        ) : null}

        {finding ? (
          <>
            <Lamp
              tone={finding.severity === "blocker" ? "broken" : finding.severity === "attention" ? "attention" : "faint"}
              glyph={SEVERITY_GLYPH[finding.severity]}
            >
              {SEVERITY_WORD[finding.severity]}
            </Lamp>
            <p style={{ margin: 0, color: "var(--ink-muted)", fontSize: 12.5, lineHeight: "19px" }}>{finding.detail}</p>
            <div className="field">
              <span className="micro">Evidence</span>
              <span className="value">
                {finding.evidence.file}
                {finding.evidence.line ? `:${finding.evidence.line}` : ""}
              </span>
            </div>
            {appDatabase ? (
              <div className="field">
                <span className="micro" style={{ color: "var(--lamp-attention)" }}>
                  app database
                </span>
                <span className="value plain">
                  Change this server inside {appDatabase} — its settings live in the app's own
                  database, so Agent Toolbox cannot rewrite them.
                </span>
              </div>
            ) : null}
            <div className="field">
              <span className="micro">Kind</span>
              <span className="value">{finding.kind.replace(/_/g, " ")}</span>
            </div>
            {finding.agents?.length ? (
              <div className="field">
                <span className="micro">Agents</span>
                <div className="finding-agentlist">
                  {finding.agents.map((id) => {
                    const name = snapshot.agents.find((entry) => entry.id === id)?.name ?? id;
                    return (
                      <span className="finding-agent" key={id}>
                        <AgentMark id={id} size={12} title={name} />
                        <span className="value">{name}</span>
                      </span>
                    );
                  })}
                </div>
              </div>
            ) : null}
            {finding.remediation ? (
              <div className="field">
                <span className="micro">Remediation</span>
                <span className="value plain">{finding.remediation}</span>
              </div>
            ) : null}
            <div className="actions">
              <button
                className="btn"
                onClick={() => copyText(finding.remediation ?? finding.evidence.file)}
              >
                {finding.remediation ? "Copy fix" : "Copy path"}
              </button>
            </div>
          </>
        ) : null}
      </div>
    </aside>
  );
}
