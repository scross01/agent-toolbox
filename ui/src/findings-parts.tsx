import { AgentMark } from "./agent-mark";
import { SEVERITY_GLYPH, SEVERITY_WORD } from "./format";
import type { Agent, Finding, Selection, Severity } from "./types";

export function FindingRow({
  finding,
  agents,
  index: _index,
  selected,
  onSelect,
  onAction,
  showSeverityWord,
}: {
  finding: Finding;
  agents?: Agent[];
  index: number;
  selected: boolean;
  onSelect: () => void;
  onAction: () => void;
  showSeverityWord?: boolean;
}) {
  const agentNames = (finding.agents ?? [])
    .map((id) => agents?.find((agent) => agent.id === id)?.name ?? id)
    .join(", ");
  const action =
    finding.kind === "secret_in_plaintext"
      ? "Open file"
      : finding.kind === "broken_symlink"
        ? "Copy fix"
        : finding.kind === "skill_drift" || finding.kind === "skill_duplicate"
          ? "Compare"
          : finding.remediation
            ? "Copy fix"
            : "Inspect";
  // A row that contains an action cannot itself be a button: nested buttons are
  // invalid HTML and fire twice. The row is a keyed div, the action a real one.
  return (
    <div
      className={`finding sev-${finding.severity} ${selected ? "selected" : ""}`}
      role="button"
      tabIndex={0}
      onClick={onSelect}
      onKeyDown={(event) => {
        if (event.key === "Enter" || event.key === " ") {
          event.preventDefault();
          onSelect();
        }
      }}
      aria-label={`${showSeverityWord ? SEVERITY_WORD[finding.severity] + ": " : ""}${finding.title}. ${
        agentNames ? `${agentNames}. ` : ""
      }${finding.evidence.file}`}
    >
      <span className="glyph" aria-hidden="true">
        {SEVERITY_GLYPH[finding.severity]}
      </span>
      <span className="titlerow">
        <span className="title">{finding.title}</span>
        {finding.agents?.length ? (
          <span className="finding-agents" title={agentNames}>
            {finding.agents.slice(0, 6).map((id) => (
              <AgentMark
                key={id}
                id={id}
                size={12}
                title={agents?.find((agent) => agent.id === id)?.name ?? id}
              />
            ))}
            {finding.agents.length > 6 ? (
              <span className="micro finding-more">+{finding.agents.length - 6}</span>
            ) : null}
          </span>
        ) : null}
      </span>
      <span className="path">
        {finding.evidence.file}
        {finding.evidence.line ? `:${finding.evidence.line}` : ""}
      </span>
      <button
        type="button"
        className="action"
        onClick={(event) => {
          event.stopPropagation();
          onAction();
        }}
      >
        {action}
      </button>
    </div>
  );
}

/// The full findings array plus a display limit: callers must never slice, or a
/// selection index would be relative to the truncation. Indices stay global.
export function FindingList({
  findings,
  agents,
  selection,
  onSelect,
  onAction,
  showSeverity,
  totals,
  limit,
}: {
  findings: Finding[];
  agents?: Agent[];
  selection: Selection;
  onSelect: (index: number) => void;
  onAction: (finding: Finding) => void;
  showSeverity?: boolean;
  /** True group sizes when this list is a truncation of the full set. */
  totals?: Partial<Record<Severity, number>>;
  /** Rows to show; the array itself stays complete. */
  limit?: number;
}) {
  const shown = limit === undefined ? findings : findings.slice(0, limit);
  const groups: Array<{ severity: Severity; label: string }> = [
    { severity: "blocker", label: "Blockers" },
    { severity: "attention", label: "Attention" },
    { severity: "note", label: "Notes" },
  ];
  return (
    <div>
      {groups.map(({ severity, label }) => {
        const group = shown.filter((f) => f.severity === severity);
        const total = totals?.[severity] ?? group.length;
        if (total === 0) return null;
        return (
          <div className="finding-group" key={severity}>
            <div className="section-head" style={{ marginBottom: "var(--space-1)" }}>
              <span className="title">
                {label} · {total}
              </span>
              {group.length < total ? (
                <span className="micro" style={{ marginLeft: "auto", color: "var(--ink-faint)" }}>
                  showing {group.length}
                </span>
              ) : null}
            </div>
            {group.map((finding) => {
              const index = findings.indexOf(finding);
              return (
                <FindingRow
                  key={`${finding.kind}-${finding.evidence.file}-${index}`}
                  finding={finding}
                  agents={agents}
                  index={index}
                  selected={selection?.kind === "finding" && selection.index === index}
                  onSelect={() => onSelect(index)}
                  onAction={() => onAction(finding)}
                  showSeverityWord={showSeverity}
                />
              );
            })}
          </div>
        );
      })}
    </div>
  );
}
