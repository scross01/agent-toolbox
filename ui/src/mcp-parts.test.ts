import { describe, expect, it } from "vitest";
import { indexServers } from "./mcp-parts";
import type { McpServer } from "./types";

function server(name: string, agent: string, file: string): McpServer {
  return {
    name,
    agent,
    transport: "stdio",
    enabled: true,
    shared: false,
    writable: true,
    source: { file, line: null },
  } as unknown as McpServer;
}

describe("indexServers", () => {
  it("keeps every declaration of one pair in input order", () => {
    const first = server("github", "claude", "~/.claude.json");
    const second = server("github", "claude", "~/.claude/settings.json");
    const index = indexServers([first, second]);
    expect(index.get("github:claude")).toEqual([first, second]);
  });

  it("keeps the same name for another agent separate", () => {
    const claude = server("github", "claude", "~/.claude.json");
    const codex = server("github", "codex", "~/.codex/config.toml");
    const index = indexServers([claude, codex]);
    expect(index.get("github:claude")).toEqual([claude]);
    expect(index.get("github:codex")).toEqual([codex]);
  });

  it("answers an unknown pair with nothing", () => {
    const index = indexServers([server("github", "claude", "~/.claude.json")]);
    expect(index.get("github:nobody")).toBeUndefined();
  });

  it("indexes an empty list to an empty map", () => {
    expect(indexServers([]).size).toBe(0);
  });
});
