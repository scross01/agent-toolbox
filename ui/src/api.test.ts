import { afterEach, describe, expect, it, vi } from "vitest";
import { emptySnapshot, loadSnapshot, mergeUsage, shellMessage, takeToken } from "./api";

describe("takeToken", () => {
  it("reads this run's token out of the fragment", () => {
    expect(takeToken("#token=abc")).toBe("abc");
    expect(takeToken("#x=1&token=abc")).toBe("abc");
  });

  it("has no token when the fragment carries none", () => {
    expect(takeToken("")).toBeNull();
    expect(takeToken("#other=1")).toBeNull();
  });
});

describe("mergeUsage", () => {
  it("adds the monitored flag from Agents View's provider list", async () => {
    const { demoSnapshot } = await import("./demo");
    const snapshot = demoSnapshot();
    const id = snapshot.agents[0].id;
    const merged = mergeUsage(snapshot, { available: true, by_agent: {}, monitored: [id] });
    expect(merged.agents[0].monitored).toBe(true);
    expect(merged.agents[1]?.monitored).toBe(false);
    expect(merged.counters).toEqual(snapshot.counters);
  });
});

describe("shellMessage", () => {
  it("reads every shape a refusal crosses as", () => {
    expect(shellMessage("plain")).toBe("plain");
    expect(shellMessage({ message: "one" })).toBe("one");
    expect(shellMessage({ detail: "two" })).toBe("two");
    expect(shellMessage(42)).toBe("42");
  });
});

describe("emptySnapshot", () => {
  it("is shape-complete: every section present, every count zero", () => {
    const snapshot = emptySnapshot();
    for (const section of [
      "agents",
      "mcp",
      "providers",
      "skills",
      "built_in_skills",
      "plugins",
      "hooks",
      "findings",
      "ignored_findings",
      "probes",
    ] as const) {
      expect(snapshot[section], section).toEqual([]);
    }
    expect(Object.values(snapshot.counters).every((count) => count === 0)).toBe(true);
    expect(snapshot.usage).toEqual({ available: false, by_agent: {} });
  });
});

describe("loadSnapshot", () => {
  afterEach(() => {
    vi.unstubAllGlobals();
    vi.unstubAllEnvs();
  });

  it("reads the server, then falls back honestly", async () => {
    vi.stubGlobal("window", {});
    vi.stubGlobal(
      "fetch",
      vi.fn(async () => new Response(JSON.stringify(emptySnapshot()), { status: 200 })),
    );
    expect((await loadSnapshot()).source).toBe("server");

    vi.stubGlobal("fetch", vi.fn(async () => new Response("", { status: 404 })));
    vi.stubEnv("DEV", false);
    expect((await loadSnapshot()).source).toBe("empty");

    vi.stubGlobal(
      "fetch",
      vi.fn(async () => {
        throw new Error("offline");
      }),
    );
    expect((await loadSnapshot()).source).toBe("empty");
  });
});
