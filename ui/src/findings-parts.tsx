import { useMemo, useState } from "react";
import { AgentMark } from "./agent-mark";
import { SEVERITY_GLYPH, SEVERITY_WORD } from "./format";
import { agentName } from "./view-shared";
import { desktopAvailable, openOnDisk } from "./panels/desktop";
import type {
  Agent,
  Finding,
  FindingCategory,
  FindingTarget,
  IgnoredFinding,
  Selection,
  Severity,
  Skill,
  View,
} from "./types";

/// The one word each surface is called by, in rows, filters and the inspector.
export const CATEGORY_WORD: Record<FindingCategory, string> = {
  agent: "Agent",
  skill: "Skill",
  mcp: "MCP",
  provider: "Provider",
  plugin: "Plugin",
  hook: "Hook",
};

/// A key for "the same subject", used to relate findings without comparing
/// JSON: an explicit switch is the contract, `JSON.stringify`'s key order is not.
export function targetKey(target: FindingTarget | null): string {
  if (!target) return "";
  switch (target.kind) {
    case "mcp_server":
      return `mcp_server:${target.agent}:${target.name}:${target.file}`;
    case "mcp_server_overview":
      return `mcp_server_overview:${target.name}`;
    case "skill_copy":
      return `skill_copy:${target.path}`;
    case "skill":
      return `skill:${target.name}`;
    case "agent":
      return `agent:${target.id}`;
    case "app_database":
      return `app_database:${target.app}:${target.path}`;
    case "file":
      return `file:${target.path}`;
  }
}

/// The selection a target opens, or null when it names nothing selectable. A
/// skill copy resolves to the skill it belongs to, so the panel can list every
/// copy; an unknown copy has no selection rather than a wrong one.
export function selectionForTarget(
  skills: Skill[],
  target: FindingTarget | null,
): Selection {
  if (!target) return null;
  switch (target.kind) {
    case "mcp_server":
      return {
        kind: "server",
        agent: target.agent,
        name: target.name,
        file: target.file,
      };
    case "mcp_server_overview":
      return { kind: "server_overview", name: target.name };
    case "skill":
      return { kind: "skill", name: target.name };
    case "skill_copy": {
      const skill = skills.find((entry) =>
        entry.copies.some(
          (copy) => copy.real_path === target.path || copy.dir === target.path,
        ),
      );
      return skill ? { kind: "skill", name: skill.name } : null;
    }
    case "agent":
      return { kind: "agent", id: target.id };
    case "app_database":
    case "file":
      return null;
  }
}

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
  onNavigate: (view: View, selection?: Selection) => void,
  fallback: () => void,
): void {
  const skill = skillForFinding(skills, finding);
  if (!skill) {
    fallback();
    return;
  }
  onNavigate("skills", { kind: "skill", name: skill.name });
}

/// The ignore entry for one finding: the id that survives a rescan, plus the
/// title and file the Ignored view can show when the finding is gone.
export function ignoreTarget(finding: Finding): IgnoredFinding {
  return { id: finding.id, title: finding.title, file: finding.evidence.file };
}

export function FindingRow({
  finding,
  agents,
  selected,
  onSelect,
  onAction,
  onCompare,
  onSetIgnored,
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
  /// Toggle this row's persisted ignore mark. Absent, an ignored row keeps
  /// whatever action its kind has.
  onSetIgnored?: (target: IgnoredFinding, ignored: boolean) => void;
  showSeverityWord?: boolean;
}) {
  const agentNames = (finding.agents ?? [])
    .map((id) => (agents ? agentName(agents, id) : id))
    .join(", ");
  const categoryWord = CATEGORY_WORD[finding.category];
  const alsoWords = finding.also_in.map((category) => CATEGORY_WORD[category]).join(", ");
  // Only the desktop shell can open a file, so the secret row's button is
  // "Open file" there and an honest copy action in the browser build. The
  // opener takes the absolute provenance path, never the display label.
  const opensFile = finding.kind === "secret_in_plaintext" && Boolean(desktopAvailable);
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
      aria-label={`${showSeverityWord ? SEVERITY_WORD[finding.severity] + ": " : ""}${finding.ignored ? "Ignored. " : ""}${finding.title}. ${categoryWord}. ${
        agentNames ? `${agentNames}. ` : ""
      }${finding.evidence.file}`}
    >
      <span className="glyph" aria-hidden="true">
        {SEVERITY_GLYPH[finding.severity]}
      </span>
      <span className="titlerow">
        <span className="title">{finding.title}</span>
        {finding.ignored ? (
          <span
            className="stamp off"
            title="Left out of the active counts and the exit code"
          >
            IGNORED
          </span>
        ) : null}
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
        <span className="finding-category">{categoryWord}</span>
        {finding.also_in.length ? (
          <span className="finding-category" title={`also in ${alsoWords}`}>
            {` +${finding.also_in.length}`}
          </span>
        ) : null}
        {" · "}
        {finding.evidence.file}
        {finding.evidence.line ? `:${finding.evidence.line}` : ""}
      </span>
      <div className="finding-actions">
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
        {onSetIgnored ? (
          <button
            type="button"
            className="action"
            title={
              finding.ignored
                ? "Restore this finding to the active counts and the exit code"
                : "Keep this finding, but leave it out of the active counts and the exit code"
            }
            aria-label={
              finding.ignored
                ? `Un-ignore ${finding.title}`
                : `Ignore ${finding.title}`
            }
            onClick={(event) => {
              event.stopPropagation();
              onSetIgnored(ignoreTarget(finding), !finding.ignored);
            }}
          >
            {finding.ignored ? "Un-ignore" : "Ignore"}
          </button>
        ) : null}
      </div>
      {openError ? (
        <span className="open-error" role="alert">
          {openError}
        </span>
      ) : null}
    </div>
  );
}

/// The full findings array plus a display limit: callers must never slice, or a
/// selection would be relative to the truncation. Ids stay global.
export function FindingList({
  findings,
  agents,
  selection,
  onSelect,
  onAction,
  onCompare,
  onSetIgnored,
  showSeverity,
  totals,
  limit,
  flat,
}: {
  findings: Finding[];
  agents?: Agent[];
  selection: Selection;
  onSelect: (finding: Finding) => void;
  onAction: (finding: Finding) => void;
  onCompare?: (finding: Finding) => void;
  onSetIgnored?: (target: IgnoredFinding, ignored: boolean) => void;
  showSeverity?: boolean;
  /** True group sizes when this list is a truncation of the full set. */
  totals?: Partial<Record<Severity, number>>;
  /** Rows to show; the array itself stays complete. */
  limit?: number;
  /// One list in the array's own order, no severity headers: a filtered list
  /// already says each row's severity in its aria-label.
  flat?: boolean;
}) {
  const groups: Array<{ severity: Severity; label: string }> = [
    { severity: "blocker", label: "Blockers" },
    { severity: "attention", label: "Attention" },
    { severity: "note", label: "Notes" },
  ];
  const grouped = useMemo(() => {
    const shown = limit === undefined ? findings : findings.slice(0, limit);
    const by = new Map<Severity, Finding[]>([
      ["blocker", []],
      ["attention", []],
      ["note", []],
    ]);
    for (const finding of shown) by.get(finding.severity)?.push(finding);
    return by;
  }, [findings, limit]);
  const selectedId = selection?.kind === "finding" ? selection.id : null;
  const row = (finding: Finding) => (
    <FindingRow
      key={finding.id}
      finding={finding}
      agents={agents}
      selected={finding.id === selectedId}
      onSelect={() => onSelect(finding)}
      onAction={() => onAction(finding)}
      onCompare={onCompare ? () => onCompare(finding) : undefined}
      onSetIgnored={onSetIgnored}
      showSeverityWord={showSeverity}
    />
  );
  if (flat) {
    return (
      <div>{(limit === undefined ? findings : findings.slice(0, limit)).map(row)}</div>
    );
  }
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
                <span className="micro meta">
                  showing {group.length}
                </span>
              ) : null}
            </div>
            {group.map(row)}
          </div>
        );
      })}
    </div>
  );
}
