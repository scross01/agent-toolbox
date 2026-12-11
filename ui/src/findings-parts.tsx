import { useMemo, useState } from "react";
import { AgentMark } from "./agent-mark";
import { SEVERITY_GLYPH, SEVERITY_WORD } from "./format";
import { agentName } from "./view-shared";
import { desktopInvoke, openOnDisk } from "./panels/desktop";
import type { Agent, Finding, Selection, Severity, Skill, View } from "./types";

/// The skill a drift or duplicate finding is about, named by the file its
/// evidence cites: the first of the copies the finding lists. Undefined when
/// no scanned skill carries that path, so the caller can fall back to copying.
export function skillForFinding(skills: Skill[], finding: Finding): Skill | undefined {
  return skills.find((skill) =>
    skill.copies.some(
      (copy) => copy.real_path === finding.evidence.file || copy.dir === finding.evidence.file,
    ),
  );
}

/// "Open copies" on a drift/duplicate finding: open that skill's panel, where
/// every copy is listed, as the palette opens a skill. A byte-level comparison
/// is deferred; the button names what it does. A finding whose skill is no
/// longer scanned falls back to copying its path.
export function openComparedSkill(
  skills: Skill[],
  finding: Finding,
  onSelect: (selection: Selection) => void,
  onNavigate: (view: View) => void,
  fallback: () => void,
): void {
  const skill = skillForFinding(skills, finding);
  if (!skill) {
    fallback();
    return;
  }
  onSelect({ kind: "skill", name: skill.name });
  onNavigate("skills");
}

export function FindingRow({
  finding,
  agents,
  selected,
  onSelect,
  onAction,
  onCompare,
  showSeverityWord,
}: {
  finding: Finding;
  agents?: Agent[];
  selected: boolean;
  onSelect: () => void;
  onAction: () => void;
  /// Open the skill a drift/duplicate finding compares. Absent, the button
  /// says so honestly and copies the path instead.
  onCompare?: () => void;
  showSeverityWord?: boolean;
}) {
  const agentNames = (finding.agents ?? [])
    .map((id) => (agents ? agentName(agents, id) : id))
    .join(", ");
  // Only the desktop shell can open a file, so the secret row's button is
  // "Open file" there and an honest copy action in the browser build. The
  // opener takes the absolute provenance path, never the display label.
  const opensFile = finding.kind === "secret_in_plaintext" && Boolean(desktopInvoke);
  const compares =
    (finding.kind === "skill_drift" || finding.kind === "skill_duplicate") &&
    Boolean(onCompare);
  const [openError, setOpenError] = useState<string | null>(null);
  const action = opensFile
    ? "Open file"
    : finding.kind === "secret_in_plaintext"
      ? "Copy path"
      : finding.kind === "broken_symlink"
        ? "Copy fix"
        : finding.kind === "skill_drift" || finding.kind === "skill_duplicate"
          ? compares
            ? "Open copies"
            : "Copy path"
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
        // A key pressed on the nested action belongs to that button; acting
        // here as well would swallow its activation.
        if (event.target !== event.currentTarget) return;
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
                title={agents ? agentName(agents, id) : id}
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
        title={opensFile ? `Open ${finding.evidence.file}` : undefined}
        onClick={(event) => {
          event.stopPropagation();
          if (compares) {
            onCompare?.();
            return;
          }
          if (action === "Inspect") {
            onSelect();
            return;
          }
          if (!opensFile) {
            onAction();
            return;
          }
          setOpenError(null);
          void openOnDisk("edit", finding.evidence.path ?? finding.evidence.file).catch(
            (error) => {
              setOpenError(error instanceof Error ? error.message : String(error));
            },
          );
        }}
      >
        {action}
      </button>
      {openError ? (
        <span className="open-error" role="alert">
          {openError}
        </span>
      ) : null}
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
  onCompare,
  showSeverity,
  totals,
  limit,
}: {
  findings: Finding[];
  agents?: Agent[];
  selection: Selection;
  onSelect: (index: number) => void;
  onAction: (finding: Finding) => void;
  onCompare?: (finding: Finding) => void;
  showSeverity?: boolean;
  /** True group sizes when this list is a truncation of the full set. */
  totals?: Partial<Record<Severity, number>>;
  /** Rows to show; the array itself stays complete. */
  limit?: number;
}) {
  // One pass builds both the per-severity groups and the position map: the
  // groups used to re-filter the whole list per severity, and each row looked
  // its index up with indexOf.
  const groups: Array<{ severity: Severity; label: string }> = [
    { severity: "blocker", label: "Blockers" },
    { severity: "attention", label: "Attention" },
    { severity: "note", label: "Notes" },
  ];
  const { grouped, position } = useMemo(() => {
    const shown = limit === undefined ? findings : findings.slice(0, limit);
    const by = new Map<Severity, Finding[]>([
      ["blocker", []],
      ["attention", []],
      ["note", []],
    ]);
    for (const finding of shown) by.get(finding.severity)?.push(finding);
    return {
      grouped: by,
      position: new Map(findings.map((finding, index) => [finding, index])),
    };
  }, [findings, limit]);
  return (
    <div>
      {groups.map(({ severity, label }) => {
        const group = grouped.get(severity) ?? [];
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
              const index = position.get(finding) ?? 0;
              return (
                <FindingRow
                  key={`${finding.kind}-${finding.evidence.file}-${index}`}
                  finding={finding}
                  agents={agents}
                  selected={selection?.kind === "finding" && selection.index === index}
                  onSelect={() => onSelect(index)}
                  onAction={() => onAction(finding)}
                  onCompare={onCompare ? () => onCompare(finding) : undefined}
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
