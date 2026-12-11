import type { Selection, Snapshot } from "./types";
import { providerKey } from "./view-shared";

/// The selection after a new snapshot, or null when what it named is gone.
/// A finding is selected by array index, which a rescan renumbers, so it is
/// always dropped rather than re-pointed at a different finding.
export function reconcileSelection(selection: Selection, snapshot: Snapshot): Selection {
  if (!selection) return null;
  switch (selection.kind) {
    case "finding":
      return null;
    case "agent":
      return snapshot.agents.some((a) => a.id === selection.id) ? selection : null;
    case "server":
      return snapshot.mcp.some(
        (s) =>
          s.name === selection.name &&
          s.agent === selection.agent &&
          s.source.file === selection.file,
      )
        ? selection
        : null;
    case "server_overview":
      return snapshot.mcp.some((s) => s.name === selection.name) ? selection : null;
    case "skill":
      return snapshot.skills.some((s) => s.name === selection.name) ? selection : null;
    case "provider":
      return snapshot.providers?.some((p) => providerKey(p) === selection.key)
        ? selection
        : null;
  }
}
