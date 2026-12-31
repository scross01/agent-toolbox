import { useMemo, useState } from "react";
import { HookList, PluginList } from "../extension-parts";
import { AgentMark } from "../agent-mark";
import { FileIcon } from "../icons";
import { SURFACE_STATE_WORD, SURFACE_WORD } from "../format";
import { Stamp } from "../lamps";
import { McpGroups } from "../mcp-parts";
import { Dash, PathLine, PathRow } from "../mono";
import { ProviderMark } from "../provider-mark";
import { authWord } from "../provider-auth";
import { SkillList } from "../skill-parts";
import type { Agent, McpServer, Selection, Snapshot, View } from "../types";
import { providerKey } from "../view-shared";

/// A part of the panel that folds: the header stays, so a long list of servers
/// or skills cannot push the next section out of reach. The header carries the
/// section's own count: nothing above the sections totals the panel any more.
///
/// `startOpen` is false for a section the reader did not come here for: the
/// skills an agent ships are reference, not its own wiring.
function FoldSection({
  label,
  startOpen = true,
  children,
}: {
  label: string;
  startOpen?: boolean;
  children: React.ReactNode;
}) {
  const [open, setOpen] = useState(startOpen);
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
  onNavigate: (view: View, selection?: Selection) => void;
}) {
  // A name in the panel goes where its row lives, as the rail would: select it
  // and open the view that holds it.
  const open = (next: Selection, view: View) => onNavigate(view, next);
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
  // The skills this agent's installation ships. They are not installs, so they
  // sit in their own section rather than in the two skill lists above.
  const agentBuiltIn = useMemo(
    () => snapshot.built_in_skills.filter((built) => built.agent === agent.id),
    [snapshot.built_in_skills, agent.id],
  );
  const agentSkillsShared = useMemo(
    () =>
      snapshot.skills.filter(
        (entry) => entry.agents.includes(agent.id) && !entry.owners.includes(agent.id),
      ),
    [snapshot.skills, agent.id],
  );
  // Read-only extension points. `?? []` keeps an older snapshot, which does not
  // carry these arrays, from breaking the panel.
  const agentPlugins = useMemo(
    () => (snapshot.plugins ?? []).filter((entry) => entry.agent === agent.id),
    [snapshot.plugins, agent.id],
  );
  const agentHooks = useMemo(
    () => (snapshot.hooks ?? []).filter((entry) => entry.agent === agent.id),
    [snapshot.hooks, agent.id],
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
        {(agent.roles ?? ["harness"]).includes("orchestrator") ? (
          <span className="stamp" title="Runs other agent harnesses">
            Orchestrator
          </span>
        ) : null}
        {(agent.roles ?? ["harness"]).includes("orchestrator") &&
        (agent.roles ?? ["harness"]).includes("harness") ? (
          <span className="stamp" title="Calls model providers directly">
            Harness
          </span>
        ) : null}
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
          {surface.app ? <PathLine label="bundle" text={surface.app} /> : null}
          {surface.binary ? (
            <PathLine
              label={surface.surface === "cli" ? "binary" : "app binary"}
              text={surface.binary}
            />
          ) : null}
          {[...surface.roots]
            .sort((a, b) => a.path.localeCompare(b.path))
            .map((root) => (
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

      {(agent.roles ?? ["harness"]).includes("orchestrator") ? (
        <FoldSection
          label={`Runs · ${agent.hosts == null ? "unknown" : agent.hosts.length}`}
        >
          {agent.hosts == null ? (
            <span className="value plain faint">
              Unknown — this orchestrator's hosted-agent configuration could not be read.
            </span>
          ) : agent.hosts.length === 0 ? (
            <span className="value plain faint">
              No hosted agent configured on this machine.
            </span>
          ) : (
            agent.hosts.map((hosted) => {
              const row = snapshot.agents.find((entry) => entry.id === hosted.agent);
              const evidence =
                hosted.state === "configured" && hosted.source
                  ? `${hosted.source.file}${hosted.source.line ? `:${hosted.source.line}` : ""}`
                  : "Supported by vendor docs; no local config found";
              return (
                <span className="inspectrow" key={hosted.agent}>
                  <span className="inspecttop">
                    <AgentMark id={hosted.agent} size={13} />
                    <button
                      type="button"
                      className="listname"
                      disabled={!row}
                      title={evidence}
                      onClick={() => row && open({ kind: "agent", id: hosted.agent }, "agents")}
                    >
                      {row ? row.name : hosted.agent}
                    </button>
                    <span
                      className={`stamp${hosted.state === "configured" ? "" : " faint"}`}
                      title={evidence}
                    >
                      {hosted.state === "configured" ? "configured" : "capable"}
                    </span>
                    {!row ? <span className="micro faint">not installed</span> : null}
                  </span>
                  <span className="inspectpath mono">{evidence}</span>
                </span>
              );
            })
          )}
          {agent.roots.length > 0 ? (
            <span className="micro dim">
              Probed: {agent.roots.map((root) => root.path).join(", ")}
            </span>
          ) : null}
          <span className="micro dim">
            MCP servers, skills and model providers for these runs belong to the hosted
            agents — see their rows.
          </span>
        </FoldSection>
      ) : null}

      <div className="field">
        <span className="micro">
          Model providers ·{" "}
          {agent.model_providers === null || agent.model_providers === undefined
            ? "unknown"
            : `${agent.model_providers} configured`}
        </span>
        {agent.model_providers === null || agent.model_providers === undefined ? (
          <span className="value plain faint">
            Unknown — this agent's provider configuration cannot be queried from a local
            file, or it could not be read.
          </span>
        ) : agentProviders.length === 0 ? (
          <span className="value plain faint">
            None configured in this agent's own files.
          </span>
        ) : (
          agentProviders.map(({ provider, decl }) => (
            <span
              className="inspectrow providerrow"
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
                  title={`View ${decl.name} in the Providers view`}
                  onClick={() => open({ kind: "provider", key: providerKey(provider) }, "providers")}
                >
                  {decl.name}
                </button>
                <span className="micro dim">
                  {authWord(decl.auth)}
                  {decl.auth_ref ? ` · ${decl.auth_ref}` : ""}
                </span>
                {decl.active && decl.configured !== false ? (
                  <span className="stamp installed">Default</span>
                ) : null}
                {decl.enabled === false ? (
                  <span className="stamp off" title="Turned off in the app">
                    Off
                  </span>
                ) : null}
                {decl.configured === false ? (
                  <span className="stamp off" title="In the auth store but not declared in this provider's config">
                    Not configured
                  </span>
                ) : null}
              </span>
              <span
                className="inspectpath mono"
                title={`${decl.endpoint ?? "no declared endpoint"} · ${decl.source.file}`}
              >
                {decl.endpoint ?? <Dash />}
              </span>
            </span>
          ))
        )}
      </div>

      <FoldSection
        label={`MCP servers · ${agent.mcp_servers == null ? "unknown" : agentMcp.length}`}
      >
        {agent.mcp_servers == null ? (
          <span className="value plain faint">
            Unknown — this agent stores its MCP configuration where Agent Toolbox
            cannot read it, or a source could not be read.
          </span>
        ) : agentMcp.length === 0 ? (
          <span className="value plain faint">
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

      <FoldSection label={`Skills · ${agentSkills.length}`}>
        {agentSkills.length === 0 ? (
          <span className="value plain faint">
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
      </FoldSection>

      {/* A skill the agent reads from somewhere else is not its install, so it
          gets its own section rather than a sub-label under `Skills`. Open to
          start: a reader who opens this panel is usually asking what the agent
          loads, not only what it owns. */}
      <FoldSection label={`Shared skills · ${agentSkillsShared.length}`}>
        {agentSkillsShared.length === 0 ? (
          <span className="value plain faint">
            None read from another directory.
          </span>
        ) : (
          <div className="skillrows">
            <SkillList
              entries={agentSkillsShared}
              agentId={agent.id}
              appName={agent.name}
              onOpen={(name) => open({ kind: "skill", name }, "skills")}
            />
          </div>
        )}
      </FoldSection>

      {/* Folded to start: a shipped skill is not this agent's configuration,
          and some agents carry dozens. The name opens the built-in panel in
          place — the Skills table hides that class to begin with, so there is
          no row to travel to.

          The rows are drawn like the panel's own skill rows above: a leading
          mark, the name, the `off` stamp where the vendor skips it, and the
          directory beneath. The mark is the page a real directory copy wears:
          a shipped skill is a directory on disk too, and the section's own
          label already says where it came from. */}
      <FoldSection label={`Built in skills · ${agentBuiltIn.length}`} startOpen={false}>
        {agentBuiltIn.length === 0 ? (
          <span className="value plain faint">
            None shipped with this agent's installation.
          </span>
        ) : (
          <div className="skillrows">
            {agentBuiltIn.map((built) => (
              <span className="inspectrow" key={built.dir}>
                <span className="inspecttop">
                  <span
                    className="copymark"
                    role="img"
                    aria-label="Built in"
                    title={
                      built.disabled
                        ? `Ships with ${agent.name}; switched off in ${agent.name}, and the files still ship with the install`
                        : `Ships with ${agent.name}'s installation`
                    }
                  >
                    <FileIcon />
                  </span>
                  <button
                    type="button"
                    className="listname"
                    title={`View ${built.name}`}
                    onClick={() => onSelect({ kind: "skill", name: built.name })}
                  >
                    {built.name}
                  </button>
                  {built.disabled ? (
                    <span
                      className="stamp off"
                      title={`switched off in ${agent.name}; the files still ship with the install`}
                      aria-label={`switched off in ${agent.name}`}
                    >
                      off
                    </span>
                  ) : null}
                </span>
                <PathRow
                  path={built.dir}
                  kind="dir"
                  text={built.dir}
                  label="built-in directory"
                  title={`${built.dir} · ${built.lines} lines · ${(built.bytes / 1024).toFixed(1)} KB`}
                />
              </span>
            ))}
          </div>
        )}
        <span className="micro dim">
          Shipped with the installation · not counted as installed
        </span>
      </FoldSection>

      {/* Plugins and hooks are the other two extension points an agent's own
          configuration declares. Read-only in v1: a hook command runs on the
          user's machine, so editing one needs its own safety design. */}
      <FoldSection
        label={`Plugins · ${agent.plugins == null ? "unknown" : agent.plugins}`}
      >
        {agent.plugins == null ? (
          <span className="value plain faint">
            Unknown — a plugin source could not be read.
          </span>
        ) : agentPlugins.length === 0 ? (
          <span className="value plain faint">
            None declared or installed in this agent's own files.
          </span>
        ) : (
          <PluginList entries={agentPlugins} />
        )}
      </FoldSection>

      <FoldSection label={`Hooks · ${agent.hooks == null ? "unknown" : agent.hooks}`}>
        {agent.hooks == null ? (
          <span className="value plain faint">
            Unknown — a hook source could not be read.
          </span>
        ) : agentHooks.length === 0 ? (
          <span className="value plain faint">
            None declared in this agent's own files.
          </span>
        ) : (
          <HookList entries={agentHooks} />
        )}
      </FoldSection>
    </>
  );
}
