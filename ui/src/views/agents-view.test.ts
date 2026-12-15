import { describe, expect, it } from "vitest";
import { createElement } from "react";
import { renderToString } from "react-dom/server";
import { demoSnapshot } from "../demo";
import type { UsageState } from "../types";
import { AgentTable } from "./agents-view";

function render(usage: UsageState | undefined): string {
  const snapshot = demoSnapshot();
  return renderToString(
    createElement(AgentTable, {
      agents: snapshot.agents,
      selection: null,
      onSelect: () => {},
      usage,
    }),
  );
}

describe("agent table extension columns", () => {
  it("shows Plugins and Hooks after Skills", () => {
    const html = render(undefined);
    expect(html).toContain(">Plugins<");
    expect(html).toContain(">Hooks<");
    expect(html.indexOf(">Skills<")).toBeLessThan(html.indexOf(">Plugins<"));
    expect(html.indexOf(">Plugins<")).toBeLessThan(html.indexOf(">Hooks<"));
  });

  it("shows a dash, not a cross, for a count the snapshot does not carry", () => {
    const snapshot = demoSnapshot();
    snapshot.agents = snapshot.agents.map((agent) => ({ ...agent, plugins: undefined, hooks: null }));
    const html = renderToString(
      createElement(AgentTable, {
        agents: snapshot.agents,
        selection: null,
        onSelect: () => {},
        usage: undefined,
      }),
    );
    expect(html).toContain('aria-label="unknown"');
    expect(html).toContain('<span class="dash">—</span>');
    expect(html).not.toContain("×");
  });

  it("prints a real zero count as 0, not a dash", () => {
    const snapshot = demoSnapshot();
    snapshot.agents = snapshot.agents.map((agent) => ({ ...agent, plugins: 0, hooks: 0 }));
    const html = renderToString(
      createElement(AgentTable, {
        agents: snapshot.agents,
        selection: null,
        onSelect: () => {},
        usage: undefined,
      }),
    );
    // A dash is reserved for unknown; a count that is genuinely zero prints.
    expect(html).toContain('title="0 in this agent&#x27;s own files">0</td>');
  });

  it("keeps a zero beside a shared count: 0 +3, not a dash", () => {
    const snapshot = demoSnapshot();
    snapshot.agents = snapshot.agents.map((agent) => ({ ...agent, skills: 0, skills_shared: 3 }));
    const html = renderToString(
      createElement(AgentTable, {
        agents: snapshot.agents,
        selection: null,
        onSelect: () => {},
        usage: undefined,
      }),
    );
    expect(html).toContain('0<span class="micro"> +<!-- -->3</span>');
  });
});

describe("agent table Sessions column", () => {
  it("is hidden when Agents View is unavailable", () => {
    expect(render({ available: false, cause: "not_installed", by_agent: {} })).not.toContain(
      ">Sessions<",
    );
  });

  it("is hidden when the snapshot carries no usage at all", () => {
    expect(render(undefined)).not.toContain(">Sessions<");
  });

  it("is shown when Agents View answered", () => {
    expect(render({ available: true, by_agent: {} })).toContain(">Sessions<");
  });

  it("prints a zero, a dash for unknown, and a cross only when unmonitored", () => {
    const snapshot = demoSnapshot();
    const base = snapshot.agents[0];
    snapshot.agents = [
      { ...base, id: "zero", name: "Zero Agent", sessions: 0, monitored: true },
      { ...base, id: "unknown", name: "Unknown Agent", sessions: undefined, monitored: true },
      { ...base, id: "unwatched", name: "Unwatched Agent", sessions: undefined, monitored: false },
    ];
    const html = renderToString(
      createElement(AgentTable, {
        agents: snapshot.agents,
        selection: null,
        onSelect: () => {},
        usage: { available: true, by_agent: {} },
      }),
    );
    const rows = html.split("<tr").slice(1);
    const rowFor = (name: string) => rows.find((row) => row.includes(name)) ?? "";
    // A reported zero is a count; the dash is the unknown; the cross is the
    // one mark that means Agents View does not watch this agent at all.
    expect(rowFor("Zero Agent")).toContain('>0</td>');
    expect(rowFor("Unknown Agent")).toContain('aria-label="unknown"');
    expect(rowFor("Unwatched Agent")).toContain('aria-label="Not monitored by Agents View"');
  });
});

describe("agent table counts for a not-found agent", () => {
  // The first demo agent with the counts and marks overridden: a not-found row
  // has no configuration, so every count must read as a dash.
  const row = (over: Partial<ReturnType<typeof demoSnapshot>["agents"][number]>) => {
    const agent = {
      ...demoSnapshot().agents[0],
      binary: "/usr/local/bin/agent",
      surfaces: [{ surface: "cli" as const, state: "installed" as const, roots: [] }],
      ...over,
    };
    return renderToString(
      createElement(AgentTable, {
        agents: [agent],
        selection: null,
        onSelect: () => {},
        usage: undefined,
      }),
    );
  };
  const zeroed = {
    mcp_servers: 0,
    model_providers: 0,
    skills: 0,
    plugins: 0,
    hooks: 0,
    mcp_shared: 0,
    skills_shared: 0,
  };

  it("dashes every count for a not-found agent", () => {
    const html = row({ ...zeroed, state: "not_found" });
    // Providers, Skills, MCP, Plugins, Hooks: five dashes, no zero.
    expect(html.match(/class="dash"/g)?.length).toBe(5);
    expect(html).not.toContain(">0<");
    expect(html).toContain("Not found: this agent is not installed");
  });

  it("keeps real zeros for an installed agent", () => {
    const html = row({ ...zeroed, state: "installed" });
    expect(html).not.toContain('class="dash"');
    expect(html.match(/>0</g)?.length).toBe(5);
  });
});
