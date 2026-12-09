import { describe, expect, it } from "vitest";
import { escapeAction, followView, jumpTo, moveIndex } from "./navigation";

describe("followView", () => {
  it("records the view a name click left", () => {
    expect(followView("overview", "skills", null)).toEqual({
      view: "skills",
      returnView: "overview",
    });
  });

  it("keeps the earlier return point when the click stays in the view", () => {
    expect(followView("skills", "skills", "overview")).toEqual({
      view: "skills",
      returnView: "overview",
    });
    expect(followView("skills", "skills", null)).toEqual({ view: "skills", returnView: null });
  });

  it("replaces the return point on a second jump", () => {
    expect(followView("agents", "mcp", "overview")).toEqual({
      view: "mcp",
      returnView: "agents",
    });
  });
});

describe("jumpTo", () => {
  it("clears the return point", () => {
    expect(jumpTo("findings")).toEqual({ view: "findings", returnView: null });
  });
});

describe("escapeAction", () => {
  it("closes the palette first, then the plan, then returns one level", () => {
    expect(escapeAction(true, true, "overview")).toEqual({ kind: "palette" });
    expect(escapeAction(false, true, "overview")).toEqual({ kind: "plan" });
    expect(escapeAction(false, false, "overview")).toEqual({ kind: "return", view: "overview" });
  });

  it("does nothing when there is nothing to close", () => {
    expect(escapeAction(false, false, null)).toBeNull();
  });
});

describe("moveIndex", () => {
  it("starts at the first row on j and the last on k", () => {
    expect(moveIndex(-1, 1, 3)).toBe(0);
    expect(moveIndex(-1, -1, 3)).toBe(2);
  });

  it("moves one row and clamps at both ends", () => {
    expect(moveIndex(0, 1, 3)).toBe(1);
    expect(moveIndex(2, 1, 3)).toBe(2);
    expect(moveIndex(0, -1, 3)).toBe(0);
  });

  it("stays empty when the table has no rows", () => {
    expect(moveIndex(-1, 1, 0)).toBe(-1);
    expect(moveIndex(2, 1, 0)).toBe(-1);
  });
});
