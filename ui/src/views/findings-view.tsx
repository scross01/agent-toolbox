import { EmptyState } from "../empty-state";
import { FindingList, openComparedSkill } from "../findings-parts";
import { copyText } from "../mono";
import type { ViewProps } from "../view-shared";

export function FindingsView({ snapshot, selection, onSelect, onNavigate }: ViewProps) {
  if (snapshot.findings.length === 0) {
    return (
      <div className="canvas-inner">
        <h1 className="page-title">Findings</h1>
        <EmptyState title="No findings">
          Every probed configuration parsed, no credential sits in plaintext, and no skill has
          drifted.
        </EmptyState>
      </div>
    );
  }

  return (
    <div className="canvas-inner">
      <div className="page-head">
        <h1 className="page-title">Findings</h1>
        <span className="micro" style={{ marginLeft: "auto", color: "var(--ink-faint)" }}>
          {snapshot.counters.findings} total · unfiltered
        </span>
      </div>
      <div className="section" style={{ marginTop: "var(--space-4)" }}>
        <FindingList
          findings={snapshot.findings}
          agents={snapshot.agents}
          selection={selection}
          showSeverity
          onSelect={(index) => onSelect({ kind: "finding", index })}
          onAction={(finding) => copyText(finding.remediation ?? finding.evidence.file)}
          onCompare={(finding) =>
            openComparedSkill(snapshot.skills, finding, onSelect, onNavigate, () =>
              copyText(finding.evidence.file),
            )
          }
        />
      </div>
    </div>
  );
}
