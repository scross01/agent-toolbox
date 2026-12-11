import { describe, expect, it } from "vitest";
import type { BuiltInSkill, Skill, SkillCopy } from "./types";
import { rowsFor, switchedOffEverywhere } from "./views/skills-view";

const copy = (over: Partial<SkillCopy> = {}): SkillCopy =>
  ({
    dir: "~/.agents/skills/demo",
    real_path: "~/.agents/skills/demo",
    hash: "a",
    agents: ["codex"],
    owners: [],
    is_symlink: false,
    place: "hub",
    valid: true,
    disabled: false,
    removable: true,
    ...over,
  }) as SkillCopy;

const skill = (over: Partial<Skill> = {}): Skill => ({
  name: "demo",
  state: "single",
  copies: [copy()],
  agents: ["codex"],
  owners: [],
  bytes: 10,
  lines: 2,
  ...over,
});

const built = (over: Partial<BuiltInSkill> = {}): BuiltInSkill => ({
  name: "demo",
  agent: "codex",
  dir: "~/.codex/skills/.system/demo",
  bytes: 10,
  lines: 2,
  ...over,
});

describe("rowsFor", () => {
  it("puts a shipped skill on the row of the install it shares a name with", () => {
    const rows = rowsFor([skill()], [built()]);
    expect(rows).toHaveLength(1);
    expect(rows[0].name).toBe("demo");
    expect(rows[0].skill?.name).toBe("demo");
    expect(rows[0].builtIns.map((entry) => entry.agent)).toEqual(["codex"]);
  });

  it("adds a shipped-only skill as its own row, after the installed names", () => {
    const rows = rowsFor(
      [skill({ name: "zeta" })],
      [built({ name: "shipped-b" }), built({ name: "shipped-a" })],
    );
    expect(rows.map((row) => row.name)).toEqual(["zeta", "shipped-a", "shipped-b"]);
    expect(rows[1].skill).toBeUndefined();
    expect(rows[1].builtIns).toHaveLength(1);
  });

  it("keeps two vendors' copies of one shipped skill on one row", () => {
    const rows = rowsFor(
      [],
      [built({ agent: "codex" }), built({ agent: "claude", dir: "~/.claude/x/demo" })],
    );
    expect(rows).toHaveLength(1);
    expect(rows[0].builtIns.map((entry) => entry.agent).sort()).toEqual(["claude", "codex"]);
  });
});

describe("switchedOffEverywhere", () => {
  it("is false while one copy is live", () => {
    const [row] = rowsFor([skill()], []);
    expect(switchedOffEverywhere(row)).toBe(false);
  });

  it("is true when every agent that reads the install has it off", () => {
    const [row] = rowsFor([skill({ disabled_in: ["codex"] })], []);
    expect(switchedOffEverywhere(row)).toBe(true);
  });

  it("stays false while a vendor ships a copy that is on", () => {
    const [row] = rowsFor([skill({ disabled_in: ["codex"] })], [built({ agent: "claude" })]);
    expect(switchedOffEverywhere(row)).toBe(false);
  });

  it("is true for a shipped-only skill the app switches off", () => {
    const [row] = rowsFor([], [built({ disabled: true })]);
    expect(switchedOffEverywhere(row)).toBe(true);
  });
});
