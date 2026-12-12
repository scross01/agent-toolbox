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

  it("shows a cross, not a dash, for a count the snapshot does not carry", () => {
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
    expect(html).toContain("×");
  });

  it("shows a dash for a real zero count, in the mono face", () => {
    const snapshot = demoSnapshot();
    snapshot.agents = snapshot.agents.map((agent) => ({ ...agent, plugins: 0, hooks: 0, skills: 0 }));
    const html = renderToString(
      createElement(AgentTable, {
        agents: snapshot.agents,
        selection: null,
        onSelect: () => {},
        usage: undefined,
      }),
    );
    expect(html).toContain('<span class="mono dim">—</span>');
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
});
