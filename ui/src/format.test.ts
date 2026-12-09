import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { sessionTotal } from "./api";
import { relativeTime, revealLabel, shortName } from "./format";
import type { Agent, UsageState } from "./types";

const NOW = new Date("2026-12-09T12:00:00.000Z").getTime();

beforeEach(() => {
  vi.setSystemTime(NOW);
});

afterEach(() => {
  vi.useRealTimers();
});

describe("revealLabel", () => {
  it("names Finder on macOS", () => {
    expect(revealLabel("MacIntel")).toBe("Reveal in Finder");
    expect(revealLabel("darwin")).toBe("Reveal in Finder");
  });

  it("names Explorer on Windows", () => {
    expect(revealLabel("Win32")).toBe("Show in Explorer");
    expect(revealLabel("Windows NT 10.0")).toBe("Show in Explorer");
  });

  it("names the folder on Linux and anything else", () => {
    expect(revealLabel("Linux x86_64")).toBe("Show in folder");
    expect(revealLabel("")).toBe("Show in folder");
  });
});

describe("relativeTime", () => {
  const ago = (ms: number) => new Date(NOW - ms).toISOString();

  it("says just now under five seconds", () => {
    expect(relativeTime(ago(0))).toBe("just now");
    expect(relativeTime(ago(4_000))).toBe("just now");
  });

  it("counts seconds", () => {
    expect(relativeTime(ago(5_000))).toBe("5s ago");
    expect(relativeTime(ago(59_000))).toBe("59s ago");
  });

  it("counts minutes, hours and days", () => {
    expect(relativeTime(ago(60_000))).toBe("1 min ago");
    expect(relativeTime(ago(3_600_000))).toBe("1 h ago");
    expect(relativeTime(ago(2 * 86_400_000))).toBe("2 d ago");
  });

  it("does not run backwards for a future or unreadable stamp", () => {
    expect(relativeTime(ago(-60_000))).toBe("just now");
    expect(relativeTime("not a date")).toBe("just now");
  });
});

describe("shortName", () => {
  it("takes the first letter of two words", () => {
    expect(shortName("Claude Code")).toBe("CC");
    expect(shortName("Mistral Vibe")).toBe("MV");
  });

  it("splits on hyphens and underscores", () => {
    expect(shortName("agent-toolbox")).toBe("AT");
    expect(shortName("mistral_vibe")).toBe("MV");
  });

  it("takes two letters of one word", () => {
    expect(shortName("Cursor")).toBe("CU");
    expect(shortName("OpenCode")).toBe("OP");
  });
});

describe("sessionTotal", () => {
  const agent = (id: string, sessions?: number) => ({ id, sessions }) as Agent;
  const usage = (by_agent: UsageState["by_agent"]) => ({ available: true, by_agent }) as UsageState;

  it("is null when the daemon reports no agent at all", () => {
    expect(sessionTotal(usage({}), [agent("a", 2)])).toBeNull();
  });

  it("is null when a reported agent has no count", () => {
    const agents = [agent("a", 2), agent("b", undefined)];
    expect(sessionTotal(usage({ a: { sessions: 2 }, b: { sessions: 1 } }), agents)).toBeNull();
  });

  it("sums the reported counts and ignores agents the daemon did not name", () => {
    const agents = [agent("a", 2), agent("b", 3), agent("c", 4)];
    expect(sessionTotal(usage({ a: { sessions: 2 }, b: { sessions: 3 } }), agents)).toBe(5);
  });
});
