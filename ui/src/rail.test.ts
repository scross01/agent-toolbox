import { describe, expect, it } from "vitest";
import { railItems } from "./App";
import { NAV } from "./destinations";

describe("railItems", () => {
  it("has no counts and no host before the first snapshot", () => {
    const { entries, host } = railItems(null, null);
    expect(host).toBeNull();
    expect(entries).toHaveLength(NAV.length);
    expect(entries.every((entry) => entry.count === null)).toBe(true);
    expect(entries.every((entry) => entry.title === undefined)).toBe(true);
  });

  it("maps each destination's count and the findings tooltip", () => {
    const counts = {
      agents: 3,
      mcp: 4,
      providers: 2,
      skills: 5,
      findings: 6,
      ignored: 1,
      broken: 0,
      credentials: 0,
      usage: 7,
    };
    const { entries, host } = railItems(counts, "box");
    expect(host).toBe("box");
    expect(entries.find((entry) => entry.view === "agents")?.count).toBe(3);
    expect(entries.find((entry) => entry.view === "mcp")?.count).toBe(4);
    expect(entries.find((entry) => entry.view === "skills")?.count).toBe(5);
    expect(entries.find((entry) => entry.view === "usage")?.count).toBe(7);
    expect(entries.find((entry) => entry.view === "findings")?.title).toBe(
      "6 active, 1 ignored",
    );
  });
});
