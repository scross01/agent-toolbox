import type { View } from "./types";

/// Every destination, in rail order. The rail, the breadcrumb, the command
/// palette and any jump list read this one list, so an entry cannot be added
/// to one of them and forgotten in another.
export const NAV: Array<{ view: View; label: string }> = [
  { view: "overview", label: "Overview" },
  { view: "agents", label: "Agents" },
  { view: "mcp", label: "MCP" },
  { view: "providers", label: "Providers" },
  { view: "skills", label: "Skills" },
  { view: "usage", label: "Usage" },
  { view: "findings", label: "Findings" },
];
