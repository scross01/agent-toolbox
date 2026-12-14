import { useEffect, useRef, type CSSProperties } from "react";
import { moveIndex } from "./navigation";
import type {
  Agent,
  IgnoredFinding,
  McpServer,
  ModelProvider,
  Selection,
  Snapshot,
  View,
} from "./types";

/// One sort order for every inventory table: unknown (`null`/`undefined`) after
/// every known value in either direction, strings locale-compare, numbers
/// subtract. A dash is not a small number.
export function compareRows<T>(
  a: T,
  b: T,
  value: (row: T) => string | number | null | undefined,
  dir: 1 | -1,
  tie?: (a: T, b: T) => number,
): number {
  const av = value(a);
  const bv = value(b);
  const aUnknown = av === undefined || av === null;
  const bUnknown = bv === undefined || bv === null;
  if (aUnknown && bUnknown) return tie ? tie(a, b) : 0;
  if (aUnknown) return 1;
  if (bUnknown) return -1;
  if (typeof av === "number" && typeof bv === "number") return (av - bv) * dir;
  return String(av).localeCompare(String(bv)) * dir;
}

/// One column header: the sortable label, its arrow (hidden from the accessible
/// name, because `aria-sort` already carries it) and the button that is the only
/// hit target.
export function SortHeader({
  label,
  active,
  dir,
  numeric,
  onClick,
}: {
  label: string;
  active: boolean;
  dir: 1 | -1;
  numeric?: boolean;
  onClick: () => void;
}) {
  return (
    <th
      scope="col"
      className={numeric ? "num" : undefined}
      aria-sort={active ? (dir === 1 ? "ascending" : "descending") : "none"}
    >
      <button type="button" className="th-sort" onClick={onClick}>
        {label}
        {active ? <span aria-hidden="true">{dir === 1 ? " ↑" : " ↓"}</span> : null}
      </button>
    </th>
  );
}

/// The key a provider row is selected by. The core computes it with the group
/// (`endpoint`, or `builtin:<slug>`); the interface only reads it.
export function providerKey(provider: ModelProvider): string {
  return provider.key;
}

/// One agent's display name, or its id when no row carries it. Every surface
/// that lists an agent by id reads the name through here.
export function agentName(agents: Agent[], id: string): string {
  return agents.find((agent) => agent.id === id)?.name ?? id;
}

/// `j` and `k` move the selection one row, from anywhere on the page except a
/// field or the inspector. The selected row already carries the reveal ref, so
/// the table scrolls it into sight without a second call here.
export function useRowKeys(
  count: number,
  selected: number,
  onSelect: (index: number) => void,
) {
  // The listener is attached once; these keep it reading the current table.
  const latest = useRef({ count, selected, onSelect });
  latest.current = { count, selected, onSelect };
  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (event.metaKey || event.ctrlKey || event.altKey) return;
      if (event.key !== "j" && event.key !== "k") return;
      const target = event.target;
      if (target instanceof HTMLElement && target.closest(
        "input, textarea, select, [contenteditable='true'], .inspector",
      )) {
        return;
      }
      const current = latest.current;
      const next = moveIndex(current.selected, event.key === "j" ? 1 : -1, current.count);
      if (next < 0 || next === current.selected) return;
      event.preventDefault();
      current.onSelect(next);
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);
}

export interface ViewProps {
  snapshot: Snapshot;
  selection: Selection;
  onSelect: (selection: Selection) => void;
  onToggleServer: (server: McpServer, enabled: boolean) => void;
  onRescan: () => void;
  /// Open a destination, optionally selecting a row there. Both changes are one
  /// history block.
  onNavigate: (view: View, selection?: Selection) => void;
  /// Open the journal sheet: what this app changed and can still undo.
  onOpenHistory: () => void;
  /// Mark one finding ignored or restore it. The core persists it; the app
  /// rescans so every surface reads the same answer.
  onSetIgnored: (target: IgnoredFinding, ignored: boolean) => void;
}

/// The search field both inventory tables carry; one object so the two cannot
/// drift in height or frame.
const FILTER_INPUT_STYLE: CSSProperties = {
  height: 28,
  padding: "0 8px",
  background: "var(--panel-inset)",
  border: "1px solid var(--rule)",
  borderRadius: 3,
  color: "var(--ink)",
  fontFamily: "var(--ui)",
  fontSize: "var(--font-small)",
  // Its own full-width line under the chips: the canvas is narrow, and a field
  // that jumps between one line and two reads as misplaced.
  width: "100%",
};

/// The chip row and its search field. The chips differ per view (two groups on
/// Agents, one on Skills), so they arrive as children; the frame and the field
/// are written once.
export function FilterChips({
  children,
  query,
  onQuery,
  label,
  placeholder,
}: {
  children: React.ReactNode;
  query: string;
  onQuery: (value: string) => void;
  label: string;
  placeholder: string;
}) {
  return (
    <div className="chips">
      {children}
      <input
        value={query}
        onChange={(event) => onQuery(event.target.value)}
        placeholder={placeholder}
        aria-label={label}
        style={FILTER_INPUT_STYLE}
      />
    </div>
  );
}

/// The narrowed-view line. Rail counts and findings come from the whole
/// snapshot, so this sentence is written once and cannot drift between views.
export function FilterBar({
  children,
  shown,
  total,
}: {
  children: React.ReactNode;
  shown: number;
  total: number;
}) {
  return (
    <div className="filterbar">
      {children}
      <span className="dim">
        · {shown} shown of {total}. Rail counts and findings are unfiltered.
      </span>
    </div>
  );
}
