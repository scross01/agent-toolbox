import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import { HookList, PluginList } from "./extension-parts";
import type { Hook, Plugin } from "./types";

const plugin = (name: string, file: string, enabled?: boolean): Plugin => ({
  name,
  agent: "claude",
  enabled,
  source: { file },
  redacted: [],
});

const hook = (event: string, file: string, enabled?: boolean): Hook => ({
  agent: "claude",
  event,
  enabled,
  source: { file },
});

const copyButtons = (html: string) => html.split('class="copybtn"').length - 1;

describe("extension rows", () => {
  it("groups plugins by file, one heading per file", () => {
    const html = renderToStaticMarkup(
      createElement(PluginList, {
        entries: [
          plugin("alpha", "~/.claude/settings.json", true),
          plugin("beta", "~/.claude/settings.json", false),
          plugin("gamma", "~/.codex/config.toml"),
        ],
      }),
    );
    expect(copyButtons(html)).toBe(2);
    for (const name of ["alpha", "beta", "gamma"]) expect(html).toContain(name);
  });

  it("shows one file heading when every row shares a file", () => {
    const html = renderToStaticMarkup(
      createElement(PluginList, {
        entries: [
          plugin("alpha", "~/.claude/settings.json"),
          plugin("beta", "~/.claude/settings.json"),
        ],
      }),
    );
    expect(copyButtons(html)).toBe(1);
  });

  it("groups hooks by file and keeps the declared state", () => {
    const html = renderToStaticMarkup(
      createElement(HookList, {
        entries: [
          hook("SessionStart", "~/.claude/settings.json"),
          hook("Stop", "~/.claude/settings.json", false),
          hook("PreToolUse", "~/.gemini/config/hooks.json"),
        ],
      }),
    );
    expect(copyButtons(html)).toBe(2);
    expect(html).toContain("SessionStart");
    expect(html).toContain("Stop");
    expect(html).toContain("PreToolUse");
    expect(html).toContain("Off");
  });
});
