import type { Finding, FindingCategory, IgnoredFinding, Severity, Snapshot } from "./types";

/// What the Findings page is narrowed to. Every field is presentation only:
/// it changes which rows are listed, never a counter, badge or exit code.
export interface FindingFilter {
  query: string;
  /// `false` lists the active findings, `true` the ignored ones.
  ignored: boolean;
  category: FindingCategory | null; // null = all
  severity: Severity | null; // null = all
}

export const NO_FILTER: FindingFilter = {
  query: "",
  ignored: false,
  category: null,
  severity: null,
};

export function filterActive(filter: FindingFilter): boolean {
  return (
    filter.query.trim() !== "" ||
    filter.ignored ||
    filter.category !== null ||
    filter.severity !== null
  );
}

/// The rows that match every active filter, in the core's order. Never
/// re-sorts: severity order is the core's, and the page renders this order.
export function filterFindings(findings: Finding[], filter: FindingFilter): Finding[] {
  const terms = filter.query
    .trim()
    .toLowerCase()
    .split(/\s+/)
    .filter(Boolean);
  return findings.filter((finding) => {
    // Status first: an ignore is user intent, and the ignored rows are their
    // own view rather than a severity or a category.
    if ((finding.ignored ?? false) !== filter.ignored) return false;
    if (filter.severity !== null && finding.severity !== filter.severity) return false;
    // A merged row belongs to every surface that raised it, not only its
    // primary one.
    if (
      filter.category !== null &&
      finding.category !== filter.category &&
      !finding.also_in.includes(filter.category)
    ) {
      return false;
    }
    if (terms.length === 0) return true;
    const haystack = [
      finding.title,
      finding.detail,
      finding.category,
      finding.evidence.file,
      ...(finding.agents ?? []),
      finding.remediation ?? "",
    ]
      .join(" ")
      .toLowerCase();
    return terms.every((term) => haystack.includes(term));
  });
}

/// Every ignore entry with the finding it names, or none when the scan no
/// longer has it. The store keeps stale entries so they can be un-ignored.
export function ignoredRows(snapshot: Snapshot): Array<{
  entry: IgnoredFinding;
  finding?: Finding;
}> {
  return (snapshot.ignored_findings ?? []).map((entry) => ({
    entry,
    finding: snapshot.findings.find((finding) => finding.id === entry.id),
  }));
}

const COMMANDS = new Set([
  "npx",
  "npm",
  "pnpm",
  "yarn",
  "bunx",
  "uvx",
  "uv",
  "pip",
  "cargo",
  "rm",
  "ln",
  "chmod",
  "git",
  "brew",
]);

/// Whether a remediation is a command to run (rendered as a MonoBlock) or
/// prose (rendered as text). Both are copied the same way.
export function isCommand(text: string): boolean {
  const first = text.trim().split(/\s+/)[0] ?? "";
  return COMMANDS.has(first);
}
