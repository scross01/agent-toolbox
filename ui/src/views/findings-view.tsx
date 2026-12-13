import { useMemo, useRef, useState } from "react";
import { EmptyState } from "../empty-state";
import {
  CATEGORY_WORD,
  FindingList,
  openComparedSkill,
} from "../findings-parts";
import {
  NO_FILTER,
  filterActive,
  filterFindings,
  type FindingFilter,
} from "../findings-filter";
import { SEVERITY_WORD } from "../format";
import { copyText } from "../mono";
import type { FindingCategory, Severity } from "../types";
import type { ViewProps } from "../view-shared";

const CATEGORY_FILTERS: Array<{ value: FindingCategory | null; label: string }> = [
  { value: null, label: "All" },
  { value: "skill", label: "Skill" },
  { value: "mcp", label: "MCP" },
  { value: "provider", label: "Provider" },
  { value: "plugin", label: "Plugin" },
  { value: "hook", label: "Hook" },
  { value: "agent", label: "Agent" },
];

const SEVERITY_FILTERS: Array<{ value: Severity | null; label: string }> = [
  { value: null, label: "All" },
  { value: "blocker", label: "Blocker" },
  { value: "attention", label: "Attention" },
  { value: "note", label: "Note" },
];

/// The one filter rule for this page, rendered as controls. Pure so a test can
/// render an active state without a DOM.
export function FilterBar({
  filter,
  onChange,
}: {
  filter: FindingFilter;
  onChange: (filter: FindingFilter) => void;
}) {
  return (
    <div className="finding-filter">
      <input
        type="search"
        className="finding-search"
        value={filter.query}
        onChange={(event) => onChange({ ...filter, query: event.target.value })}
        placeholder="Search title, path, agent…"
        aria-label="Search findings"
      />
      <div className="chiprow" role="group" aria-label="Filter by category">
        {CATEGORY_FILTERS.map(({ value, label }) => (
          <button
            type="button"
            className="chip"
            key={label}
            aria-pressed={filter.category === value}
            onClick={() => onChange({ ...filter, category: value })}
          >
            {label}
          </button>
        ))}
      </div>
      <div className="chiprow" role="group" aria-label="Filter by severity">
        {SEVERITY_FILTERS.map(({ value, label }) => (
          <button
            type="button"
            className="chip"
            key={label}
            aria-pressed={filter.severity === value}
            onClick={() => onChange({ ...filter, severity: value })}
          >
            {label}
          </button>
        ))}
      </div>
    </div>
  );
}

/// The only place a narrowed number may appear. The page head, the rail badge
/// and the StateStrip counters keep the unfiltered totals.
export function ActiveFilterLine({
  filter,
  shown,
  total,
  onClear,
}: {
  filter: FindingFilter;
  shown: number;
  total: number;
  onClear: () => void;
}) {
  if (!filterActive(filter)) return null;
  const words = [
    filter.category ? CATEGORY_WORD[filter.category] : null,
    filter.severity ? SEVERITY_WORD[filter.severity] : null,
    filter.query.trim() ? `"${filter.query.trim()}"` : null,
  ].filter(Boolean);
  return (
    <div className="filterbar finding-active-filter" aria-live="polite">
      <span>
        Filtered · <b>{shown}</b> of {total}
        {words.length ? ` · ${words.join(" · ")}` : ""}
      </span>
      <button type="button" className="btn" onClick={onClear}>
        Clear
      </button>
    </div>
  );
}

export function FindingsView({
  snapshot,
  selection,
  onSelect,
  onNavigate,
  onOpenHistory,
}: ViewProps) {
  const [filter, setFilter] = useState(NO_FILTER);
  const container = useRef<HTMLDivElement>(null);
  const filtered = useMemo(
    () => filterFindings(snapshot.findings, filter),
    [snapshot.findings, filter],
  );
  const active = filterActive(filter);
  const selectedId = selection?.kind === "finding" ? selection.id : null;

  const move = (delta: number) => {
    if (filtered.length === 0) return;
    const current = filtered.findIndex((finding) => finding.id === selectedId);
    const next =
      current < 0
        ? delta > 0
          ? 0
          : filtered.length - 1
        : Math.min(Math.max(current + delta, 0), filtered.length - 1);
    onSelect({ kind: "finding", id: filtered[next].id });
  };

  const onKeyDown = (event: React.KeyboardEvent<HTMLDivElement>) => {
    const target = event.target as HTMLElement;
    const inSearch =
      target instanceof HTMLInputElement && target.type === "search";
    const typing =
      target instanceof HTMLInputElement || target instanceof HTMLTextAreaElement;
    if (event.key === "/" && !typing) {
      event.preventDefault();
      container.current
        ?.querySelector<HTMLInputElement>('input[type="search"]')
        ?.focus();
      return;
    }
    if (event.key === "Escape" && inSearch) {
      event.preventDefault();
      // The app's window listener must not also step a view back.
      event.stopPropagation();
      // One Escape clears the query, the next clears the filters.
      setFilter((current) =>
        current.query ? { ...current, query: "" } : NO_FILTER,
      );
      return;
    }
    if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      if (inSearch) return; // the arrows move the caret there
      event.preventDefault();
      move(event.key === "ArrowDown" ? 1 : -1);
      return;
    }
    if (event.key === "Enter" && inSearch) {
      const opened =
        filtered.find((finding) => finding.id === selectedId) ?? filtered[0];
      if (opened) onSelect({ kind: "finding", id: opened.id });
    }
  };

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
    <div className="canvas-inner" ref={container} onKeyDown={onKeyDown}>
      <div className="page-head">
        <h1 className="page-title">Findings</h1>
        <span className="micro meta">
          {snapshot.counters.findings} total · unfiltered
        </span>
        <button type="button" className="btn" onClick={onOpenHistory}>
          Recent edits
        </button>
      </div>
      <div className="section" style={{ marginTop: "var(--space-4)" }}>
        <FilterBar filter={filter} onChange={setFilter} />
        <ActiveFilterLine
          filter={filter}
          shown={filtered.length}
          total={snapshot.findings.length}
          onClear={() => setFilter(NO_FILTER)}
        />
        {filtered.length === 0 ? (
          <EmptyState
            title="No findings match"
            action={
              <button type="button" className="btn" onClick={() => setFilter(NO_FILTER)}>
                Clear filters
              </button>
            }
          >
            Nothing matches the active filter. All {snapshot.findings.length} findings are
            still counted in the rail and the page head.
          </EmptyState>
        ) : (
          <FindingList
            findings={filtered}
            agents={snapshot.agents}
            selection={selection}
            flat={active}
            showSeverity={active}
            onSelect={(finding) => onSelect({ kind: "finding", id: finding.id })}
            onAction={(finding) => copyText(finding.remediation ?? finding.evidence.file)}
            onCompare={(finding) =>
              openComparedSkill(snapshot.skills, finding, onSelect, onNavigate, () =>
                copyText(finding.evidence.file),
              )
            }
          />
        )}
      </div>
    </div>
  );
}
