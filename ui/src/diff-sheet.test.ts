import { describe, expect, it } from "vitest";
import { renderToString } from "react-dom/server";
import { createElement } from "react";
import { DiffSheet } from "./diff-sheet";
import type { Plan } from "./types";

function renderPlan(op: string): string {
  const plan: Plan = {
    id: "1",
    target: "/home/test/.agents/skills/example",
    op,
    diff: [{ kind: "remove", text: "/home/test/.agents/skills/example" }],
  };
  return renderToString(
    createElement(DiffSheet, {
      plan,
      busy: false,
      onClose: () => {},
      onApply: () => {},
    }),
  );
}

describe("DiffSheet footer", () => {
  it("says undo restores the symlink, not a file backup, for unlink", () => {
    const html = renderPlan("skill.unlink");
    expect(html).toContain("Only the symlink is removed");
    expect(html).toContain("the file it points to stays");
    expect(html).toContain("Undo restores the symlink");
    expect(html).not.toContain("A backup is written");
  });

  it("keeps the backup wording for other plans", () => {
    const html = renderPlan("mcp.delete");
    expect(html).toContain("A backup is written before the change");
    expect(html).toContain("restores it");
    expect(html).not.toContain("Undo restores the symlink");
  });
});
