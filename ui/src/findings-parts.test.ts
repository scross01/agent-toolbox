import { afterEach, describe, expect, it, vi } from "vitest";
import { renderToString } from "react-dom/server";
import { createElement } from "react";
import type { Finding, Skill } from "./types";

const SECRET: Finding = {
  id: "F-0000a001",
  severity: "blocker",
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
    ? { __TAURI__: { core: { invoke: async () => undefined } } }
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
  kind: "invalid_frontmatter",
  category: "skill",
  also_in: [],
  title: "skill `example` has invalid frontmatter",
  detail: "missing name or description",
  evidence: { file: "/home/test/.agents/skills/example/SKILL.md", line: 1 },
  target: { kind: "skill", name: "example" },
};

async function renderRow(finding: Finding, withCompare: boolean) {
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
    }),
  );
}

describe("FindingRow compare and inspect actions", () => {
  it("offers Open copies for drift when the skill can be opened", async () => {
    const html = await renderRow(DRIFT, true);
    expect(html).toContain("Open copies");
    expect(html).not.toContain("Copy path");
  });

  it("falls back to Copy path for drift without one, never a dead action", async () => {
    const html = await renderRow(DRIFT, false);
    expect(html).toContain("Copy path");
    expect(html).not.toContain("Open copies");
  });

  it("offers Inspect for a finding with no fix to copy", async () => {
    const html = await renderRow(INVALID, false);
    expect(html).toContain("Inspect");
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
        hash: "a",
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

  it("selects and navigates to the skill the evidence names", async () => {
    (globalThis as { window?: unknown }).window = {};
    const { openComparedSkill } = await import("./findings-parts");
    const onSelect = vi.fn();
    const onNavigate = vi.fn();
    const fallback = vi.fn();
    openComparedSkill([skill], DRIFT, onSelect, onNavigate, fallback);
    expect(onSelect).toHaveBeenCalledWith({ kind: "skill", name: "example" });
    expect(onNavigate).toHaveBeenCalledWith("skills");
    expect(fallback).not.toHaveBeenCalled();
  });

  it("falls back when no scanned skill carries the evidence path", async () => {
    (globalThis as { window?: unknown }).window = {};
    const { openComparedSkill } = await import("./findings-parts");
    const onSelect = vi.fn();
    const onNavigate = vi.fn();
    const fallback = vi.fn();
    openComparedSkill([], DRIFT, onSelect, onNavigate, fallback);
    expect(onSelect).not.toHaveBeenCalled();
    expect(onNavigate).not.toHaveBeenCalled();
    expect(fallback).toHaveBeenCalledOnce();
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
