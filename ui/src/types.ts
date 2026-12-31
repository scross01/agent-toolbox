export type Severity = "blocker" | "attention" | "note";

/** What a finding is about, assigned by the core beside severity. `broken`
 * and `credentials` are both `blocker` severity and exit 2. */
export type Concern = "broken" | "credentials" | "attention" | "note";

/** Mirrors `FindingKind` in the core; the Rust contract test
 * (crates/atb-core/tests/snapshot_contract.rs) is the source of truth. */
export type FindingKind =
  | "secret_in_plaintext"
  | "broken_symlink"
  | "skill_drift"
  | "skill_duplicate"
  | "skill_changed"
  | "invalid_frontmatter"
  | "mcp_divergent"
  | "config_unparseable"
  | "config_unreadable"
  | "config_unrecognised"
  | "unused_agent"
  | "path_absent"
  | "registry_unparseable"
  | "registry_entry_refused";

export type AgentKind = "cli" | "desktop" | "ide_extension";
export type InstallState = "installed" | "config_only" | "not_found";
export type Surface = "cli" | "desktop" | "ide";

export interface SurfaceState {
  surface: Surface;
  state: InstallState;
  binary?: string;
  app?: string;
  roots: RootInfo[];
}
export type Transport = "stdio" | "http" | "sse" | "in_process";
export type SkillState = "shared" | "duplicate" | "drift" | "single";

export interface Provenance {
  file: string;
  line?: number;
  /** Absolute form for the desktop opener; `file` is only a label. */
  path?: string;
}

export interface RootInfo {
  path: string;
  exists: boolean;
  label: string;
}

export type AgentRole = "harness" | "orchestrator";

export type HostState = "configured" | "capable";

/** One agent harness an orchestrator runs. */
export interface HostedAgent {
  /** Registry id of the hosted harness, e.g. `opencode`. */
  agent: string;
  state: HostState;
  /** File and optional line that names it; `configured` only. */
  source?: { file: string; line?: number; path?: string };
}

/** A count column an orchestrator has no own list for. */
export type CountColumn = "mcp" | "skills" | "providers" | "plugins" | "hooks";

export interface Agent {
  id: string;
  name: string;
  kind: AgentKind;
  /** A retired product: listed only while leftover configuration exists. */
  discontinued?: boolean;
  /** A row holds a harness role, an orchestrator role, or both. */
  roles?: AgentRole[];
  /**
   * Hosted harnesses this orchestrator runs. Absent for non-orchestrators and
   * for an orchestrator whose host source could not be read (unknown).
   */
  hosts?: HostedAgent[] | null;
  /** Columns where an orchestrator owns no list: show `—`, not `0`. */
  no_own_counts?: CountColumn[];
  state: InstallState;
  binary?: string;
  roots: RootInfo[];
  surfaces: SurfaceState[];
  /** `null` when a source that could declare servers could not be read. */
  mcp_servers: number | null;
  /**
   * Model-provider declarations this agent itself makes. Absent when this
   * build cannot query the agent's provider configuration, `null` when a
   * source could not be read. Never a guessed zero.
   */
  model_providers?: number | null;
  skills: number;
  /** `null` when a plugin source that could declare them could not be read. */
  plugins?: number | null;
  /** `null` when a hook source that could declare them could not be read. */
  hooks?: number | null;
  mcp_shared: number;
  skills_shared: number;
  last_used?: string;
  sessions?: number;
  tokens?: number;
  cost_usd?: number;
  /**
   * False when Agents View parses no provider for this agent: the Sessions
   * dash would read as "nothing recorded", which is a different fact.
   */
  monitored?: boolean;
}

export interface McpServer {
  name: string;
  /** Stable server identity computed by the core; groups aliases. */
  id: string;
  /** Canonical label for the identity group, chosen by the core. */
  display_name: string;
  /** Redaction-safe endpoint/command label for same-named rows. */
  subtitle: string;
  agent: string;
  /** Loaded from another vendor's file or a shared hub, not this agent's own. */
  shared?: boolean;
  transport: Transport;
  command?: string;
  args: string[];
  env: Record<string, string>;
  url?: string;
  headers: Record<string, string>;
  enabled: boolean;
  /** Config fields where another agent declares this server differently. */
  divergent?: string[];
  /** The app whose own database holds this row, when that is its source. */
  app?: string;
  source: Provenance;
  redacted: string[];
  /** Stored in the owning app's database: enable/disable happens inside that app. */
  read_only?: boolean;
  /**
   * The core says a toggle can be planned here: this agent's own file, in a
   * file the editor writes, under a key it can address. Shared rows, YAML and a
   * bare or nested server map are false.
   */
  writable: boolean;
  /**
   * The declaration as the file shows it, read and redacted by the core. A
   * database row carries the normalised form instead. The panel renders this
   * text; it never rebuilds a declaration from the fields beside it.
   */
  snippet: string;
  /**
   * The same declaration as the core understands it, rendered in every syntax
   * family the inspector can show, with the same fields marked redacted. `json`
   * is always present; a family the core could not render is absent. Absent as
   * a whole when `snippet` already is the normalised form, so the panel never
   * shows the same text twice.
   */
  normalised?: NormalisedForms;
}

/**
 * One normalised MCP declaration in each syntax family. The same value in all
 * of them: only the spelling changes, so the reader can compare it with the
 * native snippet in a syntax they know.
 */
export interface NormalisedForms {
  /** Pretty JSON. Always present: it renders every shape faithfully. */
  json: string;
  /** TOML as a named table (`[server]`). */
  toml?: string;
  /** TOML as an array of tables (`[[mcp_servers]]`, Vibe's shape). */
  toml_array?: string;
  /** YAML. */
  yaml?: string;
}

export type ProviderAuth = "oauth" | "api_key" | "env_key" | "command" | "none" | "unknown";

/** One agent's declaration of one model provider, normalised by the core. */
export interface ProviderDeclaration {
  /** Registry id of the agent that declares this provider. */
  agent: string;
  /** The provider's name or id as the agent declares it. */
  name: string;
  /** Normalised endpoint; absent when the agent names a built-in without one and no canonical endpoint is known. */
  endpoint?: string;
  auth: ProviderAuth;
  /** The environment variable the credential is read from, when named. */
  auth_ref?: string;
  /** True when this is the provider the agent is configured to use by default. */
  active?: boolean;
  /** The app's own on/off state, when it keeps one (Cherry Studio). */
  enabled?: boolean;
  /** True when the provider is declared in the agent's config; false when it
      appears only as an auth-store credential and is not selectable. */
  configured?: boolean;
  /** True when the declaration was read from a database (a vendor's
      sqlite/store) rather than a text file. */
  from_database?: boolean;
  source: Provenance;
  /** Credential fields redacted before serialising. */
  redacted?: string[];
  /** The declaration as the file shows it, redacted by the core. */
  snippet: string;
  /**
   * The declaration's normalised fields as JSON: what the core understood,
   * independent of the vendor's spelling. Credential fields are named in
   * `redacted`, never valued. Absent in an older snapshot.
   */
  normalised?: string;
}

/**
 * Every agent configured with one model provider. The normalised endpoint
 * is the unique identifier; a provider with no known endpoint groups under
 * its declared name and carries no `endpoint`.
 */
export interface ModelProvider {
  /** The group identity the core computed: the endpoint, or its builtin slug. */
  key: string;
  endpoint?: string;
  name: string;
  agents: string[];
  declarations?: ProviderDeclaration[];
}

interface SkillCopyBase {
  dir: string;
  real_path: string;
  hash: string;
  /** The real folder's size in bytes; absent when the walk failed, 0 for a broken link, shared by its links. */
  bytes?: number;
  agents: string[];
  owners: string[];
  is_symlink: boolean;
  valid: boolean;
  problem?: string;
  /** The frontmatter name disagrees with the directory; clients load and warn. */
  mismatch?: boolean;
  /** The owning app lists this skill as switched off in its own settings. */
  disabled?: boolean;
  /**
   * This exact path can be removed here: inside `$HOME`, and in the agent's own
   * configuration or the shared hub. False for another app's data or a
   * checkout, which the app reads but does not own.
   */
  removable: boolean;
}

/**
 * A skill copy exactly as the core reports it. The cases are disjoint on
 * purpose: a broken link has no content, so no place; a live copy always has
 * one. The demo snapshot is written against this type, so `npm run build` fails
 * if it keeps a field the model dropped or a broken link without `broken`.
 */
export type SkillCopy =
  | (SkillCopyBase & { broken: true; place?: never })
  | (SkillCopyBase & { broken?: false; place: "hub" | "config" | "outside" });

export type InstallCheck = "match" | "changed" | "unverified";

/**
 * A skill a vendor ships with its agent. Never counted as installed: it has no
 * state, no copy count and no place in the totals. It shares the skills table
 * with the installed rows, marked apart by its agent's built-in tint.
 */
export interface BuiltInSkill {
  name: string;
  description?: string;
  /** The agent whose installation carries it. */
  agent: string;
  /** The skill directory, as `~`-relative display text. */
  dir: string;
  /** The agent's own settings switch this built-in off; the row stays, muted. */
  disabled?: boolean;
  bytes: number;
  lines: number;
}

export interface Plugin {
  name: string;
  agent: string;
  /** The marketplace the entry came from, when its key names one. */
  marketplace?: string;
  /** Absent when the source does not say whether the agent loads it. */
  enabled?: boolean;
  source: Provenance;
  /** Field names whose value was redacted before serialising. */
  redacted: string[];
}

export interface Hook {
  agent: string;
  /** The vendor's event name, verbatim. */
  event: string;
  enabled?: boolean;
  source: Provenance;
}

export interface Skill {
  name: string;
  description?: string;
  state: SkillState;
  copies: SkillCopy[];
  agents: string[];
  /** Agents with a copy in their own directory; `agents` minus this reads in. */
  owners: string[];
  /** Agents whose settings switch this skill off, including a shared reader. */
  disabled_in?: string[];
  /** Where the install record says it came from; absent when nothing did. */
  installed_from?: InstallSource;
  /**
   * What the install record says about the files. Absent when there is no
   * record; `unverified` when the record holds no hash this build can check.
   */
  install_check?: InstallCheck;
  bytes: number;
  lines: number;
}

export type DifferenceKind = "content" | "line_endings" | "whitespace" | "mode" | "kind";

/** One skill compared with the upstream tree its install record names. */
export interface InstallVerification {
  name: string;
  dir: string;
  source: string;
  commit?: string;
  tree: string;
  state: "match" | "changed" | "unknown";
  reason?: string;
  compared: number;
  /**
   * Files that differ in a way that counts, plus missing and extra files. A
   * file that differs only in line endings or whitespace is listed but not
   * counted.
   */
  differing: number;
  /** One row per file, with every way it differs; never an empty list. */
  changed: { path: string; kinds: DifferenceKind[] }[];
  missing: string[];
  extra: string[];
  /**
   * Files whose bytes differ but whose line endings or whitespace were not
   * checked, because the request cap was reached. They are not counted as
   * changes.
   */
  unchecked?: string[];
}

export interface ManifestField {
  key: string;
  value: string;
}

/** What `npx skills add` recorded for a global install, when it recorded it. */
export interface InstallSource {
  source: string;
  commit?: string;
  skill_path?: string;
}

/** One skill's `SKILL.md`, read in the core and rendered here. */
export interface SkillManifest {
  file: string;
  name: string;
  fields: ManifestField[];
  body: string;
  installed_from?: InstallSource;
  /** The record's verdict, as in the panel: changed, unverified or match. */
  install_check?: InstallCheck;
  /** Set for a skill the agent ships: the registry id that carries it. */
  built_in?: { agent: string };
}

/** Which surface a finding belongs to, assigned by the core. */
export type FindingCategory = "agent" | "skill" | "mcp" | "provider" | "plugin" | "hook";

/** What a finding is about, in the form an action can use. */
export type FindingTarget =
  | { kind: "mcp_server"; agent: string; name: string; file: string }
  | { kind: "mcp_server_overview"; id: string; name: string }
  | { kind: "skill_copy"; path: string }
  | { kind: "skill"; name: string }
  | { kind: "agent"; id: string }
  | { kind: "app_database"; app: string; path: string }
  | { kind: "file"; path: string };

export interface Finding {
  /** Stable across rescans: the core hashes kind, file and line. */
  id: string;
  /** The user ignored it; it keeps its severity and leaves the active counts. */
  ignored?: boolean;
  severity: Severity;
  concern: Concern;
  kind: FindingKind;
  category: FindingCategory;
  /** Other surfaces that raised the same problem. */
  also_in: FindingCategory[];
  /** Registry ids of the agents this finding is about. */
  agents?: string[];
  title: string;
  detail: string;
  evidence: Provenance;
  target: FindingTarget | null;
  remediation?: string;
}

/** One entry in the user's ignore store: the finding it named when ignored. */
export interface IgnoredFinding {
  id: string;
  title: string;
  file: string;
}

/** One ignore toggle: the entry to save plus the state wanted. */
export type IgnoreRequest = IgnoredFinding & { ignored: boolean };

export type ProbeResult = "found" | "absent" | "unreadable";

export interface Probe {
  path: string;
  label: string;
  result: ProbeResult;
  detail?: string;
}

export interface Counters {
  agents: number;
  agents_installed: number;
  agents_cli: number;
  agents_desktop: number;
  /** Rows that hold the orchestrator role, pure or dual. */
  agents_orchestrators: number;
  mcp_servers: number;
  mcp_declarations: number;
  /** Distinct model providers, by normalised endpoint. */
  model_providers: number;
  /** Every agent's own provider declaration behind those providers. */
  provider_declarations: number;
  skills: number;
  findings: number;
  /** Ignored findings, outside `findings` and the concern counts. */
  ignored: number;
  broken: number;
  credentials: number;
  attention: number;
  notes: number;
}

export type UsageCause =
  | "not_installed"
  | "daemon_not_running"
  | "token_rejected"
  | "api_version_not_understood"
  | "timeout";

/** One agent's output tokens and cost over one trailing window. */
export interface UsageWindow {
  tokens?: number;
  cost_usd?: number;
}

/** Trailing-window usage summed in the core from the daily breakdowns. */
export interface UsageWindows {
  d7?: UsageWindow;
  d30?: UsageWindow;
  d365?: UsageWindow;
}

export interface AgentUsage {
  /** Absent when only the usage summary named the agent: the count is unknown. */
  sessions?: number;
  tokens?: number;
  cost_usd?: number;
  last_used?: string;
  /** Absent when the daemon's summary carries no daily breakdowns. */
  windows?: UsageWindows;
}

/** A harness Agents View names that matches no registry row. */
export interface UnmappedHarness {
  name: string;
  sessions: number;
  tokens?: number;
}

export interface UsageState {
  available: boolean;
  cause?: UsageCause;
  /** Fleet output tokens; summing rows understates it when agents are unpriced. */
  total_tokens?: number;
  /** Fleet sessions, only when every reported agent has a count. */
  total_sessions?: number;
  endpoint?: string;
  path?: string;
  detail?: string;
  /** Why session counts are unknown; absent when the agents list was read. */
  sessions_detail?: string;
  by_agent: Record<string, AgentUsage>;
  unmapped?: UnmappedHarness[];
  /** Registry ids Agents View parses; absent when the daemon did not say. */
  monitored?: string[];
}

export interface Snapshot {
  schema: number;
  generated_at: string;
  host: string;
  duration_ms: number;
  counters: Counters;
  agents: Agent[];
  mcp: McpServer[];
  /** Model providers grouped by normalised endpoint; absent in older snapshots. */
  providers?: ModelProvider[];
  skills: Skill[];
  /** Skills each vendor ships with its agent; never in `skills` or its counters. */
  built_in_skills: BuiltInSkill[];
  /** Every agent's own plugin declarations and installs; absent in old snapshots. */
  plugins?: Plugin[];
  /** Every agent's own hook declarations; absent in old snapshots. */
  hooks?: Hook[];
  findings: Finding[];
  /** Every ignore entry, including ones no finding matches any more. */
  ignored_findings?: IgnoredFinding[];
  probes: Probe[];
  /** Read with the scan; absent when a caller scanned without it. */
  usage?: UsageState;
}

export interface DiffLine {
  kind: "context" | "add" | "remove" | "skip";
  text: string;
  old_line?: number;
  new_line?: number;
}

export interface Plan {
  /** Plans stay in the Rust process; the UI only ever holds this handle. */
  id: string;
  target: string;
  op: string;
  diff: DiffLine[];
  redactions?: number;
}

/// One reversible write, as the core's journal stores it. `expected` is a
/// fingerprint of the bytes undo must replace: never render it.
export interface JournalEntry {
  id: string;
  at: string;
  target: string;
  backup: string;
  op: string;
  kind: "text" | "moved";
  expected?: string;
  state: "done" | "pending";
}

export type View = "overview" | "agents" | "mcp" | "providers" | "skills" | "usage" | "findings";

export type Selection =
  | { kind: "agent"; id: string }
  /// One agent's declaration of a server. `file` is part of the key: an agent
  /// can declare the same name in two files, and each row is its own target.
  | { kind: "server"; name: string; agent: string; file: string }
  /// A server as a whole: which agents have it, not one agent's config for it.
  | { kind: "server_overview"; id: string }
  | { kind: "skill"; name: string }
  /// A finding by the stable id the core assigns; an index would renumber on
  /// every rescan.
  | { kind: "finding"; id: string }
  /// A model provider as a whole, keyed by its normalised endpoint (or its
  /// declared name when no endpoint is known).
  | { kind: "provider"; key: string }
  | null;
