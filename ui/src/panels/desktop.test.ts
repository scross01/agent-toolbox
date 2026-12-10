import { afterEach, describe, expect, it, vi } from "vitest";

// desktop.ts captures the shell invoke when it loads, so each scenario sets
// the fake shell and re-imports the module fresh.
async function loadWithInvoke(invoke: (cmd: string, args?: unknown) => Promise<unknown>) {
  vi.resetModules();
  (globalThis as { window?: unknown }).window = { __TAURI__: { core: { invoke } } };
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
    expect(invoke).toHaveBeenCalledWith("reveal", {
      path: "/home/test/.agents/skills/example",
    });
    expect(invoke).toHaveBeenCalledWith("edit", {
      path: "/home/test/.agents/skills/example/SKILL.md",
    });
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
