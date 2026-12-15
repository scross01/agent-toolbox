import { describe, expect, it } from "vitest";
import { createElement } from "react";
import { renderToString } from "react-dom/server";
import { SnippetForms } from "./mono";
import type { NormalisedForms } from "./types";

const forms: NormalisedForms = {
  json: "json-marker",
  toml: "toml-marker",
  toml_array: "toml-array-marker",
  yaml: "yaml-marker",
};

describe("SnippetForms", () => {
  it("puts the normalised form above the native snippet and defaults to JSON", () => {
    const html = renderToString(
      createElement(SnippetForms, {
        snippet: "native text",
        normalised: forms,
        line: 3,
      }),
    );
    expect(html.indexOf("Normalised form")).toBeLessThan(
      html.indexOf("Native snippet"),
    );
    expect(html).toContain("json-marker");
    expect(html).not.toContain("toml-marker");
    expect(html).toContain('aria-pressed="true"');
    // The line number belongs to the native block only.
    expect(html).toContain('<span class="ln">3</span>');
  });

  it("offers one segment per rendered family and no switch for a single one", () => {
    const all = renderToString(
      createElement(SnippetForms, { snippet: "native", normalised: forms }),
    );
    expect(all.match(/class="format"/g)?.length).toBe(4);
    expect(all).toContain("TOML array");

    const one = renderToString(
      createElement(SnippetForms, {
        snippet: "native",
        normalised: { json: "only-json" },
      }),
    );
    expect(one).not.toContain('role="group"');
    expect(one).toContain("only-json");
  });

  it("keeps the block controls on the native snippet's header", () => {
    const html = renderToString(
      createElement(SnippetForms, {
        snippet: "native text",
        normalised: forms,
        nativeActions: createElement("button", { className: "btn" }, "Edit in file"),
      }),
    );
    expect(html.indexOf("Edit in file")).toBeGreaterThan(
      html.indexOf("Native snippet"),
    );
    expect(html.indexOf("Edit in file")).toBeLessThan(html.indexOf("native text"));
  });
});
