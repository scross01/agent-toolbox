import { memo, useMemo } from "react";
import { AgentMark, BuiltInAgentMark, DualAgentMark } from "./agent-mark";
import { parentDir, shortPath } from "./format";
import { agentName } from "./view-shared";
import { FileIcon, LinkIcon, TrashIcon, UnlinkIcon } from "./icons";
import { Lamp } from "./lamps";
import { CopyPath, Dash } from "./mono";
import { copyKind, copyRemoval, reachFor } from "./skill-data";
import type { ReachKind } from "./skill-data";
import type { Agent, BuiltInSkill, InstallCheck, Skill, SkillCopy } from "./types";

const REACH_WORD: Record<ReachKind, string> = {
  global: "global shared directory",
  inherited: "read from another agent's directory",
  symlink: "local symlink",
  copy: "local copy",
};


/// One icon button for that action. A copy that cannot be removed keeps its
/// button focusable and reports the reason, rather than a disabled control whose
/// title no keyboard user can reach.
function RowAction({
  copy,
  onDelete,
  onUnlink,
}: {
  copy: SkillCopy;
  onDelete: (path: string) => void;
  onUnlink: (path: string) => void;
}) {
  const action = copyRemoval(copy);
  return (
    <button
      className={`copybtn ${action.run === "delete" ? "danger" : ""}`}
      aria-disabled={!copy.removable}
      title={action.hint}
      aria-label={action.hint}
      onClick={() => {
        if (!copy.removable) return;
        if (action.run === "delete") onDelete(copy.dir);
        else onUnlink(copy.dir);
      }}
    >
      {action.run === "delete" ? <TrashIcon /> : <UnlinkIcon />}
    </button>
  );
}

/// Skill designations, problems first, so a narrow column leads with what needs
/// attention and the healthy states fall to the bottom.
const SKILL_STATE_ORDER = ["drift", "duplicate", "shared", "single"];

/// Skills as one flat list, problems first. Each row carries its own state word,
/// so a drift or duplicate is labelled where it is rather than under a group
/// heading, and the copy kind is one mark before the name so both fit on the
/// line.
/// The state column of a skill a vendor ships. It has none of the four
/// installed states, so the lamp says what it is; the Skills table and the
/// agent panel both draw it here, so one fact never wears two faces.
///
/// A vendor's own settings switching the skill off does not change this: the
/// skill still ships, and the mark beside it is the one that mutes.
export function BuiltInLamp() {
  return (
    <Lamp tone="builtin" glyph="◇">
      Built in
    </Lamp>
  );
}

/// The copies column: how many installed copies exist, or an em dash for a
/// skill the agent ships. It has no copy to count, and `0` would claim one.
export function CopyCount({ skill }: { skill?: Skill }) {
  return skill ? (
    <>{skill.copies.length}</>
  ) : (
    <span title="Shipped inside the agent; there is no installed copy to count.">
      <Dash />
    </span>
  );
}

export function SkillList({
  entries,
  agentId,
  appName,
  onDelete,
  onUnlink,
  onOpen,
}: {
  entries: Skill[];
  agentId: string;
  appName: string;
  /// A click on the name opens that skill's own panel, so a reader can move
  /// from an agent to what it loads without using the rail.
  onOpen: (name: string) => void;
  /// Offered only where the agent owns the copy, so a row the agent merely
  /// reads carries no action.
  onDelete?: (path: string) => void;
  onUnlink?: (path: string) => void;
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

  // The path under a row was the copy's parent directory, repeated for every
  // skill in that directory. Group by it, and keep the copy control on the
  // skill line so it copies that skill's own directory.
  const { loose, groups } = useMemo(() => {
    const by = new Map<string, Skill[]>();
    const loose: Skill[] = [];
    for (const entry of rows) {
      const copy = reachFor(entry.copies, agentId)?.copy;
      if (!copy) {
        loose.push(entry);
        continue;
      }
      const parent = parentDir(copy.dir);
      const list = by.get(parent) ?? [];
      list.push(entry);
      by.set(parent, list);
    }
    return {
      loose,
      groups: [...by.entries()].sort(([a], [b]) => a.localeCompare(b)),
    };
  }, [rows, agentId]);

  const row = (entry: Skill) => {
    // One rule with the reach strip: owned, then shared, then borrowed.
    const copy = reachFor(entry.copies, agentId)?.copy;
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
          {/* The copy's kind leads the row, as one mark in one quiet ink:
              the shape says file or link, and the tooltip keeps the word
              and the place the stamp used to show. */}
          <span
            className="copymark"
            role="img"
            aria-label={kind ? kind.word : "Copy kind unknown"}
            title={
              kind
                ? copy?.real_path
                  ? `${kind.note} ${copy.real_path}`
                  : kind.note
                : "No copy of this skill sits on disk."
            }
          >
            {kind?.mark === "file" ? <FileIcon /> : <LinkIcon />}
          </span>
          <button
            type="button"
            className="listname"
            title={`View ${entry.name}`}
            onClick={() => onOpen(entry.name)}
          >
            {entry.name}
          </button>
          {flag ? (
            <span className="stamp attention">
              <span className="glyph" aria-hidden="true">
                {flag.glyph}
              </span>
              {flag.word}
            </span>
          ) : null}
          {copy?.broken ? (
            <span className="stamp broken" title={copy.problem ?? "The link target does not exist."}>
              broken link
            </span>
          ) : null}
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
          {/* These rows list what an agent loads, so they mark a skill that
              changed and stay quiet about one that is merely unchecked:
              the skill's own panel carries that verdict. */}
          {entry.install_check !== "unverified" ? <InstallMark skill={entry} /> : null}
          {copy ? <CopyPath text={copy.dir} label="copy path" /> : null}
          {/* The row's own action: unlink a symlink, delete a real
              directory. The same plans the skills panel runs, so the diff
              sheet, the backup and the undo are the same. */}
          {copy && onDelete && onUnlink ? (
            <RowAction copy={copy} onDelete={onDelete} onUnlink={onUnlink} />
          ) : null}
        </span>
      </span>
    );
  };

  return (
    <>
      {loose.map(row)}
      {groups.map(([parent, entries]) => (
        <div className="extgroup" key={parent}>
          <span className="inspectpath extgroup-title" title={parent}>
            {shortPath(parent, "file")}
          </span>
          {entries.map(row)}
        </div>
      ))}
    </>
  );
}


/// A skill whose frontmatter name and directory disagree. The spec forbids it,
/// but clients load the skill and warn, so this is a muted marker beside the
/// name rather than a lamp that overrides the state.
export function NameMismatch({ skill }: { skill: Skill }) {
  const copy = skill.copies.find((entry) => entry.mismatch);
  if (!copy) return null;
  return (
    <span className="mismatch" title={copy.problem}>
      name ≠ dir
    </span>
  );
}

/// The files changed after install: the folder no longer matches the hash the
/// installer wrote. A muted attention stamp, like the name mismatch: the skill
/// still loads, but it is not what was installed.
export function InstallMark({ skill }: { skill: Skill }) {
  return <InstallCheckMark check={skill.install_check} />;
}

/// The record's verdict, wherever the record is shown: the skills view, the
/// panel and the SKILL.md sheet. `changed` is an amber stamp; `unverified` is a
/// muted marker, like `NAME ≠ DIR`, because the files are not known to be wrong
/// — only unchecked. Neither is ever drawn when there is no record.
export function InstallCheckMark({ check }: { check?: InstallCheck }) {
  if (check === "changed") {
    return (
      <span
        className="stamp changed"
        title="The files changed after install: they no longer match the record."
      >
        changed
      </span>
    );
  }
  if (check === "unverified") {
    return (
      <span
        className="mismatch"
        title="The install record holds no hash this build can reproduce from the files on disk."
      >
        unverified
      </span>
    );
  }
  return null;
}


/// Hub agents the capsule's tooltip calls switched off: actually off, and
/// not drawn separately because they also ship the skill built-in.
export function capsuleSwitchedOff(
  hubIds: string[],
  off: string[],
  shipped: ReadonlyMap<string, unknown>,
): number {
  return hubIds.filter((id) => off.includes(id) && !shipped.has(id)).length;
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
  const names = agents.map((id) => agentName(allAgents, id));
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

function ReachInner({
  skill,
  allAgents,
  builtIns = [],
}: {
  /// The installed row. Absent on a row that only names a skill a vendor ships:
  /// there are no copies, so there is no reach to strip.
  skill?: Skill;
  allAgents: Agent[];
  /// The agents whose installation ships this skill. One agent can appear in
  /// both this list and the copies, which is the dual mark.
  builtIns?: BuiltInSkill[];
}) {
  const copies = skill?.copies ?? [];
  const installed = useMemo(
    () => new Set(allAgents.filter((agent) => agent.state === "installed").map((agent) => agent.id)),
    [allAgents],
  );
  // The shared hub is read by every reader in the registry, whether or not that
  // agent is installed on this machine. Its reach marks count only the agents
  // that are installed, so the row does not credit an absent reader.
  const scopedCopies = useMemo(
    () =>
      copies.map((copy) =>
        !copy.owners.length && copy.place === "hub"
          ? { ...copy, agents: copy.agents.filter((id) => installed.has(id)) }
          : copy,
      ),
    [copies, installed],
  );
  const shipped = useMemo(
    () => new Map(builtIns.map((built) => [built.agent, built] as const)),
    [builtIns],
  );
  // The reach of every agent is the same for every mark, so it is computed once
  // per copy list rather than once per mark per row. An agent that only ships
  // the skill reaches no copy, so the ids are the union of the two.
  const { ids, reach } = useMemo(() => {
    const next = Array.from(
      new Set([...scopedCopies.flatMap((copy) => copy.agents), ...shipped.keys()]),
    );
    return {
      ids: next,
      reach: new Map(next.map((id) => [id, reachFor(scopedCopies, id)] as const)),
    };
  }, [scopedCopies, shipped]);
  // Marks name agents in a stable order; one lookup table serves the sort and
  // the labels.
  const agentById = useMemo(
    () => new Map(allAgents.map((agent) => [agent.id, agent.name])),
    [allAgents],
  );
  const off = skill?.disabled_in ?? [];
  // The ~/.agents hub is read by most agents, so its agents are one capsule with
  // a count rather than a wall of brand marks: the strip stays a provenance
  // line. An agent an app switched off is not part of the group — it is drawn on
  // its own, muted, because the capsule means "loads this skill".
  const hub = scopedCopies.find((copy) => !copy.owners.length && copy.place === "hub");
  const hubIds = hub ? ids.filter((id) => reach.get(id)?.copy === hub) : [];
  // An agent that also ships the skill built-in is drawn on its own: folding it
  // into the hub count would hide the second way it has the skill.
  const grouped = hubIds.filter((id) => !off.includes(id) && !shipped.has(id));
  const capsule = hub && grouped.length > 1 ? { copy: hub, agents: grouped } : null;
  const inCapsule = new Set(capsule?.agents ?? []);
  const nameOf = (id: string) => agentById.get(id) ?? id;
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
        const found = reach.get(id);
        const built = shipped.get(id);
        if (!found && !built) return null;
        const name = nameOf(id);
        // Shipped with the agent and nothing installed here: one mark in the
        // built-in tint, muted where the app's settings skip the skill.
        if (!found && built) {
          return (
            <span
              className="init builtin"
              key={id}
              title={`${name} · shipped with the agent · ${built.dir}${
                built.disabled ? " · switched off in the app" : ""
              }`}
              role="img"
              aria-label={`${name}: shipped with the agent${
                built.disabled ? " · switched off in the app" : ""
              }`}
            >
              <BuiltInAgentMark id={id} size={11} off={built.disabled} />
            </span>
          );
        }
        if (!found) return null;
        const { copy, kind } = found;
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
        // The agent also ships this skill, so the mark is the doubled one and
        // its tooltip names both places rather than only the copy it reaches.
        const reachNote = `${REACH_WORD[kind]} · ${copy.dir}${note}${
          switchedOff ? " · switched off in the app" : ""
        }`;
        const shippedNote = built
          ? `; also shipped with the agent at ${built.dir}${
              built.disabled ? " · built-in switched off in the app" : ""
            }`
          : "";
        return (
          <span
            className={`init ${kind}${switchedOff ? " off" : ""}${built ? " dual" : ""}`}
            key={id}
            title={`${name} · ${reachNote}${shippedNote}`}
            role="img"
            aria-label={`${name}: ${reachNote}${shippedNote}`}
          >
            {built ? (
              <DualAgentMark id={id} size={11} off={built.disabled} />
            ) : (
              <AgentMark id={id} size={11} />
            )}
          </span>
        );
      })}
      {capsule ? (
        <ReachCapsule
          copy={capsule.copy}
          agents={capsule.agents}
          allAgents={allAgents}
          switchedOff={capsuleSwitchedOff(hubIds, off, shipped)}
        />
      ) : null}
    </span>
  );
}

export const Reach = memo(ReachInner);
