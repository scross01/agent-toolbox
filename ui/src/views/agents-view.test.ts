import { describe, expect, it } from "vitest";
import { createElement } from "react";
import { renderToString } from "react-dom/server";
import { demoSnapshot } from "../demo";
import type { UsageState } from "../types";
import { AgentTable } from "./agents-view";

function render(usage: UsageState | undefined): string {
  const snapshot = demoSnapshot();
  return renderToString(
    createElement(AgentTable, {
      agents: snapshot.agents,
      selection: null,
      onSelect: () => {},
      usage,
    }),
  );
}

describe("agent table Sessions column", () => {
  it("is hidden when Agents View is unavailable", () => {
    expect(render({ available: false, cause: "not_installed", by_agent: {} })).not.toContain(
      ">Sessions<",
    );
  });

  it("is hidden when the snapshot carries no usage at all", () => {
    expect(render(undefined)).not.toContain(">Sessions<");
  });

  it("is shown when Agents View answered", () => {
    expect(render({ available: true, by_agent: {} })).toContain(">Sessions<");
  });
});
