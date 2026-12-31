import { describe, expect, it } from "vitest";
import fixture from "./vocabulary.fixture.json";
import {
  CONCERN_GLYPH,
  CONCERN_WORD,
  DIFFERENCE_WORD,
  SURFACE_STATE_WORD,
  SURFACE_WORD,
  TRANSPORT_WORD,
  shortBinary,
} from "./format";

/// The interface capitalises some words ("MCP", "CLI"); the core's label is
/// lowercase. Everything else must match exactly.
const lower = (table: Record<string, string>) =>
  Object.fromEntries(Object.entries(table).map(([key, value]) => [key, value.toLowerCase()]));

const labels = (table: Record<string, { label: string }>) =>
  Object.fromEntries(Object.entries(table).map(([key, value]) => [key, value.label]));

describe("the interface vocabulary matches the core's", () => {
  it("uses one glyph and word per concern", () => {
    expect(CONCERN_GLYPH).toEqual(
      Object.fromEntries(
        Object.entries(fixture.concern).map(([key, value]) => [key, value.glyph]),
      ),
    );
    expect(lower(CONCERN_WORD)).toEqual(labels(fixture.concern));
  });

  it("uses one word per enum variant", () => {
    expect(lower(SURFACE_WORD)).toEqual(labels(fixture.surface));
    expect(lower(TRANSPORT_WORD)).toEqual(labels(fixture.transport));
    expect(lower(DIFFERENCE_WORD)).toEqual(labels(fixture.difference));
    expect(lower(SURFACE_STATE_WORD)).toEqual(labels(fixture.install_state));
  });

  it("shortens a bundle path the same way", () => {
    for (const [path, value] of Object.entries(fixture.short_binary)) {
      expect(shortBinary(path)).toBe(value.label);
    }
  });
});
