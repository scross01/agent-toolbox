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
  ignoredRows,
  type FindingFilter,
} from "../findings-filter";
import { CONCERN_WORD } from "../format";
import { copyText } from "../mono";
import type { Concern, FindingCategory, IgnoredFinding } from "../types";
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

const CONCERN_FILTERS: Array<{ value: Concern | null; label: string }> = [
  { value: null, label: "All" },
  { value: "broken", label: "Broken" },
  { value: "credentials", label: "Credentials" },
  { value: "attention", label: "Attention" },
  { value: "note", label: "Note" },
];

/// The status chips: the ignored rows are their own view, never a concern.
const STATUS_FILTERS: Array<{ value: boolean; label: string }> = [
  { value: false, label: "Active" },
  { value: true, label: "Ignored" },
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
      <div className="chiprow" role="group" aria-label="Filter by status">
        {STATUS_FILTERS.map(({ value, label }) => (
          <button
            type="button"
            className={`chip ${filter.ignored === value ? "on" : ""}`}
            key={label}
            aria-pressed={filter.ignored === value}
            onClick={() =>
              onChange({ ...filter, ignored: value, category: null, concern: null })
            }
          >
            {label}
          </button>
        ))}
      </div>
      {filter.ignored ? null : (
        <>
          <div className="chiprow" role="group" aria-label="Filter by category">
            {CATEGORY_FILTERS.map(({ value, label }) => (
              <button
                type="button"
                className={`chip ${filter.category === value ? "on" : ""}`}
                key={label}
                aria-pressed={filter.category === value}
                onClick={() => onChange({ ...filter, category: value })}
              >
                {label}
              </button>
            ))}
          </div>
          <div className="chiprow" role="group" aria-label="Filter by concern">
            {CONCERN_FILTERS.map(({ value, label }) => (
              <button
                type="button"
                className={`chip ${filter.concern === value ? "on" : ""}`}
                key={label}
                aria-pressed={filter.concern === value}
                onClick={() => onChange({ ...filter, concern: value })}
              >
                {label}
              </button>
            ))}
          </div>
        </>
      )}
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
    filter.ignored ? "Ignored" : null,
    filter.category ? CATEGORY_WORD[filter.category] : null,
    filter.concern ? CONCERN_WORD[filter.concern] : null,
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

/// The stale half of the Ignored view: store entries whose finding is no
/// longer in the scan. Exported like `FilterBar` so a server-rendered test can
/// reach the section without a DOM to switch the status chip.
///
/// The row is laid out like a finding row - glyph cell first, so the title
/// takes the wide column - but it is not itself interactive: only Un-ignore is.
export function IgnoredOrphans({
  entries,
  onSetIgnored,
}: {
  entries: IgnoredFinding[];
  onSetIgnored: (target: IgnoredFinding, ignored: boolean) => void;
}) {
  if (entries.length === 0) return null;
  return (
    <div>
      <div className="section-head">
        <h2 className="title">No longer in this scan</h2>
      </div>
      {entries.map((entry) => (
        <div className="finding" key={entry.id}>
          <span className="glyph" aria-hidden="true">
            ○
          </span>
          <span className="titlerow">
            <span className="title">{entry.title}</span>
          </span>
          <span className="path">{entry.file}</span>
          <button
            type="button"
            className="action"
            onClick={() => onSetIgnored(entry, false)}
          >
            Un-ignore
          </button>
        </div>
      ))}
    </div>
  );
}

export function FindingsView({
  snapshot,
  selection,
  onSelect,
  onNavigate,
  onOpenHistory,
  onSetIgnored,
}: ViewProps) {
  const [filter, setFilter] = useState(NO_FILTER);
  const container = useRef<HTMLDivElement>(null);
  // Every store entry with its finding, stale ones included: the Ignored view
  // is the only place an ignored row is listed, and the only place it can be
  // un-ignored.
  const rows = useMemo(() => ignoredRows(snapshot), [snapshot]);
  const filtered = useMemo(
    () =>
      filterFindings(
        filter.ignored
          ? rows.flatMap((row) => (row.finding ? [row.finding] : []))
          : snapshot.findings,
        filter,
      ),
    [snapshot.findings, rows, filter],
  );
  // A stale entry has no row to render, so the search reads what was saved.
  const orphans = useMemo(() => {
    const terms = filter.query
      .trim()
      .toLowerCase()
      .split(/\s+/)
      .filter(Boolean);
    return rows
      .filter((row) => !row.finding)
      .filter((row) => {
        if (terms.length === 0) return true;
        const haystack = `${row.entry.title} ${row.entry.file}`.toLowerCase();
        return terms.every((term) => haystack.includes(term));
      });
  }, [rows, filter.query]);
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

  // A store with only stale entries is not an empty page: that entry must stay
  // reachable so it can be un-ignored.
  if (snapshot.findings.length === 0 && rows.length === 0) {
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

  const list = (findings: typeof filtered) => (
    <FindingList
      findings={findings}
      agents={snapshot.agents}
      selection={selection}
      flat={active}
      showConcern={active}
      onSetIgnored={onSetIgnored}
      onSelect={(finding) => onSelect({ kind: "finding", id: finding.id })}
      onAction={(finding) => copyText(finding.remediation ?? finding.evidence.file)}
      onCompare={(finding) =>
        openComparedSkill(snapshot.skills, finding, onNavigate, () =>
          copyText(finding.evidence.file),
        )
      }
    />
  );

  return (
    <div className="canvas-inner" ref={container} onKeyDown={onKeyDown}>
      <div className="page-head">
        <h1 className="page-title">Findings</h1>
        <span className="micro meta">
          {snapshot.counters.findings} active · {snapshot.counters.ignored ?? 0} ignored
        </span>
        <button type="button" className="btn" onClick={onOpenHistory}>
          Recent edits
        </button>
      </div>
      <div className="section stack-4">
        <FilterBar filter={filter} onChange={setFilter} />
        <ActiveFilterLine
          filter={filter}
          shown={filter.ignored ? filtered.length + orphans.length : filtered.length}
          total={filter.ignored ? rows.length : snapshot.counters.findings}
          onClear={() => setFilter(NO_FILTER)}
        />
        {filter.ignored ? (
          <>
            {filtered.length ? list(filtered) : null}
            <IgnoredOrphans
              entries={orphans.map((row) => row.entry)}
              onSetIgnored={onSetIgnored}
            />
            {filtered.length === 0 && orphans.length === 0 ? (
              <EmptyState title="Nothing is ignored">
                No finding is marked ignored, and the store holds no leftover entry.
              </EmptyState>
            ) : null}
          </>
        ) : filtered.length === 0 ? (
          !active && rows.length > 0 ? (
            <EmptyState
              title="No active findings"
              action={
                <button
                  type="button"
                  className="btn"
                  onClick={() => setFilter({ ...NO_FILTER, ignored: true })}
                >
                  View ignored
                </button>
              }
            >
              Every finding is ignored right now. They keep their severity and stay under
              Ignored.
            </EmptyState>
          ) : (
            <EmptyState
              title="No findings match"
              action={
                <button type="button" className="btn" onClick={() => setFilter(NO_FILTER)}>
                  Clear filters
                </button>
              }
            >
              Nothing matches the active filter. All {snapshot.counters.findings} active
              findings are still counted in the rail and the page head.
            </EmptyState>
          )
        ) : (
          list(filtered)
        )}
      </div>
    </div>
  );
}
