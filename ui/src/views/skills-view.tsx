import { useMemo, useState } from "react";
import { EmptyState } from "../empty-state";
import { SkillStateLamp } from "../lamps";
import { Dash } from "../mono";
import { reveal } from "../reveal";
import { BuiltInLamp, CopyCount, InstallMark, NameMismatch, Reach } from "../skill-parts";
import type { BuiltInSkill, Skill } from "../types";
import {
  FilterBar,
  FilterChips,
  SortHeader,
  ViewProps,
  compareRows,
  useRowKeys,
} from "../view-shared";

type SkillFilter = "all" | Skill["state"];
type SortKey = "name" | "state" | "reach" | "copies" | "source";

/// Skill states in the order the panel lists them, problems first. A skill a
/// vendor ships has no state of its own, so it sorts after all four.
const STATE_RANK: Record<string, number> = { drift: 0, duplicate: 1, shared: 2, single: 3 };

const SKILL_FILTERS: { id: SkillFilter; word: string }[] = [
  { id: "all", word: "All" },
  { id: "single", word: "Single" },
  { id: "shared", word: "Shared" },
  { id: "drift", word: "Drift" },
  { id: "duplicate", word: "Duplicate" },
];

/// One table row: an installed skill, a skill a vendor ships with its agent, or
/// both. A built-in joins the row of the install it shares a name with, so the
/// table lists a skill once however many ways the machine has it; its agent
/// then wears the doubled mark rather than the name appearing twice.
export interface Row {
  name: string;
  /// Absent on a row that only names something a vendor ships.
  skill?: Skill;
  builtIns: BuiltInSkill[];
}

export function rowsFor(skills: Skill[], builtIns: BuiltInSkill[]): Row[] {
  const byName = new Map<string, BuiltInSkill[]>();
  for (const built of builtIns) {
    byName.set(built.name, [...(byName.get(built.name) ?? []), built]);
  }
  const rows: Row[] = skills.map((skill) => ({
    name: skill.name,
    skill,
    builtIns: byName.get(skill.name) ?? [],
  }));
  // A shipped skill with no install keeps the table's order: installed names
  // first, as the core lists them, then the shipped-only ones by name.
  for (const name of Array.from(byName.keys()).sort((a, b) => a.localeCompare(b))) {
    if (rows.some((row) => row.name === name)) continue;
    rows.push({ name, builtIns: byName.get(name) ?? [] });
  }
  return rows;
}

/// Every agent a row involves, whether it installed the skill or ships it.
function agentsIn(row: Row): string[] {
  return Array.from(
    new Set([...(row.skill?.agents ?? []), ...row.builtIns.map((built) => built.agent)]),
  );
}

/// The one value each column sorts on. A cell with nothing to say — copies on a
/// shipped-only row, an install with no record — is unknown, not zero:
/// `compareRows` puts it last in either direction.
function sortValue(
  row: Row,
  key: SortKey,
  rowAgents: Map<string, string[]>,
): string | number | null {
  switch (key) {
    case "name":
      return row.name;
    case "state":
      return STATE_RANK[row.skill?.state ?? ""] ?? 4;
    case "reach":
      return (rowAgents.get(row.name) ?? []).length;
    case "copies":
      return row.skill ? row.skill.copies.length : null;
    case "source":
      return row.skill?.installed_from?.source ?? null;
  }
}

/// A row with nothing left switched on: the install is off for every agent that
/// reads it, and every vendor that ships the skill has it off too. One live
/// copy, or one live built-in, keeps the row — the skill is still there, so the
/// table still lists it.
///
/// This is the row's own state, not one agent's setting: a copy switched off in
/// one app is the muted mark in Reach, and hiding the row would hide the app
/// that still loads it.
export function switchedOffEverywhere(row: Row): boolean {
  const off = row.skill?.disabled_in ?? [];
  const agents = row.skill?.agents ?? [];
  const installOff =
    row.skill !== undefined && agents.length > 0 && agents.every((id) => off.includes(id));
  const builtOff = row.builtIns.length > 0 && row.builtIns.every((built) => built.disabled);
  if (row.skill && row.builtIns.length > 0) return installOff && builtOff;
  return row.skill ? installOff : builtOff;
}

export function SkillsView({ snapshot, selection, onSelect }: ViewProps) {
  const [filter, setFilter] = useState<SkillFilter>("all");
  // Show/hide, not state. The shipped class starts hidden: the table answers
  // "what did I install" until the reader asks for the rest. Either chip takes
  // its class out of the table without touching a count.
  const [showBuiltIn, setShowBuiltIn] = useState(false);
  const [showDisabled, setShowDisabled] = useState(true);
  // Name first: an inventory is read by looking things up.
  const [sort, setSort] = useState<{ key: SortKey; dir: 1 | -1 }>({ key: "name", dir: 1 });
  const [query, setQuery] = useState("");

  const builtIns = useMemo(() => snapshot.built_in_skills, [snapshot.built_in_skills]);
  const agentById = useMemo(
    () => new Map(snapshot.agents.map((agent) => [agent.id, agent])),
    [snapshot.agents],
  );
  const rows = useMemo(() => rowsFor(snapshot.skills, builtIns), [snapshot.skills, builtIns]);
  // Each row's agents once: the sort and the search both read them, and
  // rebuilding the set per comparison was the table's hot spot.
  const rowAgents = useMemo(
    () => new Map(rows.map((row) => [row.name, agentsIn(row)])),
    [rows],
  );

  // The search covers what the row shows: the name, the install source, the
  // copies' paths, the shipped directories and the agents in Reach.
  // Description stays out — it is not on the table.
  const q = query.trim().toLowerCase();
  const visible = useMemo(
    () =>
      rows
        // Hiding the built-in class drops the rows that exist only because a
        // vendor ships the skill, and the built-in marks from the rows that
        // stay: the table then reads as the installed inventory alone.
        .map((row) => (showBuiltIn ? row : { ...row, builtIns: [] }))
        .filter((row) => {
          if (!row.skill && !showBuiltIn) return false;
          if (!showDisabled && switchedOffEverywhere(row)) return false;
          // A built-in has no state of its own, so the chips narrow installed
          // skills; a row that also has an install is shown by that install's
          // state.
          if (filter !== "all" && row.skill?.state !== filter) return false;
          if (!q) return true;
          if (row.name.toLowerCase().includes(q)) return true;
          if (row.skill?.installed_from?.source.toLowerCase().includes(q)) return true;
          if (
            row.skill?.copies.some(
              (copy) =>
                copy.dir.toLowerCase().includes(q) || copy.real_path.toLowerCase().includes(q),
            )
          ) {
            return true;
          }
          if (row.builtIns.some((built) => built.dir.toLowerCase().includes(q))) return true;
          return (rowAgents.get(row.name) ?? []).some((id) =>
            (agentById.get(id)?.name ?? id).toLowerCase().includes(q),
          );
        }),
    [rows, rowAgents, agentById, showBuiltIn, showDisabled, filter, q],
  );

  // Sorting follows the filter, so `j` and `k` walk the table as it is drawn.
  // Ties fall back to the name, so the order never shifts between scans.
  const sorted = useMemo(
    () =>
      [...visible].sort((a, b) =>
        compareRows(
          a,
          b,
          (row) => sortValue(row, sort.key, rowAgents),
          sort.dir,
          (x, y) => x.name.localeCompare(y.name),
        ),
      ),
    [visible, sort, rowAgents],
  );
  const selectedIndex = sorted.findIndex(
    (row) => selection?.kind === "skill" && selection.name === row.name,
  );
  useRowKeys(sorted.length, selectedIndex, (index) =>
    onSelect({ kind: "skill", name: sorted[index].name }),
  );

  if (rows.length === 0) {
    return (
      <div className="canvas-inner">
        <h1 className="page-title">Skills</h1>
        <EmptyState title="No skills are installed">
          {snapshot.probes.length === 0 ? (
            <>No registry location resolved on this machine.</>
          ) : (
            <>
              Checked {snapshot.probes.length} registry locations, including{" "}
              {snapshot.probes.slice(0, 3).map((probe, index) => (
                <span key={probe.path}>
                  {index > 0 ? (index === 2 ? " and " : ", ") : null}
                  <span className="mono">{probe.path}</span>
                </span>
              ))}
              . None contained a <span className="mono">SKILL.md</span>.
            </>
          )}
        </EmptyState>
      </div>
    );
  }

  // The shipped class off is the default view, so it is not a narrowing — the
  // chip already says so. A hidden state is. The total follows the same scope,
  // so "shown of" compares like with like.
  const narrowed = filter !== "all" || q.length > 0 || !showDisabled;
  const scope = showBuiltIn ? rows : rows.filter((row) => row.skill);

  const head = (key: SortKey, label: string, numeric = false) => (
    <SortHeader
      label={label}
      numeric={numeric}
      active={sort.key === key}
      dir={sort.dir}
      onClick={() => setSort((s) => ({ key, dir: s.key === key ? (s.dir === 1 ? -1 : 1) : 1 }))}
    />
  );

  return (
    <div className="canvas-inner">
      <div className="page-head">
        <h1 className="page-title">Skills</h1>
        <span className="micro meta">
          {snapshot.counters.skills} names
          {builtIns.length > 0 ? ` · ${builtIns.length} built in` : ""}
        </span>
      </div>

      <FilterChips
        query={query}
        onQuery={setQuery}
        label="Filter skills"
        placeholder="Filter by name, path or agent"
      >
        {SKILL_FILTERS.map((state) => (
          <button
            key={state.id}
            className={`chip ${filter === state.id ? "on" : ""}`}
            onClick={() => setFilter(state.id)}
            aria-pressed={filter === state.id}
          >
            {state.word}
          </button>
        ))}
        <span className="chip-sep" aria-hidden="true" />
        {/* Include/hide, not state: both start on, and each takes its class out
            of the table without touching the counts. */}
        <button
          className={`chip ${showBuiltIn ? "on" : ""}`}
          onClick={() => setShowBuiltIn((value) => !value)}
          aria-pressed={showBuiltIn}
          title={
            showBuiltIn
              ? "Hide the skills agents ship with, leaving the installed inventory"
              : "Include the skills agents ship with"
          }
        >
          Built in
        </button>
        <button
          className={`chip ${showDisabled ? "on" : ""}`}
          onClick={() => setShowDisabled((value) => !value)}
          aria-pressed={showDisabled}
          title={
            showDisabled
              ? "Hide skills every app that has them has switched off"
              : "Include skills switched off everywhere"
          }
        >
          Disabled
        </button>
      </FilterChips>

      {narrowed ? (
        <FilterBar shown={visible.length} total={scope.length}>
          Filter: <b>{filter === "all" ? "all states" : filter}</b>
          {q ? (
            <>
              {" "}
              matching <b>“{query.trim()}”</b>
            </>
          ) : null}
          {!showDisabled ? (
            <>
              {" "}· hiding <b>disabled</b>
            </>
          ) : null}
        </FilterBar>
      ) : null}

      <div className="tablewrap stack-5">
        <table className="data">
          <thead>
            <tr>
              {head("name", "Skill")}
              {head("state", "State")}
              {head("reach", "Reach")}
              {head("copies", "Copies", true)}
              {head("source", "Installed from")}
            </tr>
          </thead>
          <tbody>
            {sorted.map((row) => {
              const isSelected = selection?.kind === "skill" && selection.name === row.name;
              const select = () => onSelect({ kind: "skill", name: row.name });
              const installedFrom = row.skill?.installed_from;
              return (
                <tr
                  key={row.name}
                  ref={isSelected ? reveal : undefined}
                  className={isSelected ? "selected" : ""}
                  tabIndex={0}
                  aria-current={isSelected ? "true" : undefined}
                  onClick={select}
                  onKeyDown={(event) => {
                    if (event.key === "Enter" || event.key === " ") {
                      event.preventDefault();
                      select();
                    }
                  }}
                >
                  <td className="strong">
                    {row.name}
                    {row.skill ? (
                      <>
                        <NameMismatch skill={row.skill} />
                        <InstallMark skill={row.skill} />
                      </>
                    ) : null}
                  </td>
                  <td>
                    {row.skill ? (
                      <SkillStateLamp skill={row.skill} />
                    ) : (
                      // A shipped skill is not installed, so it has none of the
                      // four states: the lamp says what it is instead.
                      <BuiltInLamp />
                    )}
                  </td>
                  <td>
                    <Reach
                      skill={row.skill}
                      allAgents={snapshot.agents}
                      builtIns={row.builtIns}
                    />
                  </td>
                  <td className="num">
                    <CopyCount skill={row.skill} />
                  </td>
                  <td
                    className="mono"
                    title={
                      installedFrom
                        ? `${installedFrom.source}${
                            installedFrom.commit ? ` · ${installedFrom.commit}` : ""
                          }`
                        : row.skill
                          ? "No install record"
                          : "Shipped with the agent: you did not install it, so no record names it."
                    }
                  >
                    {installedFrom ? (
                      <>
                        {installedFrom.source}
                        {installedFrom.commit ? (
                          <span className="faint">
                            {" · "}
                            {installedFrom.commit.slice(0, 10)}
                          </span>
                        ) : null}
                      </>
                    ) : (
                      <Dash />
                    )}
                  </td>
                </tr>
              );
            })}
          </tbody>
        </table>
      </div>

      {visible.length === 0 && rows.length > 0 ? (
        <EmptyState title="No skill matches this filter">
          {snapshot.counters.skills} names are in the inventory; none match the current filter. Clear
          it to see them all.
        </EmptyState>
      ) : null}
    </div>
  );
}
