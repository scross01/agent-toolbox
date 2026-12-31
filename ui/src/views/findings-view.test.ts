import { createElement } from "react";
import { renderToString } from "react-dom/server";
import { beforeAll, describe, expect, it } from "vitest";
import type { Snapshot } from "../types";
import { NO_FILTER } from "../findings-filter";

const noop = () => {};

// Modules below reach `window` at import time (the desktop shell bridge).
let FindingsView: typeof import("./findings-view").FindingsView;
let FilterBar: typeof import("./findings-view").FilterBar;
let ActiveFilterLine: typeof import("./findings-view").ActiveFilterLine;
let IgnoredOrphans: typeof import("./findings-view").IgnoredOrphans;
let demoSnapshot: () => Snapshot;

beforeAll(async () => {
  (globalThis as { window?: unknown }).window = {};
  ({ FindingsView, FilterBar, ActiveFilterLine, IgnoredOrphans } = await import(
    "./findings-view"
  ));
  demoSnapshot = (await import("../demo")).demoSnapshot;
});

/// renderToString separates adjacent text nodes with `<!-- -->`; the words
/// are what a reader sees, so compare without them.
const text = (html: string) => html.replace(/<!-- -->/g, "");

function render(snapshot = demoSnapshot()) {
  return renderToString(
    createElement(FindingsView, {
      snapshot,
      selection: null,
      onSelect: noop,
      onToggleServer: noop,
      onRescan: noop,
      onNavigate: noop,
      onOpenHistory: noop,
      onSetIgnored: noop,
    }),
  );
}

describe("FindingsView", () => {
  it("keeps the concern groups, and no per-row concern word, with no filter", () => {
    const html = text(render());
    expect(html).toContain("Credentials · 1");
    expect(html).toContain("Attention · 2");
    expect(html).toContain("Note · 1");
    expect(html).not.toContain("Credentials: ");
    expect(html).not.toContain("Blocker");
  });

  it("renders the no-findings empty state for an empty snapshot", () => {
    const snapshot = demoSnapshot();
    snapshot.findings = [];
    snapshot.ignored_findings = [];
    const html = render(snapshot);
    expect(html).toContain("No findings");
    expect(html).not.toContain("Credentials");
  });

  it("keeps the page-head total unfiltered even when a filter is active", () => {
    const html = text(render());
    expect(html).toContain("4 active · 1 ignored");
  });

  it("keeps a stale ignore reachable when no finding is left", () => {
    const snapshot = demoSnapshot();
    snapshot.findings = [];
    snapshot.counters.findings = 0;
    snapshot.counters.ignored = 0;
    snapshot.ignored_findings = [
      { id: "F-gone", title: "an old finding", file: "~/.old/config.json" },
    ];

    // The store entry keeps the page off the empty state.
    const page = text(render(snapshot));
    expect(page).toContain("No active findings");
    expect(page).toContain("View ignored");

    // The Ignored view's markup names the entry by what was saved, so it can
    // be found and un-ignored after its finding is gone.
    const ignored = text(
      renderToString(
        createElement(IgnoredOrphans, {
          entries: snapshot.ignored_findings ?? [],
          onSetIgnored: noop,
        }),
      ),
    );
    expect(ignored).toContain("No longer in this scan");
    expect(ignored).toContain("an old finding");
    expect(ignored).toContain("~/.old/config.json");
    expect(ignored).toContain("Un-ignore");
    // Only the button acts; the row itself is not a control.
    expect(ignored).not.toContain('role="button"');
  });
});

describe("FilterBar", () => {
  it("marks the selected category and concern chips pressed", () => {
    const html = renderToString(
      createElement(FilterBar, {
        filter: { query: "", ignored: false, category: "mcp", concern: "broken" },
        onChange: noop,
      }),
    );
    expect(html).toContain('aria-pressed="true"');
    // One pressed chip in each group (Active, category, concern); the All
    // chips are unpressed.
    expect(html.match(/aria-pressed="true"/g)?.length).toBe(3);
    expect(html).toContain('aria-label="Filter by status"');
    expect(html).toContain('aria-label="Filter by category"');
    expect(html).toContain('aria-label="Filter by concern"');
  });
});

describe("ActiveFilterLine", () => {
  it("renders the narrowed count and every active word", () => {
    const html = renderToString(
      createElement(ActiveFilterLine, {
        filter: { query: "context7", ignored: false, category: "mcp", concern: "broken" },
        shown: 7,
        total: 42,
        onClear: noop,
      }),
    );
    expect(html).toContain("7");
    expect(html).toContain("42");
    expect(html).toContain("MCP");
    expect(html).toContain("Broken");
    expect(html).toContain("&quot;context7&quot;");
  });

  it("renders nothing when no filter is active", () => {
    const html = renderToString(
      createElement(ActiveFilterLine, {
        filter: NO_FILTER,
        shown: 4,
        total: 4,
        onClear: noop,
      }),
    );
    expect(html).toBe("");
  });
});
