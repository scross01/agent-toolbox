import { SURFACE_STATE_WORD, SURFACE_WORD } from "../format";
import { Stamp } from "../lamps";
import { McpGroups } from "../mcp-parts";
import { PathLine } from "../mono";
import { SkillList } from "../skill-parts";
import type { Agent, McpServer, Selection, Snapshot, View } from "../types";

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
  const agentMcp = snapshot.mcp.filter((server) => server.agent === agent.id && !server.shared);
  const agentMcpShared = snapshot.mcp.filter(
    (server) => server.agent === agent.id && server.shared,
  );
  const agentSkills = snapshot.skills.filter((entry) => entry.owners.includes(agent.id));
  const agentSkillsShared = snapshot.skills.filter(
    (entry) => entry.agents.includes(agent.id) && !entry.owners.includes(agent.id),
  );

  return (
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
  );
}
