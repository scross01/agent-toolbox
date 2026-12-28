import { describe, expect, it } from "vitest";
import {
  divergenceFields,
  indexServers,
  portSelected,
  portState,
  portTarget,
  serverRows,
} from "./mcp-parts";
import type { McpServer, Selection } from "./types";

function server(
  name: string,
  agent: string,
  file: string,
  id = `stdio:${name}`,
  displayName = name,
  subtitle = name,
): McpServer {
  return {
    name,
    id,
    display_name: displayName,
    subtitle,
    agent,
    transport: "stdio",
    enabled: true,
    shared: false,
    writable: true,
    source: { file, line: null },
  } as unknown as McpServer;
}

describe("indexServers", () => {
  it("keeps every declaration of one identity and agent in input order", () => {
    const first = server("github", "claude", "~/.claude.json");
    const second = server("github", "claude", "~/.claude/settings.json");
    const index = indexServers([first, second]);
    expect(index.get("stdio:github:claude")).toEqual([first, second]);
  });

  it("groups aliases with one identity under that id", () => {
    const alias = server("GitHub", "claude", "~/.claude.json", "remote:gh", "github");
    const other = server("github", "codex", "~/.codex/config.toml", "remote:gh", "github");
    const index = indexServers([alias, other]);
    expect(index.get("remote:gh:claude")).toEqual([alias]);
    expect(index.get("remote:gh:codex")).toEqual([other]);
  });

  it("keeps the same name for another agent separate", () => {
    const claude = server("github", "claude", "~/.claude.json");
    const codex = server("github", "codex", "~/.codex/config.toml");
    const index = indexServers([claude, codex]);
    expect(index.get("stdio:github:claude")).toEqual([claude]);
    expect(index.get("stdio:github:codex")).toEqual([codex]);
  });

  it("answers an unknown pair with nothing", () => {
    const index = indexServers([server("github", "claude", "~/.claude.json")]);
    expect(index.get("stdio:github:nobody")).toBeUndefined();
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
  it("keeps the selected name and file declaration", () => {
    expect(
      portTarget([first, second], { name: "github", file: "~/.claude/settings.json" }),
    ).toBe(second);
  });
  it("falls back to the first for a declaration that is gone", () => {
    expect(portTarget([first, second], { name: "github", file: "~/.gone.json" })).toBe(first);
    expect(
      portTarget([first, second], { name: "other", file: "~/.claude/settings.json" }),
    ).toBe(first);
  });
  it("is undefined for a cell with no declaration", () => {
    expect(portTarget([], undefined)).toBeUndefined();
  });
});

describe("serverRows", () => {
  it("returns one row per identity with the core display name and a stable sort", () => {
    const zeta = server("Zeta", "claude", "f", "remote:z", "zeta");
    const alpha = server("Alpha", "claude", "f", "remote:a", "alpha");
    const alias = server("Zeta", "codex", "g", "remote:z", "zeta");
    const rows = serverRows([zeta, alias, alpha]);
    expect(rows.map((row) => row.id)).toEqual(["remote:a", "remote:z"]);
    expect(rows.map((row) => row.displayName)).toEqual(["alpha", "zeta"]);
  });

  it("exposes the core subtitle only when two rows share a display name", () => {
    const remote = server("context7", "claude", "f", "remote:c", "context7", "mcp.context7.com/mcp");
    const local = server("context7", "mimocode", "g", "stdio:c", "context7", "npx @upstash/context7-mcp");
    const rows = serverRows([remote, local]);
    expect(rows.map((row) => row.subtitle)).toEqual([
      "mcp.context7.com/mcp",
      "npx @upstash/context7-mcp",
    ]);

    const unique = server("solo", "claude", "f", "remote:s", "solo", "example.com/mcp");
    expect(serverRows([unique])[0].subtitle).toBeUndefined();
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
  it("keys the first row's fields by identity and skips empty ones", () => {
    const a = { ...server("github", "claude", "f", "remote:gh"), divergent: ["command"] };
    const b = { ...server("github", "codex", "g", "remote:gh"), divergent: ["args"] };
    const c = server("other", "claude", "h", "remote:other");
    const map = divergenceFields([a, b, c]);
    expect(map.get("remote:gh")).toEqual(["command"]);
    expect(map.has("remote:other")).toBe(false);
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
