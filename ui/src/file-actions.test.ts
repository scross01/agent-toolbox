import { afterEach, describe, expect, it, vi } from "vitest";
import { renderToString } from "react-dom/server";
import { createElement } from "react";
import { revealLabel } from "./format";

// The label desktop.ts picks from the same platform string, so the
// expectation holds on any OS the tests run on.
const REVEAL = revealLabel(navigator.platform || navigator.userAgent);

const FILE = "/home/test/.agents/skills/example";

// desktop.ts captures the shell invoke when it loads, so each scenario sets
// (or clears) the fake shell and re-imports the component fresh.
async function renderWithShell(shell: boolean) {
  vi.resetModules();
  (globalThis as { window?: unknown }).window = shell
    ? { __TAURI__: { core: { invoke: async () => undefined } } }
    : {};
  const { FileActions } = await import("./file-actions");
  return renderToString(
    createElement(FileActions, { file: FILE, onShow: () => {} }),
  );
}

afterEach(() => {
  delete (globalThis as { window?: unknown }).window;
  vi.resetModules();
});

describe("FileActions", () => {
  it("shows Show, Reveal and Edit inside the desktop shell", async () => {
    const html = await renderWithShell(true);
    expect(html).toContain("Show");
    expect(html).toContain(REVEAL);
    expect(html).toContain("Edit in file");
  });

  it("shows only Show in the browser build, where no invoke exists", async () => {
    const html = await renderWithShell(false);
    expect(html).toContain("Show");
    expect(html).not.toContain("Edit in file");
    expect(html).not.toContain("Reveal in Finder");
    expect(html).not.toContain("Show in folder");
    expect(html).not.toContain("Show in Explorer");
  });
});
