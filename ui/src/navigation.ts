import type { View } from "./types";

/// The view to show, and the one Escape returns to. Both move together, so the
/// two cannot disagree about what "back" means.
export interface ViewStep {
  view: View;
  returnView: View | null;
}

/// A name clicked in the panel: a new view records the one it left, so Escape
/// can return one level. A click that stays in the same view keeps the earlier
/// return point, so a second name in the same table does not lose it.
export function followView(current: View, next: View, returnView: View | null): ViewStep {
  return next === current ? { view: current, returnView } : { view: next, returnView: current };
}

/// A rail, palette or in-view jump is a fresh destination, not a place to come
/// back to: the return point is cleared.
export function jumpTo(next: View): ViewStep {
  return { view: next, returnView: null };
}

/// What Escape acts on, nearest surface first: the palette, the diff sheet, then
/// the view a name click left. `null` means there is nothing to close.
export type EscapeTarget =
  | { kind: "palette" }
  | { kind: "plan" }
  | { kind: "return"; view: View };

export function escapeAction(
  paletteOpen: boolean,
  planOpen: boolean,
  returnView: View | null,
): EscapeTarget | null {
  if (paletteOpen) return { kind: "palette" };
  if (planOpen) return { kind: "plan" };
  if (returnView) return { kind: "return", view: returnView };
  return null;
}

/// The row `j` or `k` moves to, clamped to the table. `-1` means nothing is
/// selected yet: `j` starts at the first row, `k` at the last.
export function moveIndex(current: number, delta: number, count: number): number {
  if (count <= 0) return -1;
  const start = current < 0 ? (delta > 0 ? -1 : count) : current;
  return Math.min(count - 1, Math.max(0, start + delta));
}
