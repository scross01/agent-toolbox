import { useMemo, useState } from "react";
import { SURFACE_STATE_WORD, SURFACE_WORD } from "../format";
import { Stamp } from "../lamps";
import { McpGroups } from "../mcp-parts";
import { PathLine } from "../mono";
import { ProviderMark } from "../provider-mark";
import { authWord } from "../provider-auth";
import { SkillList } from "../skill-parts";
import type { Agent, McpServer, Selection, Snapshot, View } from "../types";
import { providerKey } from "../view-shared";

/// A part of the panel that folds: the header stays, so a long list of servers
/// or skills cannot push the next section out of reach. Its counts stay in the
/// Wiring summary above, so the header carries only the section's name.
function FoldSection({ label, children }: { label: string; children: React.ReactNode }) {
  const [open, setOpen] = useState(true);
  return (
    <div className="fold">
      <button
        type="button"
        className="foldhead micro"
        onClick={() => setOpen(!open)}
        aria-expanded={open}
      >
        <span className="caret" aria-hidden="true">
          ▸
        </span>
        {label}
      </button>
      {open ? children : null}
    </div>
  );
}

/// The agent's own panel: what it is, where it lives, and what it wires up.
export function AgentPanel({
  snapshot,
  agent,
  onToggleServer,
  onDeleteServer,
  onSkillDelete,
  onSkillUnlink,
  onSelect,
  onNavigate,
}: {
  snapshot: Snapshot;
  agent: Agent;
  onToggleServer: (server: McpServer, enabled: boolean) => void;
  onDeleteServer: (server: McpServer) => void;
  onSkillDelete: (path: string) => void;
  onSkillUnlink: (path: string) => void;
  onSelect: (selection: Selection) => void;
  onNavigate: (view: View) => void;
}) {
  // A name in the panel goes where its row lives, as the rail would: select it
  // and open the view that holds it.
  const open = (next: Selection, view: View) => {
    onSelect(next);
    onNavigate(view);
  };
  // Own configuration first, then what the agent merely also reads.
  // Memoised at the producer: the lists below group and sort these arrays, and
  // those memos can never hit while the filters hand them a fresh array.
  const agentMcp = useMemo(
    () => snapshot.mcp.filter((server) => server.agent === agent.id && !server.shared),
    [snapshot.mcp, agent.id],
  );
  const agentMcpShared = useMemo(
    () => snapshot.mcp.filter((server) => server.agent === agent.id && server.shared),
    [snapshot.mcp, agent.id],
  );
  const agentSkills = useMemo(
    () => snapshot.skills.filter((entry) => entry.owners.includes(agent.id)),
    [snapshot.skills, agent.id],
  );
  const agentSkillsShared = useMemo(
    () =>
      snapshot.skills.filter(
        (entry) => entry.agents.includes(agent.id) && !entry.owners.includes(agent.id),
      ),
    [snapshot.skills, agent.id],
  );
  // This agent's own provider declarations, active first. The provider row
  // behind each one is the normalised endpoint group it belongs to.
  const agentProviders = (snapshot.providers ?? [])
    .flatMap((provider) =>
      (provider.declarations ?? [])
        .filter((decl) => decl.agent === agent.id)
        .map((decl) => ({ provider, decl })),
    )
    .sort(
      (a, b) =>
        Number(b.decl.active ?? false) - Number(a.decl.active ?? false) ||
        a.decl.name.localeCompare(b.decl.name),
    );

  return (
    <>
      <div className="chiprow">
        <Stamp state={agent.state} />
        {agent.surfaces
          .filter((surface) => surface.state !== "not_found")
          .map((surface) => (
            <span key={surface.surface} className={`stamp ${surface.state}`}>
              {SURFACE_WORD[surface.surface]}
              {surface.state === "config_only" ? " · config only" : ""}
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

      {agent.surfaces.map((surface) => (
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
          {surface.roots.map((root) => (
            <PathLine
              key={root.path}
              label="config"
              marker={root.exists ? "●" : "○"}
              tone={root.exists ? "var(--lamp-ok)" : "var(--ink-faint)"}
              text={root.path}
            />
          ))}
          {!surface.binary && !surface.app && surface.roots.length === 0 ? (
            <span className="value">No path registered for this surface</span>
          ) : null}
        </div>
      ))}

      <div className="field">
        <span className="micro">
          Model providers ·{" "}
          {agent.model_providers === null || agent.model_providers === undefined
            ? "unknown"
            : `${agent.model_providers} configured`}
        </span>
        {agent.model_providers === null || agent.model_providers === undefined ? (
          <span className="value plain" style={{ color: "var(--ink-faint)" }}>
            Unknown — this agent's provider configuration cannot be queried from a local
            file, or it could not be read.
          </span>
        ) : agentProviders.length === 0 ? (
          <span className="value plain" style={{ color: "var(--ink-faint)" }}>
            None configured in this agent's own files.
          </span>
        ) : (
          agentProviders.map(({ provider, decl }) => (
            <span
              className="inspectrow"
              key={`${providerKey(provider)}:${decl.source.file}`}
            >
              <span className="inspecttop">
                <ProviderMark
                  endpoint={decl.endpoint}
                  name={decl.name}
                  size={13}
                  title={provider.endpoint ?? decl.name}
                />
                <button
                  type="button"
                  className="listname"
                  title={`Open ${decl.name} in the Providers view`}
                  onClick={() => open({ kind: "provider", key: providerKey(provider) }, "providers")}
                >
                  {decl.name}
                </button>
                {decl.active && decl.configured !== false ? (
                  <span className="stamp installed">Active</span>
                ) : null}
                {decl.configured === false ? (
                  <span className="stamp off" title="In the auth store but not declared in this provider's config">
                    Not configured
                  </span>
                ) : null}
                <span className="micro dim">
                  {authWord(decl.auth)}
                  {decl.auth_ref ? ` · ${decl.auth_ref}` : ""}
                </span>
              </span>
              <span
                className="inspectpath mono"
                title={`${decl.endpoint ?? "no declared endpoint"} · ${decl.source.file}`}
              >
                {decl.endpoint ?? "—"}
              </span>
            </span>
          ))
        )}
      </div>

      <div className="field">
        <span className="micro">Wiring</span>
        <span className="value plain">
          {agentMcp.length} own MCP · {agentMcpShared.length} read in · {agentSkills.length} own
          skills · {agentSkillsShared.length} read in
        </span>
      </div>

      <FoldSection label="MCP servers">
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
        <span className="micro dim">
          Also reads · {agentMcpShared.length} MCP{" "}
          {agentMcpShared.length === 1 ? "server" : "servers"}
        </span>
        {agentMcpShared.length > 0 ? (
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
        ) : null}
      </FoldSection>

      <FoldSection label="Skills">
        {agentSkills.length === 0 ? (
          <span className="value plain" style={{ color: "var(--ink-faint)" }}>
            None installed in this agent's own directories.
          </span>
        ) : (
          <div className="skillrows">
            <SkillList
              entries={agentSkills}
              agentId={agent.id}
              appName={agent.name}
              onDelete={onSkillDelete}
              onUnlink={onSkillUnlink}
              onOpen={(name) => open({ kind: "skill", name }, "skills")}
            />
          </div>
        )}
        <span className="micro dim">Also reads · {agentSkillsShared.length} skills</span>
        {agentSkillsShared.length > 0 ? (
          <div className="skillrows">
            <SkillList
              entries={agentSkillsShared}
              agentId={agent.id}
              appName={agent.name}
              onOpen={(name) => open({ kind: "skill", name }, "skills")}
            />
          </div>
        ) : null}
      </FoldSection>
    </>
  );
}
