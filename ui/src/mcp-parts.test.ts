import { describe, expect, it } from "vitest";
import {
  divergenceFields,
  indexServers,
  portSelected,
  portState,
  portTarget,
} from "./mcp-parts";
import type { McpServer, Selection } from "./types";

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

describe("portTarget", () => {
  const first = server("github", "claude", "~/.claude.json");
  const second = server("github", "claude", "~/.claude/settings.json");

  it("is the first declaration without a selection", () => {
    expect(portTarget([first, second], undefined)).toBe(first);
  });
  it("keeps the selected file's declaration", () => {
    expect(portTarget([first, second], "~/.claude/settings.json")).toBe(second);
  });
  it("falls back to the first for a file that is gone", () => {
    expect(portTarget([first, second], "~/.gone.json")).toBe(first);
  });
  it("is undefined for a cell with no declaration", () => {
    expect(portTarget([], undefined)).toBeUndefined();
  });
});

describe("portState", () => {
  it("orders absent, disabled, divergent, wired", () => {
    expect(portState(undefined, false)).toBe("absent");
    const off = { ...server("github", "claude", "f"), enabled: false };
    expect(portState(off, true)).toBe("disabled");
    expect(portState(server("github", "claude", "f"), true)).toBe("divergent");
    expect(portState(server("github", "claude", "f"), false)).toBe("wired");
  });
});

describe("divergenceFields", () => {
  it("keeps the first row's fields per name and skips empty ones", () => {
    const a = { ...server("github", "claude", "f"), divergent: ["command"] };
    const b = { ...server("github", "codex", "g"), divergent: ["args"] };
    const c = server("other", "claude", "h");
    const map = divergenceFields([a, b, c]);
    expect(map.get("github")).toEqual(["command"]);
    expect(map.has("other")).toBe(false);
  });
});

describe("portSelected", () => {
  const row = server("github", "claude", "~/.claude.json");
  const picked = { kind: "server", name: "github", agent: "claude", file: "~/.claude.json" } as Selection;

  it("is true only for the exact declaration", () => {
    expect(portSelected(row, picked)).toBe(true);
    expect(portSelected(undefined, picked)).toBe(false);
    expect(portSelected(row, { ...picked, file: "~/.other.json" } as Selection)).toBe(false);
    expect(portSelected(row, null)).toBe(false);
  });
});
