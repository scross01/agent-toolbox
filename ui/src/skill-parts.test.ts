import { describe, expect, it } from "vitest";
import { groupCopies, redundantAgents } from "./skill-data";
import { capsuleSwitchedOff } from "./skill-parts";
import type { SkillCopy } from "./types";

const HUB_FILE = "/home/test/.agents/skills/example";

function copy(partial: Partial<SkillCopy> & Pick<SkillCopy, "dir" | "agents">): SkillCopy {
  return {
    real_path: HUB_FILE,
    hash: "abc",
    owners: [],
    is_symlink: false,
    valid: true,
    removable: true,
    place: "hub",
    ...partial,
  } as SkillCopy;
}

const nameOf = (id: string) => ({ claude: "Claude Code", codex: "Codex" })[id] ?? id;

describe("redundantAgents", () => {
  it("names an agent that reads the hub in place and through a symlink", () => {
    const hub = copy({ dir: HUB_FILE, agents: ["claude", "codex"] });
    const link = copy({
      dir: "/home/test/.claude/skills/example",
      agents: ["claude"],
      owners: ["claude"],
      is_symlink: true,
    });
    const [group] = groupCopies([hub, link], nameOf);
    expect(redundantAgents(group.copies, link, nameOf)).toEqual(["claude"]);
  });

  it("names nobody when the symlink's agent does not read the hub", () => {
    const hub = copy({ dir: HUB_FILE, agents: ["codex"] });
    const link = copy({
      dir: "/home/test/.claude/skills/example",
      agents: ["claude"],
      owners: ["claude"],
      is_symlink: true,
    });
    const [group] = groupCopies([hub, link], nameOf);
    expect(redundantAgents(group.copies, link, nameOf)).toEqual([]);
  });

  it("names nobody for a lone symlink", () => {
    const link = copy({
      dir: "/home/test/.claude/skills/example",
      agents: ["claude"],
      owners: ["claude"],
      is_symlink: true,
    });
    const [group] = groupCopies([link], nameOf);
    expect(redundantAgents(group.copies, link, nameOf)).toEqual([]);
  });

  it("names an agent reaching one file through two symlinks", () => {
    const one = copy({
      dir: "/home/test/.claude/skills/example",
      agents: ["claude"],
      owners: ["claude"],
      is_symlink: true,
    });
    const two = copy({
      dir: "/home/test/.config/agents/skills/example",
      agents: ["claude"],
      owners: [],
      is_symlink: true,
    });
    const [group] = groupCopies([one, two], nameOf);
    expect(redundantAgents(group.copies, one, nameOf)).toEqual(["claude"]);
    expect(redundantAgents(group.copies, two, nameOf)).toEqual(["claude"]);
  });
});

describe("capsuleSwitchedOff", () => {
  it("counts only agents actually switched off", () => {
    // c is off too, but it ships the skill built-in and is drawn as its own
    // dual mark, so the capsule must not claim it.
    const shipped = new Map([["c", {}]]);
    expect(capsuleSwitchedOff(["a", "b", "c"], ["b", "c"], shipped)).toBe(1);
  });
});
