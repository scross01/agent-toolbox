import { AgentMark } from "../agent-mark";
import { EmptyState } from "../empty-state";
import { FindingList, openComparedSkill } from "../findings-parts";
import { Lamp, StateStrip } from "../lamps";
import { copyText } from "../mono";
import { ProviderMark } from "../provider-mark";
import type { Agent, InstallState, ModelProvider } from "../types";
import { providerKey, type ViewProps } from "../view-shared";

/// How many findings the Overview shows; the list keeps the full array so a
/// selection index means the same thing on both destinations.
const OVERVIEW_FINDINGS = 6;

/// The three install states as the landing grid shows them: the same words the
/// Agents table stamps, in the same lamps, so a colour on the grid can never
/// mean something else on the destination it opens.
const STATE_ORDER: InstallState[] = ["installed", "config_only", "not_found"];
const STATE_WORD: Record<InstallState, string> = {
  installed: "Installed",
  config_only: "Config only",
  not_found: "Not installed",
};
const STATE_TONE: Record<InstallState, "ok" | "attention" | "faint"> = {
  installed: "ok",
  config_only: "attention",
  not_found: "faint",
};
const STATE_GLYPH: Record<InstallState, string> = {
  installed: "●",
  config_only: "◐",
  not_found: "○",
};

/// One tile per present agent, installed first, tinted by state. An agent this
/// machine does not have gets no tile: the grid is shortcuts into the Agents
/// table, and there is no row to open for something absent. Its count stays in
/// the legend. A tile is a shortcut into the Agents table, not a second table:
/// it selects the row and opens the destination, where the inspector shows the
/// evidence.
function AgentGrid({
  agents,
  selectedId,
  onOpen,
}: {
  agents: Agent[];
  selectedId: string | null;
  onOpen: (id: string) => void;
}) {
  const ordered = agents
    .filter((agent) => agent.state !== "not_found")
    .sort(
      (a, b) =>
        STATE_ORDER.indexOf(a.state) - STATE_ORDER.indexOf(b.state) ||
        a.name.localeCompare(b.name),
    );
  return (
    <div className="markgrid">
      {ordered.map((agent) => {
        const selected = agent.id === selectedId;
        const word = STATE_WORD[agent.state];
        return (
          <button
            key={agent.id}
            type="button"
            className={`marktile ${agent.state}${selected ? " selected" : ""}`}
            title={`${agent.name} — ${word.toLowerCase()}`}
            aria-label={`${agent.name}, ${word}`}
            aria-current={selected ? "true" : undefined}
            onClick={() => onOpen(agent.id)}
          >
            <AgentMark id={agent.id} size={26} />
            <span className="tile-name">{agent.name}</span>
          </button>
        );
      })}
    </div>
  );
}

/// One tile per normalised provider. The endpoint is the row's identity, so
/// two agents naming the same provider share one tile, as they share one table
/// row on Providers.
function ProviderGrid({
  providers,
  selectedKey,
  onOpen,
}: {
  providers: ModelProvider[];
  selectedKey: string | null;
  onOpen: (provider: ModelProvider) => void;
}) {
  const ordered = [...providers].sort(
    (a, b) => a.name.localeCompare(b.name) || (a.endpoint ?? "").localeCompare(b.endpoint ?? ""),
  );
  return (
    <div className="markgrid">
      {ordered.map((provider) => {
        const key = providerKey(provider);
        const selected = key === selectedKey;
        return (
          <button
            key={key}
            type="button"
            className={`marktile provider${selected ? " selected" : ""}`}
            title={provider.endpoint ?? provider.name}
            aria-label={`${provider.name}, model provider`}
            aria-current={selected ? "true" : undefined}
            onClick={() => onOpen(provider)}
          >
            <ProviderMark endpoint={provider.endpoint} name={provider.name} size={26} />
            <span className="tile-name">{provider.name}</span>
          </button>
        );
      })}
    </div>
  );
}

export function Overview({
  snapshot,
  selection,
  onSelect,
  onRescan,
  onNavigate,
  onSetIgnored,
}: ViewProps) {
  const totals = {
    blocker: snapshot.counters.blockers,
    attention: snapshot.counters.attention,
    note: snapshot.counters.notes,
  } as const;
  const agents = snapshot.agents;
  const counts = {
    installed: agents.filter((agent) => agent.state === "installed").length,
    config_only: agents.filter((agent) => agent.state === "config_only").length,
    not_found: agents.filter((agent) => agent.state === "not_found").length,
  };
  const providers = snapshot.providers;
  // An ignored finding keeps its row and severity but is not active: the
  // Overview lists active ones and states the ignored count beside them.
  const ignored = snapshot.ignored_findings ?? [];
  const activeFindings = snapshot.findings.filter((finding) => !finding.ignored);

  // A tile opens the destination with its row selected, so the grid leads into
  // the table rather than repeating it.
  const openAgent = (id: string) => onNavigate("agents", { kind: "agent", id });
  const openProvider = (provider: ModelProvider) =>
    onNavigate("providers", { kind: "provider", key: providerKey(provider) });

  return (
    <div className="canvas-inner">
      <div className="page-head">
        <h1 className="page-title">Overview</h1>
        <span className="micro meta">
          {snapshot.host}
        </span>
      </div>

      <StateStrip counters={snapshot.counters} />

      <p className="provenance-line">
        Scanned <span className="mono">{snapshot.probes.length}</span> locations in{" "}
        <span className="mono">{snapshot.duration_ms}ms</span> at{" "}
        <span className="mono">{snapshot.generated_at}</span>.{" "}
        {snapshot.usage?.available ? (
          <>
            Usage read from <span className="mono">{snapshot.usage.endpoint}</span>.
          </>
        ) : (
          "Usage is unavailable in this snapshot."
        )}
      </p>

      <div className="section">
        {activeFindings.length === 0 ? (
          <EmptyState
            title={ignored.length > 0 ? "No active findings" : "No findings"}
            action={
              ignored.length > 0 ? (
                // The Findings status filter is local, so this opens the page,
                // not the Ignored view inside it.
                <button className="btn primary" onClick={() => onNavigate("findings")}>
                  Open Findings
                </button>
              ) : (
                <button className="btn primary" onClick={onRescan}>
                  Rescan
                </button>
              )
            }
          >
            {ignored.length > 0
              ? "Every finding is ignored right now. They keep their severity and are listed under the Findings page's Ignored view."
              : "Every probed configuration parsed, no credentials sit in plaintext, and no skill has drifted. The full probe list is in the inspector."}
          </EmptyState>
        ) : (
          <FindingList
            findings={activeFindings}
            limit={OVERVIEW_FINDINGS}
            agents={snapshot.agents}
            totals={totals}
            selection={selection}
            onSetIgnored={onSetIgnored}
            onSelect={(finding) => onSelect({ kind: "finding", id: finding.id })}
            onAction={(finding) => copyText(finding.remediation ?? finding.evidence.file)}
            onCompare={(finding) =>
              openComparedSkill(snapshot.skills, finding, onNavigate, () =>
                copyText(finding.evidence.file),
              )
            }
          />
        )}
        {activeFindings.length > OVERVIEW_FINDINGS ? (
          <button className="iconbtn" style={{ marginTop: "var(--space-3)" }} onClick={() => onNavigate("findings")}>
            {activeFindings.length - OVERVIEW_FINDINGS} more in Findings →
          </button>
        ) : null}
        {ignored.length > 0 ? (
          <button
            className="iconbtn"
            style={{ marginTop: "var(--space-3)" }}
            onClick={() => onNavigate("findings")}
          >
            {snapshot.counters.ignored} ignored · open Findings →
          </button>
        ) : null}
      </div>

      <div className="section">
        <div className="section-head">
          <h2 className="title">Agents</h2>
          <span className="micro" style={{ marginLeft: "auto" }}>
            {agents.length} in inventory
          </span>
        </div>
        <div className="chiprow" style={{ marginTop: "var(--space-4)" }}>
          {STATE_ORDER.map((state) => (
            <Lamp key={state} tone={STATE_TONE[state]} glyph={STATE_GLYPH[state]}>
              {counts[state]} {STATE_WORD[state].toLowerCase()}
            </Lamp>
          ))}
        </div>
        <AgentGrid
          agents={agents}
          selectedId={selection?.kind === "agent" ? selection.id : null}
          onOpen={openAgent}
        />
      </div>

      {providers === undefined ? null : (
        <div className="section">
          <div className="section-head">
            <h2 className="title">Model providers</h2>
            <span className="micro" style={{ marginLeft: "auto" }}>
              {providers.length} by endpoint
            </span>
          </div>
          {providers.length === 0 ? (
            <p className="dim" style={{ marginTop: "var(--space-4)" }}>
              No agent declares a model provider.
            </p>
          ) : (
            <ProviderGrid
              providers={providers}
              selectedKey={selection?.kind === "provider" ? selection.key : null}
              onOpen={openProvider}
            />
          )}
        </div>
      )}
    </div>
  );
}
