import { describe, expect, it, vi } from "vitest";
import { renderToString } from "react-dom/server";
import { createElement } from "react";
import type { SkillCopy } from "../types";

const HUB = "/home/test/.agents/skills/example";
const base = {
  real_path: HUB,
  hash: "abc", bytes: 0,
  valid: true,
  removable: true,
  is_symlink: false,
  place: "hub" as const,
};

function render(copies: SkillCopy[]) {
  return (async () => {
    vi.resetModules();
    (globalThis as { window?: unknown }).window = {};
    const { SkillPanel } = await import("./skill-panel");
    const { demoSnapshot } = await import("../demo");
    const snap = demoSnapshot();
    const skill = snap.skills.find((s) => s.name === "context7-mcp");
    if (!skill) throw new Error("demo skill missing");
    const withCopies = { ...skill, copies };
    return renderToString(
      createElement(SkillPanel, {
        snapshot: snap,
        skill: withCopies,
        onDelete: () => {},
        onUnlink: () => {},
        onNavigate: () => {},
        onViewManifest: () => {},
      }),
    );
  })();
}

describe("SkillPanel redundant symlink", () => {
  it("marks the symlink when an agent also reads the hub in place", async () => {
    const hub: SkillCopy = { ...base, dir: HUB, agents: ["claude"], owners: [] };
    const link: SkillCopy = {
      ...base,
      dir: "/home/test/.claude/skills/example",
      agents: ["claude"],
      owners: ["claude"],
      is_symlink: true,
    };
    const html = await render([hub, link]);
    expect(html).toContain("Read by");
    expect(html).not.toContain("In place for");
    expect(html).toContain("redundant symlink");
    expect(html).toContain("already reaches this file in place");
    // Focusable, so the highlight is reachable without a mouse.
    expect(html).toMatch(/<span[^>]*class="redundant"[^>]*tabindex="0"/);
  });

  it("does not mark it when the agent only has the symlink", async () => {
    const hub: SkillCopy = { ...base, dir: HUB, agents: ["codex"], owners: [] };
    const link: SkillCopy = {
      ...base,
      dir: "/home/test/.claude/skills/example",
      agents: ["claude"],
      owners: ["claude"],
      is_symlink: true,
    };
    const html = await render([hub, link]);
    expect(html).not.toContain("redundant symlink");
  });
});

describe("SkillPanel shared Read by", () => {
  it("lists only installed agents for a shared copy", async () => {
    // poolside is in the demo snapshot as config_only, not installed.
    const hub: SkillCopy = {
      ...base,
      dir: HUB,
      agents: ["claude", "poolside", "codex"],
      owners: [],
    };
    const html = await render([hub]);
    const readBy = html.slice(html.indexOf("Read by"));
    expect(readBy).toContain("Claude Code");
    expect(readBy).toContain("Codex");
    expect(readBy).not.toContain("Poolside");
  });
});
