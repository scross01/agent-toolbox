import { useState } from "react";
import { EmptyState } from "../empty-state";
import { SkillStateLamp } from "../lamps";
import { reveal } from "../reveal";
import { InstallMark, NameMismatch, Reach } from "../skill-parts";
import type { Skill } from "../types";
import { FilterBar, FilterChips, ViewProps, agentName, useRowKeys } from "../view-shared";

type SkillFilter = "all" | Skill["state"];

const SKILL_FILTERS: { id: SkillFilter; word: string }[] = [
  { id: "all", word: "All" },
  { id: "single", word: "Single" },
  { id: "shared", word: "Shared" },
  { id: "drift", word: "Drift" },
  { id: "duplicate", word: "Duplicate" },
];

export function SkillsView({ snapshot, selection, onSelect }: ViewProps) {
  const [filter, setFilter] = useState<SkillFilter>("all");
  const [query, setQuery] = useState("");

  // The search covers what the row shows: the name, the install source, the
  // copies' paths and the agents in Reach. Description stays out — it is not
  // on the table.
  const q = query.trim().toLowerCase();
  const skills = snapshot.skills.filter((skill) => {
    if (filter !== "all" && skill.state !== filter) return false;
    if (!q) return true;
    if (skill.name.toLowerCase().includes(q)) return true;
    if (skill.installed_from?.source.toLowerCase().includes(q)) return true;
    if (
      skill.copies.some(
        (copy) => copy.dir.toLowerCase().includes(q) || copy.real_path.toLowerCase().includes(q),
      )
    ) {
      return true;
    }
    return skill.agents.some((id) =>
      agentName(snapshot.agents, id).toLowerCase().includes(q),
    );
  });

  const selectedIndex = skills.findIndex(
    (skill) => selection?.kind === "skill" && selection.name === skill.name,
  );
  useRowKeys(skills.length, selectedIndex, (index) =>
    onSelect({ kind: "skill", name: skills[index].name }),
  );

  if (snapshot.skills.length === 0) {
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

  const narrowed = filter !== "all" || q.length > 0;

  return (
    <div className="canvas-inner">
      <div className="page-head">
        <h1 className="page-title">Skills</h1>
        <span className="micro" style={{ marginLeft: "auto", color: "var(--ink-faint)" }}>
          {snapshot.counters.skills} names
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
      </FilterChips>

      {narrowed ? (
        <FilterBar shown={skills.length} total={snapshot.counters.skills}>
          Filter: <b>{filter === "all" ? "all states" : filter}</b>
          {q ? (
            <>
              {" "}matching <b>“{query.trim()}”</b>
            </>
          ) : null}
        </FilterBar>
      ) : null}

      <div className="tablewrap" style={{ marginTop: "var(--space-5)" }}>
        <table className="data">
          <thead>
            <tr>
              <th scope="col">Skill</th>
              <th scope="col">State</th>
              <th scope="col">Reach</th>
              <th scope="col">Copies</th>
              <th scope="col">Installed from</th>
            </tr>
          </thead>
          <tbody>
            {skills.map((skill) => {
              const isSelected = selection?.kind === "skill" && selection.name === skill.name;
              return (
                <tr
                  key={skill.name}
                  ref={isSelected ? reveal : undefined}
                  className={isSelected ? "selected" : ""}
                  tabIndex={0}
                  onClick={() => onSelect({ kind: "skill", name: skill.name })}
                  onKeyDown={(event) => {
                    if (event.key === "Enter" || event.key === " ") {
                      event.preventDefault();
                      onSelect({ kind: "skill", name: skill.name });
                    }
                  }}
                >
                  <td className="strong">
                    {skill.name}
                    <NameMismatch skill={skill} />
                    <InstallMark skill={skill} />
                  </td>
                  <td>
                    <SkillStateLamp skill={skill} />
                  </td>
                  <td>
                    <Reach skill={skill} allAgents={snapshot.agents} />
                  </td>
                  <td className="num">{skill.copies.length}</td>
                  <td
                    className="mono"
                    title={
                      skill.installed_from
                        ? `${skill.installed_from.source}${
                            skill.installed_from.commit
                              ? ` · ${skill.installed_from.commit}`
                              : ""
                          }`
                        : "No install record"
                    }
                  >
                    {skill.installed_from ? (
                      <>
                        {skill.installed_from.source}
                        {skill.installed_from.commit ? (
                          <span style={{ color: "var(--ink-faint)" }}>
                            {" · "}
                            {skill.installed_from.commit.slice(0, 10)}
                          </span>
                        ) : null}
                      </>
                    ) : (
                      <span style={{ color: "var(--ink-faint)" }}>—</span>
                    )}
                  </td>
                </tr>
              );
            })}
          </tbody>
        </table>
      </div>

      {skills.length === 0 ? (
        <EmptyState title="No skill matches this filter">
          {snapshot.counters.skills} names are in the inventory; none match the current filter. Clear
          it to see them all.
        </EmptyState>
      ) : null}
    </div>
  );
}
