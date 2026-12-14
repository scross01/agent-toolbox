import type { SkillCopy } from "./types";

const SYMLINK_KINDS = {
  hub: { note: "Resolves into the shared ~/.agents skills directory." },
  config: { note: "Resolves inside the agent's own configuration." },
  outside: {
    note: "Resolves outside the agent's configuration — another app's data or a checkout.",
  },
} as const;
/// How a skill copy reaches its files. The core decides where the content sits
/// (`place`), so the CLI, the desktop app and this interface read one answer;
/// this only picks the mark. A real directory is a "File", drawn as a page; a
/// symlink is drawn as a link, and the note says where it points, per
/// `SYMLINK_KINDS`. Both marks take the same quiet ink, as the skills panel
/// draws them; a link that cannot resolve is still a copy.
///
/// The word stays in the result: the row draws the mark, and the word is what a
/// tooltip and a screen reader say.
export function copyKind(copy: SkillCopy) {
  if (copy.broken) {
    return {
      word: "Symlink",
      mark: "link",
      note: "The link target does not exist.",
    } as const;
  }
  if (copy.is_symlink) {
    return { word: "Symlink", mark: "link", ...SYMLINK_KINDS[copy.place] } as const;
  }
  return copy.place === "hub"
    ? ({
        word: "File",
        mark: "file",
        note: "A real directory inside the shared ~/.agents hub.",
      } as const)
    : ({
        word: "File",
        mark: "file",
        note: "A real directory in the agent's own config, not a link.",
      } as const);
}
/// What a copy's own row action does: unlink a symlink, delete a real directory
/// and every link to it. One rule for the verb, the hint and the refusal, so an
/// agent's own skill list and the skills panel cannot describe it two ways.
export function copyRemoval(copy: SkillCopy) {
  if (copy.is_symlink || copy.broken) {
    return {
      run: "unlink" as const,
      hint: copy.removable
        ? `Unlink ${copy.dir}; the file stays`
        : "Cannot remove this link here: it sits outside the agent's config or the shared hub.",
    };
  }
  return {
    run: "delete" as const,
    hint: copy.removable
      ? `Delete ${copy.dir} and every symlink that points at it`
      : "Cannot remove this file here: it sits outside the agent's config or the shared hub.",
  };
}
/// Agent ids in agent-name order, not registry-id order: the panel lists
/// people the way the app labels them. Ties fall back to the id so the order
/// never changes between scans.
export function sortedAgents(ids: string[], nameOf: (id: string) => string): string[] {
  return Array.from(new Set(ids)).sort(
    (a, b) =>
      nameOf(a).localeCompare(nameOf(b), undefined, { sensitivity: "base" }) ||
      a.localeCompare(b),
  );
}
/// One skill file and the places that point at it. Copies are grouped by the
/// file they resolve to, so a shared ~/.agents directory and the symlinks that
/// reach it are one block instead of several equal rows. A broken link has no
/// file, so it groups by its own path and reads as missing.
export interface CopyGroup {
  file: string;
  common: boolean;
  broken: boolean;
  /// A real directory that sits at the file itself.
  inPlace: SkillCopy[];
  /// Symlinks and copies elsewhere that lead to the file.
  elsewhere: SkillCopy[];
  copies: SkillCopy[];
}

/// Hub first, then a copy in an agent's own directory, then a broken link:
/// the shared file is the one most agents read, so it leads.
function copyRank(copy: SkillCopy): number {
  if (copy.place === "hub") return 0;
  return copy.broken ? 2 : 1;
}

export function groupCopies(
  copies: SkillCopy[],
  nameOf: (id: string) => string,
): CopyGroup[] {
  const sets = new Map<string, SkillCopy[]>();
  for (const copy of copies) {
    const key = copy.broken ? `broken:${copy.dir}` : copy.real_path;
    sets.set(key, [...(sets.get(key) ?? []), copy]);
  }
  const label = (copy: SkillCopy) =>
    sortedAgents(copy.agents, nameOf)
      .map(nameOf)
      .join(", ");
  const groupRank = (list: SkillCopy[]) =>
    list.some((copy) => copy.place === "hub") ? 0 : list.every((copy) => copy.broken) ? 2 : 1;

  return Array.from(sets.values())
    .map((list) => {
      const sorted = [...list].sort(
        (a, b) =>
          copyRank(a) - copyRank(b) ||
          label(a).localeCompare(label(b), undefined, { sensitivity: "base" }) ||
          a.dir.localeCompare(b.dir),
      );
      const first = sorted[0];
      return {
        file: first.broken ? first.real_path || first.dir : first.real_path,
        common: sorted.some((copy) => copy.place === "hub"),
        broken: sorted.every((copy) => copy.broken),
        // A real directory is the file itself; everything else is a pointer to
        // it. The two are compared by kind, not by path text: a canonical path
        // and the one the user writes can differ (`/tmp` and `/private/tmp`).
        inPlace: sorted.filter((copy) => !copy.broken && !copy.is_symlink),
        elsewhere: sorted.filter((copy) => copy.broken || copy.is_symlink),
        copies: sorted,
      };
    })
    .sort(
      (a, b) =>
        groupRank(a.copies) - groupRank(b.copies) ||
        a.file.localeCompare(b.file, undefined, { sensitivity: "base" }),
    );
}
/// The agents that reach one file through this copy and through another copy
/// in its group: an agent that reads the shared hub in place and also has a
/// symlink to the same file loads the skill twice through one file, so the
/// symlink adds nothing. Not an error — the same file, loaded once, is the
/// healthy shape — so the panel marks it rather than flagging it.
export function redundantAgents(
  copies: SkillCopy[],
  copy: SkillCopy,
  nameOf: (id: string) => string,
): string[] {
  const viaOthers = new Set(
    copies.filter((entry) => entry !== copy).flatMap((entry) => entry.agents),
  );
  return sortedAgents(
    copy.agents.filter((id) => viaOthers.has(id)),
    nameOf,
  );
}
/// How one agent reaches a skill: through the global shared directory, through
/// another vendor's directory it also reads, or through its own entry as a
/// symlink or a real copy. An owned entry is the agent's own statement, so it
/// wins over a copy the agent merely reads.
export type ReachKind = "global" | "inherited" | "symlink" | "copy";


/// The one copy an agent is said to reach a skill through, used by both the
/// agent panel's "Also reads" rows and the reach strip so the two cannot name
/// different files for the same agent. An owned entry wins; then a shared
/// directory the agent reads, preferring the ~/.agents hub; and only then a
/// directory that belongs to another vendor.
export function reachFor(
  copies: SkillCopy[],
  agentId: string,
): { copy: SkillCopy; kind: ReachKind } | undefined {
  const rank = (copy: SkillCopy) =>
    copy.owners.includes(agentId) ? 2 : copy.owners.length ? 0 : 1;
  let best: { copy: SkillCopy; kind: ReachKind } | undefined;
  let bestRank = -1;
  for (const copy of copies) {
    if (!copy.agents.includes(agentId) || rank(copy) <= bestRank) continue;
    bestRank = rank(copy);
    best = {
      copy,
      kind: copy.owners.includes(agentId)
        ? copy.is_symlink
          ? "symlink"
          : "copy"
        : copy.owners.length
          ? "inherited"
          : "global",
    };
  }
  return best;
}
