import { afterEach, describe, expect, it, vi } from "vitest";

// desktop.ts captures the shell availability when it loads, so each scenario
// sets the fake shell and re-imports the module fresh. Tauri's invoke reads
// `window.__TAURI_INTERNALS__.invoke`.
async function loadWithInvoke(invoke: (cmd: string, args?: unknown) => Promise<unknown>) {
  vi.resetModules();
  (globalThis as { window?: unknown }).window = { __TAURI_INTERNALS__: { invoke } };
  return import("./desktop");
}

afterEach(() => {
  delete (globalThis as { window?: unknown }).window;
  vi.resetModules();
});

describe("openOnDisk", () => {
  it("passes the command and path to the shell invoke", async () => {
    const invoke = vi.fn(async () => undefined);
    const { openOnDisk } = await loadWithInvoke(invoke);
    await openOnDisk("reveal", "/home/test/.agents/skills/example");
    await openOnDisk("edit", "/home/test/.agents/skills/example/SKILL.md");
    // Tauri's invoke passes its options argument through, undefined here.
    expect(invoke).toHaveBeenCalledWith(
      "reveal",
      { path: "/home/test/.agents/skills/example" },
      undefined,
    );
    expect(invoke).toHaveBeenCalledWith(
      "edit",
      { path: "/home/test/.agents/skills/example/SKILL.md" },
      undefined,
    );
  });

  it("turns a shell refusal into an Error carrying its message", async () => {
    const invoke = vi.fn(async () => {
      throw { message: "/home/test/nope does not exist" };
    });
    const { openOnDisk } = await loadWithInvoke(invoke);
    await expect(openOnDisk("reveal", "/home/test/nope")).rejects.toThrow(
      "/home/test/nope does not exist",
    );
  });
});
