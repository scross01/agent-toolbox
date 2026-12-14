import { describe, expect, it } from "vitest";
import fixture from "./snapshot.fixture.json";
import type {
  Agent,
  AgentUsage,
  BuiltInSkill,
  Counters,
  Finding,
  Hook,
  IgnoredFinding,
  InstallSource,
  McpServer,
  Plugin,
  Probe,
  Provenance,
  RootInfo,
  Skill,
  SkillCopy,
  Snapshot,
  SurfaceState,
  UnmappedHarness,
  UsageState,
} from "./types";

/// The same document the core writes, read by both sides:
/// `crates/atb-core/tests/snapshot_contract.rs` builds it and fails when the
/// Rust shape moves. Here the field names are held to `types.ts`, so a rename
/// on either side fails a check instead of drifting silently.
///
/// Regenerate after an intended model change:
/// `UPDATE_FIXTURE=1 cargo test -p atb-core --test snapshot_contract`
type Root = typeof fixture;
type AgentRow = Root["agents"][number];
type McpRow = Root["mcp"][number];
type SkillRow = Root["skills"][number];

/// Two types are equal when neither is assignable to the other in a way the
/// other cannot mirror. Field names only: the fixture's string literals are
/// widened by JSON, and the enum values are pinned by the Rust test.
type Equals<A, B> =
  (<T>() => T extends A ? 1 : 2) extends (<T>() => T extends B ? 1 : 2) ? true : false;
type Assert<T extends true> = T;

// One assertion per type, written out: a generic `SameKeys<T, U>` would be
// checked with `T` and `U` still unresolved, and TypeScript widens that to
// `boolean` instead of failing.
export type SnapshotKeys = Assert<Equals<keyof Snapshot, keyof Root>>;
export type CounterKeys = Assert<Equals<keyof Counters, keyof Root["counters"]>>;
/// Optionality is part of the contract: `keyof` alone cannot see `?`.
type OptionalKeys<T> = {
  [K in keyof T]-?: Record<never, never> extends Pick<T, K> ? K : never;
}[keyof T];
// `Snapshot` and `Agent` have deliberate optional fields (older snapshots and
// absent facts), so only `Counters` is compared.
export type CounterOptionality =
  Assert<Equals<OptionalKeys<Counters>, OptionalKeys<Root["counters"]>>>;
// `monitored` is the one field the interface adds after the scan: Agents View's
// provider list decides it (see `mergeUsage`), so it is not on the wire.
export type AgentKeys = Assert<Equals<keyof Agent, keyof AgentRow | "monitored">>;
export type SurfaceKeys = Assert<
  Equals<keyof SurfaceState, keyof AgentRow["surfaces"][number]>
>;
export type RootKeys = Assert<Equals<keyof RootInfo, keyof AgentRow["roots"][number]>>;
export type McpKeys = Assert<Equals<keyof McpServer, keyof McpRow>>;
export type ProvenanceKeys = Assert<Equals<keyof Provenance, keyof McpRow["source"]>>;
export type SkillKeys = Assert<Equals<keyof Skill, keyof SkillRow>>;
export type BuiltInKeys = Assert<
  Equals<keyof BuiltInSkill, keyof Root["built_in_skills"][number]>
>;
export type PluginKeys = Assert<Equals<keyof Plugin, keyof Root["plugins"][number]>>;
export type HookKeys = Assert<Equals<keyof Hook, keyof Root["hooks"][number]>>;
export type CopyKeys = Assert<Equals<keyof SkillCopy, keyof SkillRow["copies"][number]>>;
export type InstallKeys = Assert<
  Equals<keyof InstallSource, keyof SkillRow["installed_from"]>
>;
export type FindingKeys = Assert<Equals<keyof Finding, keyof Root["findings"][number]>>;
export type IgnoredKeys = Assert<
  Equals<keyof IgnoredFinding, keyof Root["ignored_findings"][number]>
>;
export type ProbeKeys = Assert<Equals<keyof Probe, keyof Root["probes"][number]>>;
export type UsageKeys = Assert<Equals<keyof UsageState, keyof Root["usage"]>>;
export type AgentUsageKeys = Assert<
  Equals<keyof AgentUsage, keyof Root["usage"]["by_agent"]["contract-agent"]>
>;
export type UnmappedKeys = Assert<
  Equals<keyof UnmappedHarness, keyof Root["usage"]["unmapped"][number]>
>;

const snapshot = fixture as unknown as Snapshot;

describe("the snapshot fixture", () => {
  it("carries the shape the core writes", () => {
    expect(snapshot.schema).toBe(1);
    expect(snapshot.agents[0].surfaces[0].state).toBe("installed");
    expect(snapshot.mcp[0].divergent).toContain("command");
    expect(snapshot.mcp[0].app).toBe("Contract App");
    expect(snapshot.mcp[0].managed).toBe(true);
    expect(snapshot.usage?.total_sessions).toBe(4);
  });
});
