import { describe, expect, it } from "vitest";
import { reconcileSelection } from "./selection";
import type { Selection, Snapshot } from "./types";

/// One of each kind the selection can name, so a drop means the resolver looked
/// and did not find it rather than an empty fixture.
const snapshot: Snapshot = {
  schema: 1,
  generated_at: "2026-12-11T00:00:00Z",
  host: "test-host",
  duration_ms: 1,
  counters: {
    agents: 1,
    agents_installed: 1,
    agents_cli: 1,
    agents_desktop: 0,
    agents_orchestrators: 0,
    mcp_servers: 1,
    mcp_declarations: 1,
    model_providers: 1,
    provider_declarations: 1,
    skills: 1,
    findings: 1,
    ignored: 0,
    broken: 0,
    credentials: 0,
    attention: 0,
    notes: 0,
  },
  agents: [
    {
      id: "claude",
      name: "Claude Code",
      kind: "cli",
      state: "installed",
      roots: [],
      surfaces: [],
      mcp_servers: 1,
      skills: 1,
      mcp_shared: 0,
      skills_shared: 0,
    },
  ],
  mcp: [
    {
      name: "brave",
      id: "stdio:test-brave",
      display_name: "brave",
      subtitle: "brave",
      agent: "claude",
      transport: "stdio",
      args: ["search"],
      env: {},
      headers: {},
      enabled: true,
      source: { file: "~/.claude.json", line: 4 },
      redacted: [],
      writable: true,
      snippet: "{}",
    },
  ],
  providers: [
    {
      key: "https://api.example.com",
      endpoint: "https://api.example.com",
      name: "Example",
      agents: ["claude"],
    },
  ],
  skills: [
    {
      name: "notes",
      state: "single",
      copies: [],
      agents: ["claude"],
      owners: ["claude"],
      bytes: 10,
      lines: 1,
    },
  ],
  built_in_skills: [],
  findings: [
    {
      id: "F-0000abcd",
      severity: "note",
      concern: "note",
      kind: "path_absent",
      category: "agent",
      also_in: [],
      title: "A path is absent",
      detail: "detail",
      evidence: { file: "~/.missing" },
      target: null,
    },
  ],
  probes: [],
};

describe("reconcileSelection", () => {
  it("keeps a finding whose id survives a rescan, and drops a gone one", () => {
    const kept: Selection = { kind: "finding", id: "F-0000abcd" };
    expect(reconcileSelection(kept, snapshot)).toEqual(kept);
    expect(reconcileSelection({ kind: "finding", id: "F-gone" }, snapshot)).toBeNull();
  });

  it("keeps a server whose name, agent and file still exist", () => {
    const selection: Selection = {
      kind: "server",
      name: "brave",
      agent: "claude",
      file: "~/.claude.json",
    };
    expect(reconcileSelection(selection, snapshot)).toEqual(selection);
  });

  it("drops a server when the file it named changed", () => {
    const selection: Selection = {
      kind: "server",
      name: "brave",
      agent: "claude",
      file: "~/.other.json",
    };
    expect(reconcileSelection(selection, snapshot)).toBeNull();
  });

  it("keeps an agent, skill and provider that still exist, and drops absent ones", () => {
    const agent: Selection = { kind: "agent", id: "claude" };
    expect(reconcileSelection(agent, snapshot)).toEqual(agent);
    expect(reconcileSelection({ kind: "agent", id: "gone" }, snapshot)).toBeNull();

    const skill: Selection = { kind: "skill", name: "notes" };
    expect(reconcileSelection(skill, snapshot)).toEqual(skill);
    expect(reconcileSelection({ kind: "skill", name: "gone" }, snapshot)).toBeNull();

    const provider: Selection = { kind: "provider", key: "https://api.example.com" };
    expect(reconcileSelection(provider, snapshot)).toEqual(provider);
    expect(reconcileSelection({ kind: "provider", key: "https://gone" }, snapshot)).toBeNull();
  });

  it("keeps a server overview only while its identity exists", () => {
    const overview: Selection = { kind: "server_overview", id: "stdio:test-brave" };
    expect(reconcileSelection(overview, snapshot)).toEqual(overview);
    expect(
      reconcileSelection({ kind: "server_overview", id: "stdio:test-gone" }, snapshot),
    ).toBeNull();
  });

  it("keeps null null", () => {
    expect(reconcileSelection(null, snapshot)).toBeNull();
  });
});
