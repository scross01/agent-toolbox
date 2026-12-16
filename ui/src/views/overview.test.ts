import { createElement } from "react";
import { renderToString } from "react-dom/server";
import { beforeAll, describe, expect, it } from "vitest";
import type { Agent, Selection, Snapshot } from "../types";

const noop = () => {};

// Modules below reach `window` at import time (the desktop shell bridge), as
// the skill panel's test found; the global exists before the first import.
let Overview: typeof import("./overview").Overview;
let demoSnapshot: () => Snapshot;

beforeAll(async () => {
  (globalThis as { window?: unknown }).window = {};
  Overview = (await import("./overview")).Overview;
  demoSnapshot = (await import("../demo")).demoSnapshot;
});

const uninstalled: Agent = {
  id: "amp",
  name: "Amp",
  kind: "cli",
  state: "not_found",
  roots: [],
  surfaces: [],
  mcp_servers: 0,
  skills: 0,
  mcp_shared: 0,
  skills_shared: 0,
};

function render(snapshot = demoSnapshot(), selection: Selection = null) {
  return renderToString(
    createElement(Overview, {
      snapshot,
      selection,
      onSelect: noop,
      onToggleServer: noop,
      onRescan: noop,
      onNavigate: noop,
      onOpenHistory: noop,
      onSetIgnored: noop,
    }),
  );
}

describe("Overview mark grids", () => {
  it("shows agents as state-tinted tiles instead of the agent table", () => {
    const snapshot = demoSnapshot();
    snapshot.agents = [...snapshot.agents, uninstalled];
    const html = render(snapshot);
    expect(html).toContain("marktile installed");
    expect(html).toContain("marktile config_only");
    expect(html).not.toContain("<table");
  });

  it("explains the installed count with the present inventory, not the surface split", () => {
    const snapshot = demoSnapshot();
    // A CLI and a desktop surface can belong to one agent, so adding them is
    // not the inventory. Present is installed plus config only, the same set
    // the rail's Agents badge counts.
    snapshot.counters = { ...snapshot.counters, agents_cli: 24, agents_desktop: 21 };
    snapshot.agents = [...snapshot.agents, uninstalled];
    const html = render(snapshot);
    expect(html).toContain("of 7 present agents · 1 config only");
    expect(html).not.toContain("24 CLI");
    expect(html).not.toContain("21 desktop");
  });

  it("gives a not-installed agent no tile, only its legend count", () => {
    const snapshot = demoSnapshot();
    snapshot.agents = [...snapshot.agents, uninstalled];
    const html = render(snapshot);
    expect(html).not.toContain("marktile not_found");
    expect(html).not.toContain(">Amp<");
    expect(html).toContain("1<!-- --> <!-- -->not installed");
  });

  it("names each tile's state, so the colour is never the only signal", () => {
    const html = render();
    expect(html).toContain("Claude Code, Installed");
    expect(html).toContain("Poolside, Config only");
  });

  it("follows the agent tiles with one provider tile per endpoint", () => {
    const html = render();
    expect(html).toContain("marktile provider");
    expect(html).toContain(">OpenAI<");
    expect(html).toContain(">llama.cpp<");
  });

  it("marks the tile whose row is selected", () => {
    const html = render(demoSnapshot(), { kind: "agent", id: "claude" });
    expect(html).toContain('aria-current="true"');
  });

  it("leaves an ignored finding out of the list and states the count", () => {
    const html = render();
    expect(html).not.toContain("Cursor has no recorded sessions");
    expect(html).toContain("ignored · open Findings");
  });

  it("offers the Ignore action on its active findings", () => {
    const html = render();
    expect(html).toContain(">Ignore<");
  });
});
