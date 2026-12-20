import { afterEach, describe, expect, it, vi } from "vitest";
import { emptySnapshot, loadSnapshot, mergeUsage, saveConfig, shellMessage, takeToken } from "./api";

// The desktop shell is stubbed: `loadSnapshot` only reaches it when the window
// carries `__TAURI_INTERNALS__`, and this fake answers by failing.
vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn(async () => {
    throw { kind: "io", message: "the scan failed" };
  }),
}));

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

  it("does not hide a desktop failure as an empty snapshot", async () => {
    vi.stubGlobal("window", { __TAURI_INTERNALS__: {} });
    await expect(loadSnapshot()).rejects.toThrow("the scan failed");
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

describe("saveConfig", () => {
  afterEach(() => {
    vi.unstubAllGlobals();
    vi.unstubAllEnvs();
  });

  it("sends a null URL and omits an absent token", async () => {
    vi.stubGlobal("window", {});
    const bodies: Record<string, unknown>[] = [];
    vi.stubGlobal(
      "fetch",
      vi.fn(async (_url: string, init?: RequestInit) => {
        bodies.push(JSON.parse(String(init?.body)) as Record<string, unknown>);
        return new Response(JSON.stringify({}), { status: 200 });
      }),
    );
    await saveConfig(null);
    expect(bodies).toEqual([{ agentsview_url: null }]);
  });

  it("distinguishes an omitted token from a blank token", async () => {
    vi.stubGlobal("window", {});
    const bodies: Record<string, unknown>[] = [];
    vi.stubGlobal(
      "fetch",
      vi.fn(async (_url: string, init?: RequestInit) => {
        bodies.push(JSON.parse(String(init?.body)) as Record<string, unknown>);
        return new Response(JSON.stringify({}), { status: 200 });
      }),
    );
    await saveConfig("http://127.0.0.1:8080", "");
    await saveConfig("http://127.0.0.1:8080", "tok");
    expect(bodies).toEqual([
      { agentsview_url: "http://127.0.0.1:8080", agentsview_token: "" },
      { agentsview_url: "http://127.0.0.1:8080", agentsview_token: "tok" },
    ]);
  });
});
