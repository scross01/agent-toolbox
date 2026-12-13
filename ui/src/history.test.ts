import { describe, expect, it } from "vitest";
import {
  INITIAL_NAV,
  back,
  canGoBack,
  canGoForward,
  forward,
  initialHistory,
  record,
  replacePresent,
  selectionKey,
  type NavState,
} from "./history";
import type { Selection } from "./types";

const nav = (over: Partial<NavState> = {}): NavState => ({ ...INITIAL_NAV, ...over });

const server: Selection = {
  kind: "server",
  agent: "codex",
  name: "context7",
  file: "~/.codex/config.toml",
};

describe("history", () => {
  it("reverses a block that changed both panels", () => {
    const start = initialHistory(nav());
    const block = nav({ view: "mcp", selection: server, inspectorOpen: true });
    const recorded = record(start, block);
    const moved = back(recorded);
    expect(moved.present).toEqual(start.present);
    expect(forward(moved).present).toEqual(block);
  });

  it("reverses only the side panel when only it changed", () => {
    const start = initialHistory(nav({ view: "findings" }));
    const recorded = record(start, nav({ view: "findings", selection: server }));
    const moved = back(recorded);
    expect(moved.present.view).toBe("findings");
    expect(moved.present.selection).toBeNull();
  });

  it("clears forward on a new navigation", () => {
    const h = back(record(initialHistory(nav()), nav({ view: "mcp" })));
    expect(canGoForward(h)).toBe(true);
    const next = record(h, nav({ view: "skills" }));
    expect(canGoForward(next)).toBe(false);
  });

  it("records a repeated navigation once", () => {
    const first = record(initialHistory(nav()), nav({ view: "mcp" }));
    expect(record(first, nav({ view: "mcp" }))).toBe(first);
    expect(first.past).toHaveLength(1);
  });

  it("drops the oldest entry at the cap", () => {
    let h = initialHistory(nav());
    for (const view of ["agents", "mcp", "providers", "skills"] as const) {
      h = record(h, nav({ view }), 3);
    }
    expect(h.past.map((entry) => entry.view)).toEqual(["agents", "mcp", "providers"]);
    expect(h.present.view).toBe("skills");
  });

  it("replaces the present without an entry", () => {
    const h = record(initialHistory(nav()), nav({ view: "mcp" }));
    const replaced = replacePresent(h, { ...h.present, selection: server });
    expect(replaced.past).toEqual(h.past);
    expect(replaced.future).toEqual(h.future);
    expect(replaced.present.selection).toEqual(server);
    expect(canGoBack(replaced)).toBe(canGoBack(h));
  });

  it("does nothing at the ends", () => {
    const h = initialHistory(nav());
    expect(back(h)).toBe(h);
    expect(forward(h)).toBe(h);
  });

  it("gives every selection variant its own key", () => {
    const selections: Selection[] = [
      null,
      { kind: "agent", id: "a" },
      { kind: "server", agent: "a", name: "n", file: "f" },
      { kind: "server_overview", name: "n" },
      { kind: "skill", name: "s" },
      { kind: "finding", id: "F-1" },
      { kind: "provider", key: "k" },
    ];
    const keys = selections.map(selectionKey);
    expect(new Set(keys).size).toBe(selections.length);
    // A separator inside one component cannot collide with the next.
    expect(selectionKey({ kind: "server", agent: "a:b", name: "c", file: "d" })).not.toBe(
      selectionKey({ kind: "server", agent: "a", name: "b:c", file: "d" }),
    );
  });
});
