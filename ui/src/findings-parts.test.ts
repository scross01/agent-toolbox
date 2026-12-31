import { afterEach, describe, expect, it, vi } from "vitest";
import { renderToString } from "react-dom/server";
import { createElement } from "react";
import type { Finding, Skill } from "./types";

const SECRET: Finding = {
  id: "F-0000a001",
  severity: "blocker",
  concern: "credentials",
  kind: "secret_in_plaintext",
  category: "mcp",
  also_in: [],
  title: "example holds a plaintext credential",
  detail: "headers.Authorization in ~/.codex/config.toml.",
  evidence: { file: "~/.codex/config.toml", path: "/home/test/.codex/config.toml", line: 80 },
  target: { kind: "mcp_server", agent: "codex", name: "example", file: "~/.codex/config.toml" },
  agents: ["codex"],
};

// desktop.ts captures the shell invoke when it loads, so each scenario sets
// (or clears) the fake shell and re-imports the row fresh.
async function renderWithShell(shell: boolean) {
  vi.resetModules();
  (globalThis as { window?: unknown }).window = shell
    ? { __TAURI_INTERNALS__: {} }
    : {};
  const { FindingRow } = await import("./findings-parts");
  return renderToString(
    createElement(FindingRow, {
      finding: SECRET,
      selected: false,
      onSelect: () => {},
      onAction: () => {},
    }),
  );
}

afterEach(() => {
  delete (globalThis as { window?: unknown }).window;
  vi.resetModules();
});

const DRIFT: Finding = {
  id: "F-0000a002",
  severity: "attention",
  concern: "attention",
  kind: "skill_drift",
  category: "skill",
  also_in: [],
  title: "skill `example` has diverged across agents",
  detail: "2 distinct copies with different content.",
  evidence: { file: "/home/test/.agents/skills/example" },
  target: { kind: "skill", name: "example" },
  agents: ["claude", "codex"],
};

const INVALID: Finding = {
  id: "F-0000a003",
  severity: "attention",
  concern: "attention",
  kind: "invalid_frontmatter",
  category: "skill",
  also_in: [],
  title: "skill `example` has invalid frontmatter",
  detail: "missing name or description",
  evidence: { file: "/home/test/.agents/skills/example/SKILL.md", line: 1 },
  target: { kind: "skill", name: "example" },
};

async function renderRow(finding: Finding, withCompare: boolean, withIgnore = false) {
  vi.resetModules();
  (globalThis as { window?: unknown }).window = {};
  const { FindingRow } = await import("./findings-parts");
  return renderToString(
    createElement(FindingRow, {
      finding,
      selected: false,
      onSelect: () => {},
      onAction: () => {},
      ...(withCompare ? { onCompare: () => {} } : {}),
      ...(withIgnore ? { onSetIgnored: () => {} } : {}),
    }),
  );
}

describe("FindingRow compare and inspect actions", () => {
  it("offers View copies for drift when the skill can be opened", async () => {
    const html = await renderRow(DRIFT, true);
    expect(html).toContain("View copies");
    expect(html).not.toContain("Copy path");
  });

  it("falls back to Copy path for drift without one, never a dead action", async () => {
    const html = await renderRow(DRIFT, false);
    expect(html).toContain("Copy path");
    expect(html).not.toContain("View copies");
  });

  it("offers Inspect for a finding with no fix to copy", async () => {
    const html = await renderRow(INVALID, false);
    expect(html).toContain("Inspect");
  });
});

describe("FindingRow ignore action", () => {
  it("offers Ignore beside the kind action on an active finding", async () => {
    const html = await renderRow(DRIFT, false, true);
    expect(html).toContain(">Copy path<");
    expect(html).toContain(">Ignore<");
    expect(html).not.toContain(">Un-ignore<");
  });

  it("stamps an ignored finding and offers Un-ignore through the callback", async () => {
    const html = await renderRow({ ...DRIFT, ignored: true }, false, true);
    expect(html).toContain("IGNORED");
    expect(html).toContain("Ignored. ");
    expect(html).toContain(">Un-ignore<");
    // The toggle sits beside the kind action, it does not replace it.
    expect(html).toContain(">Copy path<");
  });

  it("shows no ignore toggle without the callback", async () => {
    const active = await renderRow(DRIFT, false);
    expect(active).not.toContain(">Ignore<");

    const ignored = await renderRow({ ...DRIFT, ignored: true }, false);
    expect(ignored).toContain("IGNORED");
    expect(ignored).toContain(">Copy path<");
    expect(ignored).not.toContain(">Un-ignore<");
  });
});

describe("openComparedSkill", () => {
  const skill: Skill = {
    name: "example",
    state: "drift",
    copies: [
      {
        dir: "/home/test/.agents/skills/example",
        real_path: "/home/test/.agents/skills/example",
        hash: "a", bytes: 0,
        agents: ["claude"],
        owners: [],
        is_symlink: false,
        valid: true,
        removable: true,
        place: "hub",
      },
    ],
    agents: ["claude"],
    owners: [],
    bytes: 1,
    lines: 1,
  };

  it("opens the skill the evidence names as one navigation block", async () => {
    (globalThis as { window?: unknown }).window = {};
    const { openComparedSkill } = await import("./findings-parts");
    const onNavigate = vi.fn();
    const fallback = vi.fn();
    openComparedSkill([skill], DRIFT, onNavigate, fallback);
    expect(onNavigate).toHaveBeenCalledWith("skills", { kind: "skill", name: "example" });
    expect(fallback).not.toHaveBeenCalled();
  });

  it("falls back when no scanned skill carries the evidence path", async () => {
    (globalThis as { window?: unknown }).window = {};
    const { openComparedSkill } = await import("./findings-parts");
    const onNavigate = vi.fn();
    const fallback = vi.fn();
    openComparedSkill([], DRIFT, onNavigate, fallback);
    expect(onNavigate).not.toHaveBeenCalled();
    expect(fallback).toHaveBeenCalledOnce();
  });
});

describe("FindingRow category label", () => {
  it("leads the path with the category word", async () => {
    const html = await renderRow(SECRET, false);
    expect(html).toContain("MCP");
    expect(html).toContain("~/.codex/config.toml");
  });

  it("counts a merged row's other surfaces, named in the title", async () => {
    const html = await renderRow({ ...SECRET, also_in: ["provider"] }, false);
    expect(html).toContain("+1");
    expect(html).toContain("also in Provider");
  });

  it("adds the category to the aria-label without dropping the agent names", async () => {
    const html = await renderRow(SECRET, false);
    expect(html).toContain("MCP. codex.");
    expect(html).toContain("~/.codex/config.toml");
  });
});

describe("targetKey and selectionForTarget", () => {
  const skill: Skill = {
    name: "example",
    state: "drift",
    copies: [
      {
        dir: "/home/test/.agents/skills/example",
        real_path: "/home/test/.agents/skills/example",
        hash: "a", bytes: 0,
        agents: ["claude"],
        owners: [],
        is_symlink: false,
        valid: true,
        removable: true,
        place: "hub",
      },
    ],
    agents: ["claude"],
    owners: [],
    bytes: 1,
    lines: 1,
  };

  it("keys every target shape explicitly", async () => {
    (globalThis as { window?: unknown }).window = {};
    const { targetKey } = await import("./findings-parts");
    expect(
      targetKey({
        kind: "mcp_server",
        agent: "codex",
        name: "example",
        file: "~/.codex/config.toml",
      }),
    ).toBe("mcp_server:codex:example:~/.codex/config.toml");
    expect(
      targetKey({
        kind: "mcp_server_overview",
        id: "remote:abc",
        name: "context7",
      }),
    ).toBe("mcp_server_overview:remote:abc");
    expect(targetKey({ kind: "skill", name: "example" })).toBe("skill:example");
    expect(targetKey(null)).toBe("");
  });

  it("maps a server target to its server selection", async () => {
    (globalThis as { window?: unknown }).window = {};
    const { selectionForTarget } = await import("./findings-parts");
    expect(
      selectionForTarget([], {
        kind: "mcp_server",
        agent: "codex",
        name: "example",
        file: "~/.codex/config.toml",
      }),
    ).toEqual({
      kind: "server",
      agent: "codex",
      name: "example",
      file: "~/.codex/config.toml",
    });
    expect(
      selectionForTarget([], {
        kind: "mcp_server_overview",
        id: "remote:abc",
        name: "context7",
      }),
    ).toEqual({ kind: "server_overview", id: "remote:abc" });
    expect(
      selectionForTarget([], { kind: "app_database", app: "Cherry Studio", path: "/x" }),
    ).toBeNull();
  });

  it("maps a skill copy to the skill that owns it, or to nothing", async () => {
    (globalThis as { window?: unknown }).window = {};
    const { selectionForTarget } = await import("./findings-parts");
    expect(
      selectionForTarget([skill], {
        kind: "skill_copy",
        path: "/home/test/.agents/skills/example",
      }),
    ).toEqual({ kind: "skill", name: "example" });
    expect(
      selectionForTarget([skill], { kind: "skill_copy", path: "/home/test/.agents/skills/gone" }),
    ).toBeNull();
  });
});

describe("FindingList old snapshot rows", () => {
  it("shows a row with no concern without inventing a group", async () => {
    vi.resetModules();
    (globalThis as { window?: unknown }).window = {};
    const { FindingList } = await import("./findings-parts");
    const old = { ...DRIFT, id: "F-old", concern: undefined } as unknown as Finding;
    const html = renderToString(
      createElement(FindingList, {
        findings: [old],
        selection: null,
        onSelect: () => {},
        onAction: () => {},
      }),
    );
    expect(html).toContain("skill `example` has diverged across agents");
    expect(html).not.toContain("Attention");
  });
});

describe("FindingRow secret action", () => {
  it("offers Open file inside the desktop shell", async () => {
    const html = await renderWithShell(true);
    expect(html).toContain("Open file");
    expect(html).not.toContain("Copy path");
  });

  it("offers Copy path, never a dead Open file, in the browser build", async () => {
    const html = await renderWithShell(false);
    expect(html).toContain("Copy path");
    expect(html).not.toContain("Open file");
  });
});
