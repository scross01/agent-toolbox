import { describe, expect, it } from "vitest";
import { NO_FILTER, filterFindings, ignoredRows, isCommand } from "./findings-filter";
import type { Finding, Snapshot } from "./types";

const finding = (overrides: Partial<Finding>): Finding => ({
  id: "F-0000a001",
  severity: "attention",
  concern: "attention",
  kind: "config_unreadable",
  category: "mcp",
  also_in: [],
  title: "context7 config cannot be read",
  detail: "~/.cursor/mcp.json: the file has a syntax error",
  evidence: { file: "~/.cursor/mcp.json", line: 12 },
  target: null,
  agents: ["cursor"],
  remediation: "Rewrite the file.",
  ...overrides,
});

const rows = [
  finding({ id: "F-1" }),
  finding({
    id: "F-2",
    severity: "blocker",
    concern: "broken",
    category: "skill",
    also_in: ["provider"],
    title: "skill tabletop has diverged",
    detail: "2 distinct copies with different content.",
    evidence: { file: "~/.agents/skills/tabletop" },
    agents: ["claude"],
  }),
  finding({
    id: "F-3",
    severity: "note",
    concern: "note",
    category: "agent",
    title: "Cursor is installed but has no recorded sessions",
    detail: "No sessions appear in Agents View for this agent.",
    evidence: { file: "Cursor" },
    agents: ["cursor"],
  }),
];

describe("filterFindings", () => {
  it("returns everything for the empty filter", () => {
    expect(filterFindings(rows, NO_FILTER)).toEqual(rows);
  });

  it("matches a query against the title and the file", () => {
    expect(filterFindings(rows, { ...NO_FILTER, query: "context7" }).map((f) => f.id)).toEqual([
      "F-1",
    ]);
    expect(
      filterFindings(rows, { ...NO_FILTER, query: "mcp.json" }).map((f) => f.id),
    ).toEqual(["F-1"]);
  });

  it("matches a category through also_in, so a merged row stays on its surface", () => {
    expect(
      filterFindings(rows, { ...NO_FILTER, category: "provider" }).map((f) => f.id),
    ).toEqual(["F-2"]);
  });

  it("combines concern and category as AND", () => {
    expect(
      filterFindings(rows, { ...NO_FILTER, category: "skill", concern: "broken" }).map(
        (f) => f.id,
      ),
    ).toEqual(["F-2"]);
    expect(
      filterFindings(rows, { ...NO_FILTER, category: "skill", concern: "note" }),
    ).toEqual([]);
  });

  it("combines query terms as AND", () => {
    expect(filterFindings(rows, { ...NO_FILTER, query: "cursor sessions" }).map((f) => f.id)).toEqual(
      ["F-3"],
    );
    expect(filterFindings(rows, { ...NO_FILTER, query: "cursor tabletop" })).toEqual([]);
  });

  it("keeps the core's order and never re-sorts", () => {
    expect(filterFindings(rows, { ...NO_FILTER, query: "e" }).map((f) => f.id)).toEqual([
      "F-1",
      "F-2",
      "F-3",
    ]);
  });

  it("lists an ignored finding only in the ignored view", () => {
    const withIgnored = [...rows, finding({ id: "F-4", ignored: true })];
    expect(filterFindings(withIgnored, NO_FILTER).map((f) => f.id)).toEqual([
      "F-1",
      "F-2",
      "F-3",
    ]);
    expect(
      filterFindings(withIgnored, { ...NO_FILTER, ignored: true }).map((f) => f.id),
    ).toEqual(["F-4"]);
  });
});

describe("ignoredRows", () => {
  it("pairs a store entry with its finding, and leaves a stale one unpaired", () => {
    const snapshot = {
      findings: rows,
      ignored_findings: [
        { id: "F-2", title: "skill tabletop has diverged", file: "~/.agents/skills/tabletop" },
        { id: "F-gone", title: "an old finding", file: "~/.old/config.json" },
      ],
    } as Snapshot;

    const paired = ignoredRows(snapshot);
    expect(paired[0].entry.id).toBe("F-2");
    expect(paired[0].finding?.id).toBe("F-2");
    expect(paired[1].entry.id).toBe("F-gone");
    expect(paired[1].finding).toBeUndefined();
  });
});

describe("isCommand", () => {
  it("recognises the command families the core emits", () => {
    expect(isCommand("npx skills add foo")).toBe(true);
    expect(isCommand("rm ~/.claude/skills/foo")).toBe(true);
    expect(isCommand("Rewrite the entry in the shape its vendor documents.")).toBe(false);
    expect(isCommand("")).toBe(false);
  });
});
