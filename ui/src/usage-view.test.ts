import { describe, expect, it } from "vitest";
import { sortUsageAgents, usageVisible } from "./views/usage-view";
import type { Agent, AgentUsage } from "./types";

const agent = (id: string, extra: Partial<Agent> = {}): Agent => ({
  id,
  name: id,
  kind: "cli",
  state: "installed",
  roots: [],
  surfaces: [],
  mcp_servers: 0,
  skills: 0,
  mcp_shared: 0,
  skills_shared: 0,
  ...extra,
});

const byAgent = (entries: Record<string, AgentUsage>) => entries;

describe("sortUsageAgents", () => {
  const agents = [
    agent("codex", { sessions: 29, tokens: 48000, cost_usd: 1.2, last_used: "2026-12-09" }),
    agent("claude", { sessions: 4, tokens: 12000, cost_usd: 0.4, last_used: "2026-12-01" }),
    agent("opencode", { sessions: 268, tokens: 320000, cost_usd: 9.6, last_used: "2026-12-10" }),
    agent("kilo", { tokens: 500, last_used: "2026-11-30" }),
  ];
  const usage = byAgent({
    codex: { windows: { d7: { tokens: 9000, cost_usd: 0.3 } } },
    claude: { windows: { d7: { tokens: 3000, cost_usd: 0.1 } } },
    opencode: { windows: { d7: { tokens: 41000, cost_usd: 1.4 } } },
  });

  it("sorts by sessions with unknown last in both directions", () => {
    expect(sortUsageAgents(agents, usage, "sessions", -1, "all").map((a) => a.id)).toEqual([
      "opencode",
      "codex",
      "claude",
      "kilo",
    ]);
    expect(sortUsageAgents(agents, usage, "sessions", 1, "all").map((a) => a.id)).toEqual([
      "claude",
      "codex",
      "opencode",
      "kilo",
    ]);
  });

  it("sorts by agent name", () => {
    expect(sortUsageAgents(agents, usage, "agent", 1, "all").map((a) => a.id)).toEqual([
      "claude",
      "codex",
      "kilo",
      "opencode",
    ]);
  });

  it("sorts by last used as ISO dates", () => {
    expect(sortUsageAgents(agents, usage, "last_used", -1, "all").map((a) => a.id)).toEqual([
      "opencode",
      "codex",
      "claude",
      "kilo",
    ]);
  });

  it("sorts by the windowed figures inside a period", () => {
    expect(sortUsageAgents(agents, usage, "tokens", -1, "d7").map((a) => a.id)).toEqual([
      "opencode",
      "codex",
      "claude",
      "kilo",
    ]);
    expect(sortUsageAgents(agents, usage, "cost", 1, "d7").map((a) => a.id)).toEqual([
      "claude",
      "codex",
      "opencode",
      "kilo",
    ]);
  });
});

describe("usageVisible", () => {
  it("drops agents absent from the window when daily data exists", () => {
    const usage = byAgent({ codex: { windows: { d7: { tokens: 10 } } } });
    expect(usageVisible(agent("codex"), usage, "d7", true)).toBe(true);
    expect(usageVisible(agent("codex"), usage, "d30", true)).toBe(false);
    expect(usageVisible(agent("codex"), usage, "all", true)).toBe(true);
  });

  it("keeps everyone when no daily data exists (unknown is not inactive)", () => {
    const usage = byAgent({ codex: { tokens: 10 } });
    expect(usageVisible(agent("codex"), usage, "d7", false)).toBe(true);
    expect(usageVisible(agent("kilo"), usage, "d7", false)).toBe(true);
  });

  it("applies one rule across a mixed fleet: the daily data decides", () => {
    const usage = byAgent({
      codex: { windows: { d7: { tokens: 10 } } },
      commandcode: {},
    });
    expect(usageVisible(agent("codex"), usage, "d7", true)).toBe(true);
    expect(usageVisible(agent("commandcode"), usage, "d7", true)).toBe(false);
  });
});
