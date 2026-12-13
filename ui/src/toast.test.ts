import { describe, expect, it } from "vitest";
import { createElement } from "react";
import { renderToString } from "react-dom/server";
import { Toast } from "./toast";

const noop = () => {};

describe("Toast", () => {
  it("offers Undo only when the toast carries an applied plan", () => {
    const withUndo = renderToString(
      createElement(Toast, {
        toast: {
          text: "Applied skill.delete. Backup kept; you can undo this.",
          error: false,
          undo: { id: "plan-1", label: "skill.delete" },
        },
        onDismiss: noop,
        onUndo: noop,
      }),
    );
    expect(withUndo).toContain(">Undo<");

    const plain = renderToString(
      createElement(Toast, {
        toast: { text: "Nothing to undo", error: false },
        onDismiss: noop,
      }),
    );
    expect(plain).not.toContain(">Undo<");
  });
});
