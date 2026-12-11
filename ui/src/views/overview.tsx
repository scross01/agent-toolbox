import { EmptyState } from "../empty-state";
import { FindingList, openComparedSkill } from "../findings-parts";
import { StateStrip } from "../lamps";
import { copyText } from "../mono";
import type { ViewProps } from "../view-shared";
import { AgentTable } from "./agents-view";

/// How many findings the Overview shows; the list keeps the full array so a
/// selection index means the same thing on both destinations.
const OVERVIEW_FINDINGS = 6;

export function Overview({ snapshot, selection, onSelect, onRescan, onNavigate }: ViewProps) {
  const totals = {
    blocker: snapshot.counters.blockers,
    attention: snapshot.counters.attention,
    note: snapshot.counters.notes,
  } as const;
  const agents = snapshot.agents.filter((a) => a.state !== "not_found");

  return (
    <div className="canvas-inner">
      <div className="page-head">
        <h1 className="page-title">Overview</h1>
        <span className="micro" style={{ marginLeft: "auto", color: "var(--ink-faint)" }}>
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
        {snapshot.findings.length === 0 ? (
          <EmptyState
            title="No findings"
            action={
              <button className="btn primary" onClick={onRescan}>
                Rescan
              </button>
            }
          >
            Every probed configuration parsed, no credentials sit in plaintext, and no skill has
            drifted. The full probe list is in the inspector.
          </EmptyState>
        ) : (
          <FindingList
            findings={snapshot.findings}
            limit={OVERVIEW_FINDINGS}
            agents={snapshot.agents}
            totals={totals}
            selection={selection}
            onSelect={(index) => onSelect({ kind: "finding", index })}
            onAction={(finding) => copyText(finding.remediation ?? finding.evidence.file)}
            onCompare={(finding) =>
              openComparedSkill(snapshot.skills, finding, onSelect, onNavigate, () =>
                copyText(finding.evidence.file),
              )
            }
          />
        )}
        {snapshot.findings.length > OVERVIEW_FINDINGS ? (
          <button className="iconbtn" style={{ marginTop: "var(--space-3)" }} onClick={() => onNavigate("findings")}>
            {snapshot.findings.length - OVERVIEW_FINDINGS} more in Findings →
          </button>
        ) : null}
      </div>

      <div className="section">
        <div className="section-head">
          <span className="title">Agents</span>
          <span className="micro" style={{ marginLeft: "auto" }}>
            {agents.length} detected
          </span>
        </div>
        <AgentTable
          agents={agents}
          selection={selection}
          onSelect={onSelect}
          compact
        />
      </div>
    </div>
  );
}
