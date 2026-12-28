import { useEffect, useRef, useState } from "react";
import { AgentMark } from "./agent-mark";
import { ProviderMark } from "./provider-mark";
import { SkillManifestSheet } from "./skill-manifest";
import { AgentPanel } from "./panels/agent-panel";
import { FindingPanel } from "./panels/finding-panel";
import { OverviewPanel } from "./panels/overview-panel";
import { ProviderPanel } from "./panels/provider-panel";
import { ProvenancePanel } from "./panels/provenance-panel";
import { ServerPanel } from "./panels/server-panel";
import { BuiltInSkillPanel, SkillPanel } from "./panels/skill-panel";
import type { IgnoredFinding, McpServer, Selection, Snapshot, View } from "./types";
import { agentName, providerKey } from "./view-shared";

/// The evidence plane. It resolves the selection once, then hands each kind of
/// row to its own panel; the head and the file viewer stay here.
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
  onSetIgnored,
}: {
  snapshot: Snapshot;
  selection: Selection;
  onClose: () => void;
  onToggleServer: (server: McpServer, enabled: boolean) => void;
  onDeleteServer: (server: McpServer) => void;
  onSkillDelete: (path: string) => void;
  onSkillUnlink: (path: string) => void;
  onSelect: (selection: Selection) => void;
  onNavigate: (view: View, selection?: Selection) => void;
  onSetIgnored: (target: IgnoredFinding, ignored: boolean) => void;
}) {
  // Which copy's SKILL.md the viewer holds, if any. Declared before the early
  // return below so the hook order never changes.
  const [manifestPath, setManifestPath] = useState<string | null>(null);
  // The sheet belongs to the skill it was opened from: a new selection must
  // not leave the previous skill's SKILL.md on screen.
  useEffect(() => {
    setManifestPath(null);
  }, [selection]);
  // A name click unmounts the button that was pressed, so focus would fall to
  // the page. Put it on the panel title instead, where the new panel starts.
  const headRef = useRef<HTMLSpanElement>(null);
  useEffect(() => {
    const active = document.activeElement;
    if (!selection || (active && active !== document.body)) return;
    headRef.current?.focus();
  }, [selection]);

  if (!selection) {
    return <ProvenancePanel snapshot={snapshot} />;
  }

  const agent = selection.kind === "agent" ? snapshot.agents.find((a) => a.id === selection.id) : undefined;
  const server =
    selection.kind === "server"
      ? snapshot.mcp.find(
          (s) =>
            s.name === selection.name &&
            s.agent === selection.agent &&
            s.source.file === selection.file,
        )
      : undefined;
  const overviewId = selection.kind === "server_overview" ? selection.id : undefined;
  const overviewName =
    overviewId === undefined
      ? undefined
      : (snapshot.mcp.find((row) => row.id === overviewId)?.display_name ?? overviewId);
  const skill =
    selection.kind === "skill"
      ? snapshot.skills.find((s) => s.name === selection.name)
      : undefined;
  // A row that only names a skill a vendor ships: every vendor carrying that
  // name, so the panel can show the one skill and all of its directories. An
  // installed skill keeps its own panel; the built-in marks are on its row.
  const builtIns =
    selection.kind === "skill"
      ? snapshot.built_in_skills.filter((built) => built.name === selection.name)
      : [];
  const provider =
    selection.kind === "provider"
      ? (snapshot.providers ?? []).find((p) => providerKey(p) === selection.key)
      : undefined;
  const finding =
    selection.kind === "finding"
      ? snapshot.findings.find((f) => f.id === selection.id)
      : undefined;
  const serverOwner = server ? agentName(snapshot.agents, server.agent) : "";

  return (
    <aside className="inspector" aria-label="Inspector">
      <div className="inspector-head">
        {/* The kind precedes the name, muted, so the panel states what it
            shows before the mark or name is read. The mark sits between the
            kind and the name as the rows draw it, so it is not labelled
            again. */}
        {agent || server || overviewName || skill || builtIns.length || provider || finding ? (
          <span className="dim">
            {agent
              ? "Agent"
              : server || overviewName
                ? "MCP"
                : skill || builtIns.length
                  ? "Skill"
                  : provider
                    ? "Provider"
                    : "Finding"}{" "}
            /
          </span>
        ) : null}
        {agent ? <AgentMark id={agent.id} size={15} /> : null}
        {provider ? (
          <ProviderMark
            endpoint={provider.endpoint}
            name={provider.name}
            size={15}
            title={provider.name}
          />
        ) : null}
        <span className="title" ref={headRef} tabIndex={-1}>
          {agent?.name ??
            server?.name ??
            overviewName ??
            skill?.name ??
            builtIns[0]?.name ??
            provider?.name ??
            finding?.title ??
            "Selection"}
        </span>
        <button className="iconbtn ml-auto" onClick={onClose} aria-label="Close inspector">
          ✕
        </button>
      </div>
      <div className="inspector-body">
        {agent ? (
          <AgentPanel
            snapshot={snapshot}
            agent={agent}
            onToggleServer={onToggleServer}
            onDeleteServer={onDeleteServer}
            onSkillDelete={onSkillDelete}
            onSkillUnlink={onSkillUnlink}
            onSelect={onSelect}
            onNavigate={onNavigate}
          />
        ) : null}

        {server ? (
          <ServerPanel
            server={server}
            owner={serverOwner}
            onToggle={onToggleServer}
            onDelete={onDeleteServer}
          />
        ) : null}

        {overviewId ? (
          <OverviewPanel
            snapshot={snapshot}
            id={overviewId}
            onNavigate={onNavigate}
          />
        ) : null}

        {skill ? (
          <SkillPanel
            snapshot={snapshot}
            skill={skill}
            onDelete={onSkillDelete}
            onUnlink={onSkillUnlink}
            onNavigate={onNavigate}
            onViewManifest={setManifestPath}
          />
        ) : builtIns.length ? (
          <BuiltInSkillPanel
            snapshot={snapshot}
            builtIns={builtIns}
            onNavigate={onNavigate}
            onViewManifest={setManifestPath}
          />
        ) : null}

        {provider ? (
          <ProviderPanel
            snapshot={snapshot}
            provider={provider}
            onNavigate={onNavigate}
          />
        ) : null}

        {finding ? (
          <FindingPanel
            snapshot={snapshot}
            finding={finding}
            onSelect={onSelect}
            onNavigate={onNavigate}
            onToggleServer={onToggleServer}
            onDeleteServer={onDeleteServer}
            onSkillDelete={onSkillDelete}
            onSkillUnlink={onSkillUnlink}
            onSetIgnored={onSetIgnored}
          />
        ) : null}
      </div>
      {manifestPath ? (
        <SkillManifestSheet
          path={manifestPath}
          onClose={() => setManifestPath(null)}
          agentNames={(id) => agentName(snapshot.agents, id)}
        />
      ) : null}
    </aside>
  );
}
