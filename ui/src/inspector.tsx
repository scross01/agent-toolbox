import { useEffect, useRef, useState } from "react";
import { AgentMark } from "./agent-mark";
import {
  SEVERITY_GLYPH,
  SEVERITY_WORD,
  SURFACE_STATE_WORD,
  SURFACE_WORD,
  TRANSPORT_WORD,
  revealLabel,
  shortPath,
} from "./format";
import { Lamp, SkillStateLamp, Stamp } from "./lamps";
import { McpGroups, divergenceFields } from "./mcp-parts";
import { CopyPath, MonoBlock, PathLine, copyText } from "./mono";
import { FileIcon, LinkIcon, TrashIcon, UnlinkIcon } from "./icons";
import { SkillManifestSheet } from "./skill-manifest";
import { UpstreamCheck } from "./upstream-check";
import {
  InstallMark,
  SkillList,
  copyKind,
  copyRemoval,
  groupCopies,
  sortedAgents,
} from "./skill-parts";
import type { McpServer, Probe, Selection, Snapshot, View } from "./types";

/// The file manager has a different name on each platform, and the shell opens
/// the one this build runs on.
const REVEAL_LABEL = revealLabel(navigator.platform || navigator.userAgent);

/// The vendor whose own database holds a finding's evidence, if any: those rows
/// cannot be edited from here, so the panel says where the change belongs. The
/// snapshot already carries it as the read-only server rows read from that file.
function appDatabaseFor(snapshot: Snapshot, file: string): string | null {
  const server = snapshot.mcp.find((entry) => entry.read_only && entry.source.file === file);
  if (!server) return null;
  return snapshot.agents.find((agent) => agent.id === server.agent)?.name ?? server.agent;
}

/// The desktop shell's own commands, when this build runs inside Tauri. The
/// browser build has no file manager to open, so the two buttons are absent.
const desktopInvoke = window.__TAURI__?.core?.invoke;

/// Open a path in the desktop's file manager (`reveal`) or its default app
/// (`edit`). The shell refuses a path that is not absolute or does not exist.
function openOnDisk(command: "reveal" | "edit", path: string) {
  void desktopInvoke?.(command, { path }).catch((error) => {
    console.error("Agent Toolbox could not open", path, error);
  });
}

export function Inspector({
  snapshot,
  selection,
  onClose,
  onToggleServer,
  onDeleteServer,
  onSkillDelete,
  onSkillUnlink,
  onSelect,
  onNavigate,
}: {
  snapshot: Snapshot;
  selection: Selection;
  onClose: () => void;
  onToggleServer: (server: McpServer, enabled: boolean) => void;
  onDeleteServer: (server: McpServer) => void;
  onSkillDelete: (path: string) => void;
  onSkillUnlink: (path: string) => void;
  onSelect: (selection: Selection) => void;
  onNavigate: (view: View) => void;
}) {
  // Which copy's SKILL.md the viewer holds, if any. Declared before the early
  // return below so the hook order never changes.
  const [manifestPath, setManifestPath] = useState<string | null>(null);
  const agent = selection?.kind === "agent" ? snapshot.agents.find((a) => a.id === selection.id) : undefined;
  const server =
    selection?.kind === "server"
      ? snapshot.mcp.find(
          (s) =>
            s.name === selection.name &&
            s.agent === selection.agent &&
            s.source.file === selection.file,
        )
      : undefined;
  const overviewName = selection?.kind === "server_overview" ? selection.name : undefined;
  const overview = overviewName ? snapshot.mcp.filter((s) => s.name === overviewName) : [];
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
  // A name in the panel goes where its row lives, as the rail would: select it
  // and open the view that holds it.
  const open = (next: Selection, view: View) => {
    onSelect(next);
    onNavigate(view);
  };
  const agentChip = (id: string) => (
    <button
      type="button"
      className="agentchip"
      key={id}
      title={`Open ${agentName(id)}`}
      onClick={() => open({ kind: "agent", id }, "agents")}
    >
      <AgentMark id={id} size={11} />
      {agentName(id)}
    </button>
  );
  // A name click unmounts the button that was pressed, so focus would fall to
  // the page. Put it on the panel title instead, where the new panel starts.
  const headRef = useRef<HTMLSpanElement>(null);
  useEffect(() => {
    const active = document.activeElement;
    if (!selection || (active && active !== document.body)) return;
    headRef.current?.focus();
  }, [selection]);
  // One block per file, with the links that reach it nested under it.
  const skillGroups = skill ? groupCopies(skill.copies ?? [], agentName) : [];
  // The first file group with content: a broken link has no SKILL.md to show.
  const viewGroup = skillGroups.find((group) => !group.broken);
  // A group names its directory; the editor opens the file inside it.
  const viewFile = viewGroup ? `${viewGroup.file}/SKILL.md` : null;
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
            <div style={{ display: "flex", flexDirection: "column", gap: 2, marginTop: "var(--space-1)" }}>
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
          <p className="dim" style={{ margin: 0, fontSize: "var(--font-small)" }}>
            Select a row to see the file and line it came from.
          </p>
        </div>
      </aside>
    );
  }

  return (
    <aside className="inspector" aria-label="Inspector">
      <div className="inspector-head">
        {/* The agent's own mark sits with its name, as the agent table draws
            it, so the panel is recognisable before its file paths are read. The
            name is right beside it, so the mark is not labelled again. */}
        {agent ? <AgentMark id={agent.id} size={15} /> : null}
        <span className="title" ref={headRef} tabIndex={-1}>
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
                <McpGroups
                  entries={agentMcp}
                  onToggle={onToggleServer}
                  onDelete={onDeleteServer}
                  onOpen={(entry) =>
                    open(
                      {
                        kind: "server",
                        name: entry.name,
                        agent: entry.agent,
                        file: entry.source.file,
                      },
                      "mcp",
                    )
                  }
                />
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
                <McpGroups
                  entries={agentMcpShared}
                  onOpen={(entry) =>
                    open(
                      {
                        kind: "server",
                        name: entry.name,
                        agent: entry.agent,
                        file: entry.source.file,
                      },
                      "mcp",
                    )
                  }
                />
              )}
            </div>

            <div className="field">
              <span className="micro">Skills · {agentSkills.length} own</span>
              {agentSkills.length === 0 ? (
                <span className="value plain" style={{ color: "var(--ink-faint)" }}>
                  None installed in this agent's own directories.
                </span>
              ) : (
                <SkillList
                  entries={agentSkills}
                  agentId={agent.id}
                  appName={agent.name}
                  onDelete={onSkillDelete}
                  onUnlink={onSkillUnlink}
                  onOpen={(name) => open({ kind: "skill", name }, "skills")}
                />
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
                  onOpen={(name) => open({ kind: "skill", name }, "skills")}
                />
              )}
            </div>
          </>
        ) : null}

        {server ? (
          <>
            <div className="chiprow">
              <AgentMark id={server.agent} size={16} title={serverOwner} />
              <span className="value plain" style={{ fontWeight: 600 }}>
                {serverOwner}
              </span>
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
              <span className="pathrow">
                <span className="value" style={{ flex: 1, minWidth: 0, wordBreak: "break-all" }}>
                  {server.source.file}
                  {server.source.line ? `:${server.source.line}` : ""}
                </span>
                <CopyPath
                  text={`${server.source.file}${server.source.line ? `:${server.source.line}` : ""}`}
                  label="source path"
                />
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
            {/* The core read this text from the file and redacted it; the panel
                does not rebuild a declaration from the fields above. */}
            <div className="field">
              <span className="micro">
                {server.source.line
                  ? "Native snippet · values redacted"
                  : "Normalised form · values redacted"}
              </span>
              <MonoBlock text={server.snippet} />
            </div>
            <div className="actions">
              {desktopInvoke ? (
                <>
                  <button
                    className="btn"
                    title={`Show ${server.source.file} in the file manager`}
                    onClick={() => openOnDisk("reveal", server.source.file)}
                  >
                    {REVEAL_LABEL}
                  </button>
                  {/* A database row has no file to edit: the row itself says
                      to change it inside the app. */}
                  {server.read_only ? null : (
                    <button
                      className="btn"
                      title={`Open ${server.source.file}`}
                      onClick={() => openOnDisk("edit", server.source.file)}
                    >
                      Edit in file
                    </button>
                  )}
                </>
              ) : null}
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
                <>
                  <button className="btn" onClick={() => onToggleServer(server, !server.enabled)}>
                    {server.enabled ? "Disable…" : "Enable…"}
                  </button>
                  <button className="btn danger" onClick={() => onDeleteServer(server)}>
                    Delete…
                  </button>
                </>
              )}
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
                            <button
                              type="button"
                              className="listname"
                              title={`Open ${owner?.name ?? entry.id}`}
                              onClick={() => open({ kind: "agent", id: entry.id }, "agents")}
                            >
                              {owner?.name ?? entry.id}
                            </button>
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
                {skillGroups.length} {skillGroups.length === 1 ? "file" : "files"} ·{" "}
                {skill.copies.length} {skill.copies.length === 1 ? "copy" : "copies"}
              </span>
            </div>
            {skill.description ? (
              <div className="field">
                <span className="micro">Description</span>
                <span className="value plain">{skill.description}</span>
              </div>
            ) : null}
            {/* Under the description, where a reader decides what to do next:
                the file itself is the first answer, not the last. */}
            <div className="actions">
              {desktopInvoke ? (
                <>
                  <button
                    className="btn"
                    disabled={!viewGroup}
                    title={
                      viewGroup
                        ? `Show ${viewGroup.file} in the file manager`
                        : "No copy of this skill is on disk."
                    }
                    onClick={() => viewGroup && openOnDisk("reveal", viewGroup.file)}
                  >
                    {REVEAL_LABEL}
                  </button>
                  <button
                    className="btn"
                    disabled={!viewFile}
                    title={viewFile ? `Open ${viewFile}` : "No copy of this skill is on disk."}
                    onClick={() => viewFile && openOnDisk("edit", viewFile)}
                  >
                    Edit in file
                  </button>
                </>
              ) : null}
              <button
                className="btn"
                disabled={!viewGroup}
                title={
                  viewGroup
                    ? `Read ${viewGroup.file}/SKILL.md`
                    : "Every copy of this skill is a broken link, so there is no file to read."
                }
                onClick={() => {
                  if (viewGroup) setManifestPath(viewGroup.file);
                }}
              >
                View SKILL.md
              </button>
            </div>
            <div
              className="field"
              title={
                !skill.installed_from
                  ? "No install record: a hand copy or a plugin install writes none."
                  : skill.install_check === "changed"
                    ? "The files changed after install: they no longer match the hash in the install record."
                    : skill.install_check === "unverified"
                      ? "The record holds no hash this build can reproduce from the files on disk, so their content is unchecked."
                      : "The source named in the installer's lock file, and the files match its hash."
              }
            >
              <span className="micro">Installed from</span>
              {skill.installed_from ? (
                <span
                  className="value"
                  style={{ display: "inline-flex", alignItems: "center", gap: 6, flexWrap: "wrap" }}
                >
                  {skill.installed_from.source}
                  {skill.installed_from.commit ? (
                    <span style={{ color: "var(--ink-faint)" }}>
                      {" · "}
                      {skill.installed_from.commit.slice(0, 10)}
                    </span>
                  ) : null}
                  <InstallMark skill={skill} />
                </span>
              ) : (
                <span className="value" style={{ color: "var(--ink-faint)" }}>
                  —
                </span>
              )}
              {/* Either verdict can be checked against the source tree: the
                  record's own hash cannot say which files moved. */}
              {skill.install_check === "unverified" || skill.install_check === "changed" ? (
                <UpstreamCheck
                  path={
                    (skill.copies ?? []).find(
                      (copy) => copy.place === "hub" && !copy.is_symlink,
                    )?.dir ?? skill.copies?.[0]?.dir ?? ""
                  }
                />
              ) : null}
            </div>
            <div className="field">
              <span className="micro">Copies</span>
              {skillGroups.map((group) => {
                // The reading agents of every copy that leads to this file, in
                // agent-name order, so one line names who loads it and who has
                // it switched off.
                const readsIn = (list: typeof group.copies) =>
                  sortedAgents(
                    list.flatMap((copy) => copy.agents),
                    agentName,
                  );
                const offIn = (list: typeof group.copies) =>
                  readsIn(list).filter((id) => (skill.disabled_in ?? []).includes(id));
                const here = group.inPlace.length ? readsIn(group.inPlace) : [];
                const offHere = group.inPlace.length ? offIn(group.inPlace) : [];
                // A delete takes the file and every link in the group, so it is
                // offered only when each of them can be removed here.
                const canDelete =
                  !group.broken && group.copies.every((copy) => copy.removable);
                const deleteHint = group.broken
                  ? "There is no file to delete: every copy is a link that does not resolve."
                  : canDelete
                    ? `Delete ${group.file} and every symlink that points at it`
                    : "Cannot remove this file here: a copy sits outside the agent's config or the shared hub.";
                return (
                  <div key={group.file} className="copyblock">
                    <span
                      className="copykind"
                      title={
                        group.common
                          ? "The shared ~/.agents copy: the links below point here."
                          : group.broken
                            ? "The link target does not exist."
                            : "A real directory in one agent's own config."
                      }
                    >
                      <FileIcon />
                      <span className="micro">
                        {group.common ? "Shared" : group.broken ? "Missing" : "File"}
                      </span>
                    </span>
                    <span className="pathrow">
                      <span className="value" style={{ flex: 1, minWidth: 0 }}>
                        {group.file}
                      </span>
                      <CopyPath text={group.file} label="file path" />
                      <button
                        className="copybtn danger"
                        disabled={!canDelete}
                        title={deleteHint}
                        aria-label={deleteHint}
                        onClick={() => onSkillDelete(group.file)}
                      >
                        <TrashIcon />
                      </button>
                    </span>
                    {here.length ? (
                      <span className="copyagents">
                        <span className="micro">In place for</span>
                        {here.map((id) => agentChip(id))}
                        {offHere.length ? (
                          <span className="micro" style={{ color: "var(--lamp-attention)" }}>
                            off in {offHere.map(agentName).join(", ")}
                          </span>
                        ) : null}
                      </span>
                    ) : null}
                    {group.elsewhere.map((copy) => {
                      const kind = copyKind(copy);
                      const offHere = offIn([copy]);
                      const ids = sortedAgents(copy.agents, agentName);
                      const unlinkHint = copyRemoval(copy).hint;
                      return (
                        <span key={copy.dir} className="copylink">
                          <span className="copyagents" title={kind.note}>
                            <LinkIcon />
                            {ids.length ? (
                              ids.map((id) => agentChip(id))
                            ) : (
                              <span className="micro">No agent reads it</span>
                            )}
                            {offHere.length ? (
                              <span
                                className="micro"
                                style={{ color: "var(--lamp-attention)" }}
                              >
                                off in {offHere.map(agentName).join(", ")}
                              </span>
                            ) : null}
                          </span>
                          <span className="pathrow">
                            <span className="value" style={{ flex: 1, minWidth: 0 }}>
                              {copy.dir}
                            </span>
                            <CopyPath text={copy.dir} label="copy path" />
                            <button
                              className="copybtn"
                              aria-disabled={!copy.removable}
                              title={unlinkHint}
                              aria-label={unlinkHint}
                              onClick={() => {
                                if (copy.removable) onSkillUnlink(copy.dir);
                              }}
                            >
                              <UnlinkIcon />
                            </button>
                          </span>
                          {!copy.valid ? (
                            <span className="micro" style={{ color: "var(--lamp-broken)" }}>
                              invalid
                            </span>
                          ) : null}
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
                        </span>
                      );
                    })}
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
            <p style={{ margin: 0, color: "var(--ink-muted)", fontSize: "var(--font-body)", lineHeight: "19px" }}>{finding.detail}</p>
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
      {manifestPath ? (
        <SkillManifestSheet path={manifestPath} onClose={() => setManifestPath(null)} />
      ) : null}
    </aside>
  );
}
