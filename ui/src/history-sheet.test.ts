import { describe, expect, it, vi } from "vitest";
import { createElement } from "react";
import { renderToString } from "react-dom/server";
import { JournalRows } from "./history-sheet";
import type { JournalEntry } from "./types";

const entry = (over: Partial<JournalEntry>): JournalEntry => ({
  id: "plan-1",
  at: "1700000000",
  target: "~/.claude.json",
  backup: "/home/test/.agent-toolbox/backups/a",
  op: "mcp.toggle",
  kind: "text",
  expected: "deadbeef",
  state: "done",
  ...over,
});

describe("JournalRows", () => {
  it("renders one Undo per done entry and none for a pending one", () => {
    const html = renderToString(
      createElement(JournalRows, {
        entries: [
          entry({ id: "old", target: "~/.old.json" }),
          entry({ id: "new", target: "~/.new.json", state: "pending" }),
        ],
        onUndo: vi.fn(),
      }),
    );
    expect(html.match(/>Undo</g)?.length).toBe(1);
    expect(html).toContain("incomplete");
  });

  it("lists the entries newest first and never renders the expected fingerprint", () => {
    const html = renderToString(
      createElement(JournalRows, {
        entries: [
          entry({ id: "old", target: "~/.old.json" }),
          entry({ id: "new", target: "~/.new.json" }),
        ],
        onUndo: vi.fn(),
      }),
    );
    expect(html.indexOf("~/.new.json")).toBeLessThan(html.indexOf("~/.old.json"));
    expect(html).not.toContain("deadbeef");
  });
});
