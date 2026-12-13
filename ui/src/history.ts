import type { Selection, View } from "./types";

/// Everything one back/forward step restores: both panels and the Escape
/// return point, so a step is never half-applied.
export interface NavState {
  view: View;
  selection: Selection;
  returnView: View | null;
  inspectorOpen: boolean;
}

export const INITIAL_NAV: NavState = {
  view: "overview",
  selection: null,
  returnView: null,
  inspectorOpen: true,
};

/// `past` is oldest first, `future` nearest first; `present` is in neither.
export interface NavHistory {
  past: NavState[];
  present: NavState;
  future: NavState[];
}

export const HISTORY_CAP = 50;

export function initialHistory(present: NavState): NavHistory {
  return { past: [], present, future: [] };
}

/// A comparison key for a selection. A positional JSON array, not an object:
/// arrays have a fixed order, and JSON escapes each component, so a `:` or a
/// quote inside a path cannot make two different selections compare equal.
export function selectionKey(selection: Selection): string {
  if (!selection) return "[]";
  switch (selection.kind) {
    case "agent":
      return JSON.stringify(["agent", selection.id]);
    case "server":
      return JSON.stringify(["server", selection.agent, selection.name, selection.file]);
    case "server_overview":
      return JSON.stringify(["server_overview", selection.name]);
    case "skill":
      return JSON.stringify(["skill", selection.name]);
    case "finding":
      return JSON.stringify(["finding", selection.id]);
    case "provider":
      return JSON.stringify(["provider", selection.key]);
  }
}

export function sameNav(a: NavState, b: NavState): boolean {
  return (
    a.view === b.view &&
    a.returnView === b.returnView &&
    a.inspectorOpen === b.inspectorOpen &&
    selectionKey(a.selection) === selectionKey(b.selection)
  );
}

/// Push `next` unless it equals the present (a repeated click is one entry).
/// A new navigation clears the forward stack, as a browser does.
export function record(
  history: NavHistory,
  next: NavState,
  cap: number = HISTORY_CAP,
): NavHistory {
  if (sameNav(history.present, next)) return history;
  const past = [...history.past, history.present];
  return {
    past: past.length > cap ? past.slice(past.length - cap) : past,
    present: next,
    future: [],
  };
}

/// Move one entry. Returns the SAME object when there is nowhere to go, so a
/// caller can test `moved === current`.
export function back(history: NavHistory): NavHistory {
  const previous = history.past[history.past.length - 1];
  if (!previous) return history;
  return {
    past: history.past.slice(0, -1),
    present: previous,
    future: [history.present, ...history.future],
  };
}

export function forward(history: NavHistory): NavHistory {
  const [next, ...rest] = history.future;
  if (!next) return history;
  return { past: [...history.past, history.present], present: next, future: rest };
}

/// Update the present without an entry: a rescan reconciles a selection, it
/// is not a navigation.
export function replacePresent(history: NavHistory, next: NavState): NavHistory {
  return sameNav(history.present, next) ? history : { ...history, present: next };
}

export function canGoBack(history: NavHistory): boolean {
  return history.past.length > 0;
}

export function canGoForward(history: NavHistory): boolean {
  return history.future.length > 0;
}
