import { createElement } from "react";
import { renderToString } from "react-dom/server";
import { beforeAll, describe, expect, it } from "vitest";
import type { Finding, Snapshot } from "../types";

const noop = () => {};

// finding-panel reaches the desktop bridge at import time.
let FindingPanel: typeof import("./finding-panel").FindingPanel;
let demoSnapshot: () => Snapshot;

beforeAll(async () => {
  (globalThis as { window?: unknown }).window = {};
  FindingPanel = (await import("./finding-panel")).FindingPanel;
  demoSnapshot = (await import("../demo")).demoSnapshot;
});

const finding = (over: Partial<Finding>): Finding => ({
  id: "F-0000b001",
  severity: "attention",
  kind: "mcp_divergent",
  category: "mcp",
  also_in: [],
  title: "context7 is defined differently across agents",
  detail: "Defined by claude, codex; differs in url.",
  evidence: { file: "~/.claude.json", line: 479, path: "/home/test/.claude.json" },
  target: null,
  agents: ["claude"],
  remediation: "Rewrite the entry in the shape its vendor documents.",
  ...over,
});

function render(findingRow: Finding, snapshot = demoSnapshot()) {
  return renderToString(
    createElement(FindingPanel, {
      snapshot,
      finding: findingRow,
      onSelect: noop,
      onNavigate: noop,
      onToggleServer: noop,
      onDeleteServer: noop,
      onSkillDelete: noop,
      onSkillUnlink: noop,
      onSetIgnored: noop,
    }),
  );
}

const context7 = {
  kind: "mcp_server" as const,
  agent: "claude",
  name: "context7",
  file: "~/.claude.json",
};

describe("FindingPanel write actions", () => {
  it("offers Disable and Remove for an enabled writable server", () => {
    const html = render(finding({ target: context7 }));
    expect(html).toContain("View details");
    expect(html).toContain("Disable");
    expect(html).toContain(">Remove<");
    expect(html).not.toContain(">Enable<");
  });

  it("offers Enable for a disabled server", () => {
    const html = render(
      finding({
        target: {
          kind: "mcp_server",
          agent: "cursor",
          name: "solidcraft",
          file: "~/.cursor/mcp.json",
        },
      }),
    );
    expect(html).toContain("Enable");
    expect(html).not.toContain(">Disable<");
  });

  it("hides the write buttons on a read-only row and names the app", () => {
    const snapshot = demoSnapshot();
    snapshot.mcp[0] = { ...snapshot.mcp[0], read_only: true, app: "Cherry Studio" };
    const html = render(finding({ target: context7 }), snapshot);
    expect(html).not.toContain("Disable");
    expect(html).not.toContain("Remove server");
    expect(html).toContain("Cherry Studio");
    expect(html).toContain("read-only");
  });

  it("hides the write buttons on a managed bundle and names the app", () => {
    const snapshot = demoSnapshot();
    snapshot.mcp[0] = { ...snapshot.mcp[0], managed: true };
    const html = render(finding({ target: context7 }), snapshot);
    expect(html).not.toContain("Disable");
    expect(html).not.toContain("Remove server");
    expect(html).toContain("bundle");
  });

  it("hides the write buttons on a shared, non-writable declaration", () => {
    const snapshot = demoSnapshot();
    snapshot.mcp[0] = { ...snapshot.mcp[0], writable: false, shared: true };
    const html = render(finding({ target: context7 }), snapshot);
    expect(html).not.toContain("Disable");
    expect(html).not.toContain("Remove server");
    expect(html).toContain("declares this server");
  });

  it("hides the write buttons when the server row is gone, and says so", () => {
    const html = render(
      finding({
        target: { ...context7, file: "~/.gone.json" },
      }),
    );
    expect(html).not.toContain("Disable");
    expect(html).not.toContain("Remove server");
    expect(html).toContain("no longer in the scan");
  });

  it("renders no write button for a file target", () => {
    const html = render(
      finding({ target: { kind: "file", path: "/home/test/.cursor/mcp.json" } }),
    );
    expect(html).not.toContain("Disable");
    expect(html).not.toContain("Remove server");
    expect(html).toContain("/home/test/.cursor/mcp.json");
  });
});

describe("FindingPanel ignore toggle", () => {
  it("offers Ignore finding on an active finding", () => {
    const html = render(finding({}));
    expect(html).toContain("Ignore finding");
    expect(html).not.toContain("Un-ignore finding");
  });

  it("shows the Ignored lamp and offers Un-ignore on an ignored finding", () => {
    const html = render(finding({ ignored: true }));
    expect(html).toContain(">Ignored<");
    expect(html).toContain("Un-ignore finding");
    expect(html).not.toContain(">Ignore finding<");
  });
});
