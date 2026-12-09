import { useMemo } from "react";
import { AgentMark } from "./agent-mark";
import { shortPath } from "./format";
import type { Agent, Skill, SkillCopy } from "./types";

const SYMLINK_KINDS = {
  hub: { tone: "installed", note: "Resolves into the shared ~/.agents skills directory." },
  config: { tone: "", note: "Resolves inside the agent's own configuration." },
  outside: {
    tone: "outside",
    note: "Resolves outside the agent's configuration — another app's data or a checkout.",
  },
} as const;

/// How a skill copy reaches its files. The core decides where the content sits
/// (`place`), so the CLI, the desktop app and this interface read one answer;
/// this only picks the word and tint. A real directory is a "File": teal in the
/// shared hub, grey in the agent's own config. A symlink is tinted by where it
/// points, per `SYMLINK_KINDS`; a link that cannot resolve is still a copy, and
/// says so in red.
export function copyKind(copy: SkillCopy) {
  if (copy.broken) {
    return {
      word: "Symlink",
      tone: "broken",
      note: "The link target does not exist.",
    };
  }
  if (copy.is_symlink) {
    return { word: "Symlink", ...SYMLINK_KINDS[copy.place] };
  }
  return copy.place === "hub"
    ? { word: "File", tone: "installed", note: "A real directory inside the shared ~/.agents hub." }
    : { word: "File", tone: "", note: "A real directory in the agent's own config, not a link." };
}

/// Skill designations, problems first, so a narrow column leads with what needs
/// attention and the healthy states fall to the bottom.
const SKILL_STATE_ORDER = ["drift", "duplicate", "shared", "single"];

/// Skills as one flat list, problems first. Each row carries its own state word,
/// so a drift or duplicate is labelled where it is rather than under a group
/// heading, and the copy label is short enough ("File", "Symlink") for both
/// stamps to sit on the line.
export function SkillList({
  entries,
  agentId,
  appName,
}: {
  entries: Skill[];
  agentId: string;
  appName: string;
}) {
  const rows = useMemo(() => {
    const rank = (state: string) => {
      const i = SKILL_STATE_ORDER.indexOf(state);
      return i === -1 ? SKILL_STATE_ORDER.length : i;
    };
    return [...entries].sort(
      (a, b) => rank(a.state) - rank(b.state) || a.name.localeCompare(b.name),
    );
  }, [entries]);

  return (
    <>
      {rows.map((entry) => {
        // One rule with the reach strip: owned, then shared, then borrowed.
        const copy = reachFor(entry.copies ?? [], agentId)?.copy;
        const kind = copy ? copyKind(copy) : null;
        // The app can switch a skill off without removing it: the copy stays on
        // disk, so the row says so rather than letting the list imply it loads.
        const off = (entry.disabled_in ?? []).includes(agentId);
        const flag =
          entry.state === "drift"
            ? { word: "Drift", glyph: "⚠" }
            : entry.state === "duplicate"
              ? { word: "Duplicate", glyph: "◐" }
              : null;
        return (
          <span className="inspectrow" key={entry.name}>
            <span className="inspecttop">
              <span className="listname">{entry.name}</span>
              {flag ? (
                <span className="stamp attention">
                  <span className="glyph" aria-hidden="true">
                    {flag.glyph}
                  </span>
                  {flag.word}
                </span>
              ) : null}
              {kind ? (
                <span className={`stamp ${kind.tone}`} title={`${kind.note} ${copy?.real_path}`}>
                  {kind.word}
                </span>
              ) : (
                <span className="stamp">link</span>
              )}
              {off ? (
                <span
                  className="stamp off"
                  title={`switched off in ${appName}; the copy stays installed`}
                  aria-label={`switched off in ${appName}`}
                >
                  off
                </span>
              ) : null}
              <NameMismatch skill={entry} />
            </span>
            {copy ? (
              <span className="inspectpath" title={copy.dir}>
                {shortPath(copy.dir, "dir")}
              </span>
            ) : null}
          </span>
        );
      })}
    </>
  );
}

/// A skill whose frontmatter name and directory disagree. The spec forbids it,
/// but clients load the skill and warn, so this is a muted marker beside the
/// name rather than a lamp that overrides the state.
export function NameMismatch({ skill }: { skill: Skill }) {
  const copy = (skill.copies ?? []).find((entry) => entry.mismatch);
  if (!copy) return null;
  return (
    <span className="mismatch" title={copy.problem}>
      name ≠ dir
    </span>
  );
}

/// How one agent reaches a skill: through the global shared directory, through
/// another vendor's directory it also reads, or through its own entry as a
/// symlink or a real copy. An owned entry is the agent's own statement, so it
/// wins over a copy the agent merely reads.
type ReachKind = "global" | "inherited" | "symlink" | "copy";

const REACH_WORD: Record<ReachKind, string> = {
  global: "global shared directory",
  inherited: "read from another agent's directory",
  symlink: "local symlink",
  copy: "local copy",
};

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
  for (const copy of copies ?? []) {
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

/// The shared hub as one mark: the count, with the group named in its tooltip.
/// Wider than a single agent mark, and no wider for thirty agents than for
/// three, so the strip stops growing with the hub.
function ReachCapsule({
  copy,
  agents,
  allAgents,
  switchedOff,
}: {
  copy: SkillCopy;
  agents: string[];
  allAgents: Agent[];
  switchedOff: number;
}) {
  const names = agents.map((id) => allAgents.find((a) => a.id === id)?.name ?? id);
  const note = copy.broken
    ? " · broken link"
    : !copy.valid
      ? " · invalid copy"
      : copy.mismatch
        ? " · name ≠ dir"
        : "";
  const offNote = switchedOff ? ` · ${switchedOff} switched off in the app` : "";
  // The names are the answer the count would otherwise hide; wrap them so the
  // tooltip stays a few lines instead of one long ribbon.
  const lanes: string[] = [];
  for (let i = 0; i < names.length; i += 6) {
    lanes.push(names.slice(i, i + 6).join(", "));
  }
  return (
    <span
      className="init group"
      role="img"
      aria-label={`${agents.length} agents reach this through the shared directory`}
      title={[
        `${agents.length} agents · ${REACH_WORD.global} · ${copy.dir}${note}${offNote}`,
        ...lanes,
      ].join("\n")}
    >
      +{agents.length}
    </span>
  );
}

export function Reach({ skill, allAgents }: { skill: Skill; allAgents: Agent[] }) {
  const copies = skill.copies ?? [];
  const ids = Array.from(new Set(copies.flatMap((copy) => copy.agents)));
  const off = skill.disabled_in ?? [];
  // The ~/.agents hub is read by most agents, so its agents are one capsule with
  // a count rather than a wall of brand marks: the strip stays a provenance
  // line. An agent an app switched off is not part of the group — it is drawn on
  // its own, muted, because the capsule means "loads this skill".
  const hub = copies.find((copy) => !copy.owners.length && copy.place === "hub");
  const hubIds = hub ? ids.filter((id) => reachFor(copies, id)?.copy === hub) : [];
  const grouped = hubIds.filter((id) => !off.includes(id));
  const capsule = hub && grouped.length > 1 ? { copy: hub, agents: grouped } : null;
  const inCapsule = new Set(capsule?.agents ?? []);
  const nameOf = (id: string) => allAgents.find((a) => a.id === id)?.name ?? id;
  // Marks read in agent-name order, and the group comes last: the capsule is the
  // remainder of the strip, not the first agent in it.
  const marks = ids
    .filter((id) => !inCapsule.has(id))
    .sort(
      (a, b) =>
        nameOf(a).localeCompare(nameOf(b), undefined, { sensitivity: "base" }) ||
        a.localeCompare(b),
    );

  return (
    <span className="reach" aria-label={`Visible to ${ids.length} agents`}>
      {marks.map((id) => {
        const agent = allAgents.find((a) => a.id === id);
        const reach = reachFor(copies, id);
        if (!reach) return null;
        const { copy, kind } = reach;
        // The setting lives in the app's own file, so the mark for that agent
        // greys out; the row keeps its state and the copy is still counted.
        const switchedOff = off.includes(id);
        const note = copy.broken
          ? " · broken link"
          : !copy.valid
            ? " · invalid copy"
            : copy.mismatch
              ? " · name ≠ dir"
              : "";
        const name = agent?.name ?? id;
        return (
          <span
            className={`init ${kind}${switchedOff ? " off" : ""}`}
            key={id}
            title={`${name} · ${REACH_WORD[kind]} · ${copy.dir}${note}${
              switchedOff ? " · switched off in the app" : ""
            }`}
            aria-label={switchedOff ? `${name}: switched off in the app` : undefined}
          >
            <AgentMark id={id} size={11} />
          </span>
        );
      })}
      {capsule ? (
        <ReachCapsule
          copy={capsule.copy}
          agents={capsule.agents}
          allAgents={allAgents}
          switchedOff={hubIds.length - grouped.length}
        />
      ) : null}
    </span>
  );
}
