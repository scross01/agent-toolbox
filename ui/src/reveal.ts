/// Bring a selected row into sight, and only when it sits outside the viewport:
/// `block: "nearest"` leaves a visible row where it is, so the page never moves
/// under a reader who can already see the target.
///
/// One module-level function, so its identity never changes: React attaches it
/// when the selected row mounts and calls it again only if that row remounts.
/// Views pass it as the ref of the selected row alone.
export function reveal(node: HTMLElement | null) {
  node?.scrollIntoView({ block: "nearest" });
}
