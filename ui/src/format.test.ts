import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { countWord, relativeTime, revealLabel, shortBinary } from "./format";

const NOW = new Date("2026-12-09T12:00:00.000Z").getTime();

beforeEach(() => {
  vi.setSystemTime(NOW);
});

afterEach(() => {
  vi.useRealTimers();
});

describe("revealLabel", () => {
  it("names Finder on macOS", () => {
    expect(revealLabel("MacIntel")).toBe("Reveal in Finder");
    expect(revealLabel("darwin")).toBe("Reveal in Finder");
  });

  it("names Explorer on Windows", () => {
    expect(revealLabel("Win32")).toBe("Show in Explorer");
    expect(revealLabel("Windows NT 10.0")).toBe("Show in Explorer");
  });

  it("names the folder on Linux and anything else", () => {
    expect(revealLabel("Linux x86_64")).toBe("Show in folder");
    expect(revealLabel("")).toBe("Show in folder");
  });
});

describe("shortBinary", () => {
  it("stops a macOS app at its bundle", () => {
    expect(shortBinary("/Applications/Augure.app/Contents/MacOS/Augure")).toBe(
      "/Applications/Augure.app",
    );
  });

  it("leaves a CLI binary and a Linux AppImage as they stand", () => {
    expect(shortBinary("/Users/u/.local/bin/agy")).toBe("/Users/u/.local/bin/agy");
    expect(shortBinary("/home/u/Applications/OpenCode.AppImage")).toBe(
      "/home/u/Applications/OpenCode.AppImage",
    );
  });
});

describe("countWord", () => {
  it("counts and pluralises", () => {
    expect(countWord(0, "plugin")).toBe("0 plugins");
    expect(countWord(1, "plugin")).toBe("1 plugin");
    expect(countWord(2, "plugin")).toBe("2 plugins");
  });

  it("says unknown rather than zero", () => {
    expect(countWord(null, "hook")).toBe("hooks unknown");
    expect(countWord(undefined, "hook")).toBe("hooks unknown");
  });
});

describe("relativeTime", () => {
  const ago = (ms: number) => new Date(NOW - ms).toISOString();

  it("says just now under five seconds", () => {
    expect(relativeTime(ago(0))).toBe("just now");
    expect(relativeTime(ago(4_000))).toBe("just now");
  });

  it("counts seconds", () => {
    expect(relativeTime(ago(5_000))).toBe("5s ago");
    expect(relativeTime(ago(59_000))).toBe("59s ago");
  });

  it("counts minutes, hours and days", () => {
    expect(relativeTime(ago(60_000))).toBe("1 min ago");
    expect(relativeTime(ago(3_600_000))).toBe("1 h ago");
    expect(relativeTime(ago(2 * 86_400_000))).toBe("2 d ago");
  });

  it("does not run backwards for a future stamp", () => {
    expect(relativeTime(ago(-60_000))).toBe("just now");
  });

  it("keeps an unreadable stamp as the text it is", () => {
    expect(relativeTime("not a date")).toBe("not a date");
  });
});


