import type { CSSProperties } from "react";
import type { McpServer, Selection, Snapshot } from "./types";

export interface ViewProps {
  snapshot: Snapshot;
  selection: Selection;
  onSelect: (selection: Selection) => void;
  onToggleServer: (server: McpServer, enabled: boolean) => void;
  onRescan: () => void;
  onNavigate: (view: "overview" | "agents" | "mcp" | "skills" | "usage" | "findings") => void;
}

/// The search field both inventory tables carry; one object so the two cannot
/// drift in height or frame.
const FILTER_INPUT_STYLE: CSSProperties = {
  height: 24,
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
  outline: "none",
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
