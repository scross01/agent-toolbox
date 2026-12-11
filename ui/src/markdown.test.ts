import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import { Markdown, tableAligns, tableCells } from "./markdown";

const render = (text: string) => renderToStaticMarkup(createElement(Markdown, { text }));

describe("tableCells", () => {
  it("drops the empty edge cells a leading and trailing pipe produce", () => {
    expect(tableCells("| a | b |")).toEqual(["a", "b"]);
    expect(tableCells("a | b")).toEqual(["a", "b"]);
  });

  it("keeps an escaped pipe inside its cell", () => {
    expect(tableCells("| a \\| b | c |")).toEqual(["a | b", "c"]);
  });
});

describe("tableAligns", () => {
  it("reads the alignment of each delimiter cell", () => {
    expect(tableAligns("|:--|:-:|--:|")).toEqual(["left", "center", "right"]);
    expect(tableAligns("| --- | --- |")).toEqual(["left", "left"]);
  });

  it("is null for a line that is not a delimiter", () => {
    expect(tableAligns("| a | b |")).toBeNull();
    expect(tableAligns("not a table")).toBeNull();
  });
});

describe("Markdown tables", () => {
  it("renders a header and one row per body line", () => {
    const html = render("| name | use |\n| --- | --- |\n| a | b |\n| c | d |");
    expect(html).toContain('<table class="md-table">');
    expect(html.match(/<th /g)).toHaveLength(2);
    expect(html.match(/<tr>/g)).toHaveLength(3);
    expect(html).toContain("name");
    expect(html).toContain("c");
  });

  it("applies the declared alignment to header and body cells", () => {
    const html = render("| l | c | r |\n|:--|:-:|--:|\n| 1 | 2 | 3 |");
    expect(html).toContain("md-align-left");
    expect(html).toContain("md-align-center");
    expect(html).toContain("md-align-right");
  });

  it("pads a short body row to the header cell count", () => {
    const html = render("| a | b |\n|---|---|\n| 1 |");
    expect(html.match(/<td /g)).toHaveLength(2);
  });

  it("leaves a pipe row without a delimiter as a paragraph", () => {
    const html = render("| a | b |\n| 1 | 2 |");
    expect(html).not.toContain("<table");
    expect(html).toContain("<p class=\"md-p\">");
  });

  it("does not make a table when the delimiter has another cell count", () => {
    const html = render("| a | b |\n| --- |\n| 1 | 2 |");
    expect(html).not.toContain("<table");
  });

  it("keeps a table inside a fenced code block as code", () => {
    const html = render("```\n| a | b |\n| --- | --- |\n```");
    expect(html).toContain("<pre");
    expect(html).toContain("| a | b |");
    expect(html).not.toContain("<table");
  });

  it("renders an escaped pipe as one cell", () => {
    const html = render("| a \\| b | c |\n|---|---|");
    expect(html.match(/<th /g)).toHaveLength(2);
    expect(html).toContain("a | b");
  });
});

describe("Markdown links", () => {
  it("refuses a javascript: target, keeping the label as text", () => {
    const html = render("[x](javascript:alert(1))");
    expect(html).not.toContain("href");
    expect(html).toContain(">x</span>");
  });

  it("keeps an https link, opened away from the app", () => {
    const html = render("[x](https://a.b)");
    expect(html).toContain('href="https://a.b"');
    expect(html).toContain('rel="noreferrer"');
  });
});
