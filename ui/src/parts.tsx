import { useEffect, useMemo, useRef, useState } from "react";
import { AgentMark } from "./agent-mark";
import type {
  Agent,
  Counters,
  DiffLine,
  Finding,
  InstallState,
  McpServer,
  Plan,
  Probe,
  Selection,
  Severity,
  Skill,
  SkillCopy,
  Snapshot,
  Transport,
  View,
} from "./types";

export function copyText(text: string) {
  if (navigator.clipboard?.writeText) {
    void navigator.clipboard.writeText(text);
    return;
  }
  const area = document.createElement("textarea");
  area.value = text;
  area.style.position = "fixed";
  area.style.opacity = "0";
  document.body.appendChild(area);
  area.select();
  document.execCommand("copy");
  area.remove();
}

function CopyIcon() {
  return (
    <svg
      width="12"
      height="12"
      viewBox="0 0 16 16"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.4"
      aria-hidden="true"
    >
      <rect x="5.5" y="5.5" width="8" height="8" rx="1.4" />
      <path d="M10.5 3.5H3.9c-.8 0-1.4.6-1.4 1.4v6.6" />
    </svg>
  );
}

function CopyPath({ text, label }: { text: string; label?: string }) {
  return (
    <button
      className="copybtn"
      onClick={() => copyText(text)}
      title={`Copy ${label ?? "path"}`}
      aria-label={`Copy ${label ?? "path"}`}
    >
      <CopyIcon />
    </button>
  );
}

/// One path with its own copy affordance, so a surface can offer several
/// without a row of buttons at the bottom of the inspector.
function PathLine({
  text,
  label,
  marker,
  tone,
}: {
  text: string;
  label: string;
  marker?: string;
  tone?: string;
}) {
  return (
    <span className="pathrow">
      <span className="value" style={{ flex: 1, minWidth: 0 }}>
        {marker ? <span style={{ color: tone }}>{marker} </span> : null}
        <span className="micro">{label}</span> {text}
      </span>
      <CopyPath text={text} label={label} />
    </span>
  );
}

const SYMLINK_KINDS = {
  hub: { tone: "installed", note: "Resolves into the shared ~/.agents skills directory." },
  config: { tone: "", note: "Resolves inside the agent's own configuration." },
  outside: {
    tone: "outside",
    note: "Resolves outside the agent's configuration — another app's data or a checkout.",
  },
} as const;

/// How a skill copy reaches its files. The core decides where the content sits
/// (`place`), so the CLI, the desktop app and this interface read one answer;
/// this only picks the word and tint. A real directory is a "File": teal in the
/// shared hub, grey in the agent's own config. A symlink is tinted by where it
/// points, per `SYMLINK_KINDS`; a link that cannot resolve is still a copy, and
/// says so in red.
function copyKind(copy: SkillCopy) {
  if (copy.broken) {
    return {
      word: "Symlink",
      tone: "broken",
      note: "The link target does not exist.",
    };
  }
  if (copy.is_symlink) {
    return { word: "Symlink", ...SYMLINK_KINDS[copy.place] };
  }
  return copy.place === "hub"
    ? { word: "File", tone: "installed", note: "A real directory inside the shared ~/.agents hub." }
    : { word: "File", tone: "", note: "A real directory in the agent's own config, not a link." };
}

/// Skill designations, problems first, so a narrow column leads with what needs
/// attention and the healthy states fall to the bottom.
const SKILL_STATE_ORDER = ["drift", "duplicate", "shared", "single"];

/// The vendor whose own database holds a finding's evidence, if any: those rows
/// cannot be edited from here, so the panel says where the change belongs. The
/// snapshot already carries it as the read-only server rows read from that file.
function appDatabaseFor(snapshot: Snapshot, file: string): string | null {
  const server = snapshot.mcp.find((entry) => entry.read_only && entry.source.file === file);
  if (!server) return null;
  return snapshot.agents.find((agent) => agent.id === server.agent)?.name ?? server.agent;
}

/// A path short enough for the inspector column: app-support boilerplate is
/// collapsed, and a skill shows the directory it sits in (its name is already
/// on the line above) while an MCP server shows the file it came from.
function shortPath(path: string, kind: "file" | "dir") {
  const cut = path.lastIndexOf("/");
  const base = kind === "dir" && cut > 0 ? path.slice(0, cut) : path;
  return base.replace(/^~\/Library\/Application Support\//, "~/…/");
}

/// Skills as one flat list, problems first. Each row carries its own state word,
/// so a drift or duplicate is labelled where it is rather than under a group
/// heading, and the copy label is short enough ("File", "Symlink") for both
/// stamps to sit on the line.
function SkillList({
  entries,
  agentId,
  appName,
}: {
  entries: Skill[];
  agentId: string;
  appName: string;
}) {
  const rows = useMemo(() => {
    const rank = (state: string) => {
      const i = SKILL_STATE_ORDER.indexOf(state);
      return i === -1 ? SKILL_STATE_ORDER.length : i;
    };
    return [...entries].sort(
      (a, b) => rank(a.state) - rank(b.state) || a.name.localeCompare(b.name),
    );
  }, [entries]);

  return (
    <>
      {rows.map((entry) => {
        // One rule with the reach strip: owned, then shared, then borrowed.
        const copy = reachFor(entry.copies ?? [], agentId)?.copy;
        const kind = copy ? copyKind(copy) : null;
        // The app can switch a skill off without removing it: the copy stays on
        // disk, so the row says so rather than letting the list imply it loads.
        const off = (entry.disabled_in ?? []).includes(agentId);
        const flag =
          entry.state === "drift"
            ? { word: "Drift", glyph: "⚠" }
            : entry.state === "duplicate"
              ? { word: "Duplicate", glyph: "◐" }
              : null;
        return (
          <span className="inspectrow" key={entry.name}>
            <span className="inspecttop">
              <span className="listname">{entry.name}</span>
              {flag ? (
                <span className="stamp attention">
                  <span className="glyph" aria-hidden="true">
                    {flag.glyph}
                  </span>
                  {flag.word}
                </span>
              ) : null}
              {kind ? (
                <span className={`stamp ${kind.tone}`} title={`${kind.note} ${copy?.real_path}`}>
                  {kind.word}
                </span>
              ) : (
                <span className="stamp">link</span>
              )}
              {off ? (
                <span
                  className="stamp off"
                  title={`switched off in ${appName}; the copy stays installed`}
                  aria-label={`switched off in ${appName}`}
                >
                  off
                </span>
              ) : null}
              <NameMismatch skill={entry} />
            </span>
            {copy ? (
              <span className="inspectpath" title={copy.dir}>
                {shortPath(copy.dir, "dir")}
              </span>
            ) : null}
          </span>
        );
      })}
    </>
  );
}

/// The state word for a skill, shared by the table row and the inspector so the
/// two cannot disagree. An invalid copy wins: without a description the skill
/// cannot load, so a drift or duplicate verdict is beside the point. A name
/// that disagrees with its directory still loads, and leaves the state alone.
export function SkillStateLamp({ skill }: { skill: Skill }) {
  if ((skill.copies ?? []).some((copy) => !copy.valid)) {
    return (
      <Lamp tone="broken" glyph="✕">
        Broken
      </Lamp>
    );
  }
  if (skill.state === "drift") {
    return (
      <Lamp tone="attention" glyph="⚠">
        Drift
      </Lamp>
    );
  }
  if (skill.state === "duplicate") {
    return (
      <Lamp tone="attention" glyph="◐">
        Duplicate
      </Lamp>
    );
  }
  return (
    <Lamp tone="ok" glyph="●">
      {skill.state === "shared" ? "Shared" : "Single"}
    </Lamp>
  );
}

/// A skill whose frontmatter name and directory disagree. The spec forbids it,
/// but clients load the skill and warn, so this is a muted marker beside the
/// name rather than a lamp that overrides the state.
export function NameMismatch({ skill }: { skill: Skill }) {
  const copy = (skill.copies ?? []).find((entry) => entry.mismatch);
  if (!copy) return null;
  return (
    <span className="mismatch" title={copy.problem}>
      name ≠ dir
    </span>
  );
}

/// MCP servers use the same two-line rows as skills. The state is the group
/// heading (a disabled server is not an error, just off), which leaves the row
/// free for the name, the transport and the file it came from.
function McpGroups({ entries }: { entries: McpServer[] }) {
  const groups = useMemo(() => {
    const by = new Map<boolean, McpServer[]>();
    for (const entry of entries) {
      const list = by.get(entry.enabled) ?? [];
      list.push(entry);
      by.set(entry.enabled, list);
    }
    return [...by.entries()]
      .sort((a, b) => Number(b[0]) - Number(a[0]))
      .map(([enabled, rows]) => ({
        enabled,
        rows: [...rows].sort(
          (a, b) => a.name.localeCompare(b.name) || a.source.file.localeCompare(b.source.file),
        ),
      }));
  }, [entries]);

  return (
    <>
      {groups.map((group) => (
        <div className="inspectgroup" key={String(group.enabled)}>
          <span className="inspectgroup-head">
            <span
              className="statekey"
              style={{
                background: group.enabled ? "var(--lamp-ok)" : "var(--lamp-disabled)",
              }}
            />
            <span className="micro">{group.enabled ? "enabled" : "disabled"}</span>
            <span className="micro dim">{group.rows.length}</span>
          </span>
          {group.rows.map((mcp) => (
            <span className="inspectrow" key={`${mcp.name}:${mcp.source.file}`}>
              <span className="inspecttop">
                <span className="listname">{mcp.name}</span>
                <span className="micro dim">{TRANSPORT_WORD[mcp.transport]}</span>
              </span>
              <span className="inspectpath" title={mcp.source.file}>
                {shortPath(mcp.source.file, "file")}
              </span>
            </span>
          ))}
        </div>
      ))}
    </>
  );
}

const TRANSPORT_WORD: Record<Transport, string> = {
  stdio: "stdio",
  http: "http",
  sse: "sse",
  in_process: "in-process",
};

const SURFACE_WORD: Record<"cli" | "desktop" | "ide", string> = {
  cli: "CLI",
  desktop: "Desktop",
  ide: "IDE",
};

const SURFACE_STATE_WORD: Record<InstallState, string> = {
  installed: "installed",
  config_only: "config only",
  not_found: "not found",
};

export function relativeTime(iso: string): string {
  const then = new Date(iso).getTime();
  if (Number.isNaN(then)) return "just now";
  const seconds = Math.max(0, Math.round((Date.now() - then) / 1000));
  if (seconds < 5) return "just now";
  if (seconds < 60) return `${seconds}s ago`;
  const minutes = Math.round(seconds / 60);
  if (minutes < 60) return `${minutes} min ago`;
  const hours = Math.round(minutes / 60);
  if (hours < 24) return `${hours} h ago`;
  return `${Math.round(hours / 24)} d ago`;
}

export function shortName(agent: Agent | string): string {
  const name = typeof agent === "string" ? agent : agent.name;
  const words = name.split(/[\s_-]+/).filter(Boolean);
  if (words.length >= 2) return (words[0][0] + words[1][0]).toUpperCase();
  return name.slice(0, 2).toUpperCase();
}

export function glyphFor(agent: Agent | string): string {
  const name = typeof agent === "string" ? agent : agent.name;
  const words = name.split(/\s+/).filter(Boolean);
  return words.length > 1 ? (words[0][0] + words[1][0]).toUpperCase() : name.slice(0, 2).toUpperCase();
}

/* ---------- lamps and stamps ---------- */

type Tone = "ok" | "attention" | "broken" | "faint";

export function Lamp({ tone, glyph, children }: { tone: Tone; glyph: string; children: React.ReactNode }) {
  return (
    <span className={`lamp ${tone}`}>
      <span className="dot" aria-hidden="true">
        {glyph}
      </span>
      {children}
    </span>
  );
}

const STATE_COPY: Record<InstallState, { tone: Tone; glyph: string; word: string }> = {
  installed: { tone: "ok", glyph: "●", word: "Installed" },
  config_only: { tone: "attention", glyph: "◐", word: "Config only" },
  not_found: { tone: "faint", glyph: "○", word: "Not found" },
};

export function StateLamp({ state }: { state: InstallState }) {
  const copy = STATE_COPY[state] ?? STATE_COPY.not_found;
  return (
    <Lamp tone={copy.tone} glyph={copy.glyph}>
      {copy.word}
    </Lamp>
  );
}

export function Stamp({ state }: { state: InstallState }) {
  const word = state === "config_only" ? "Config only" : state === "installed" ? "Installed" : "Not found";
  return <span className={`stamp ${state}`}>{word}</span>;
}

/* ---------- state strip ---------- */

export function StateStrip({ counters }: { counters: Counters }) {
  const items = [
    {
      label: "Agents",
      value: String(counters.agents_installed),
      note: `of ${counters.agents} scanned agents · ${counters.agents_cli} CLI · ${counters.agents_desktop} desktop`,
      className: "",
    },
    {
      label: "MCP servers",
      value: String(counters.mcp_servers),
      note: `${counters.mcp_declarations} declarations across agents`,
      className: "",
    },
    { label: "Skills", value: String(counters.skills), note: "distinct names", className: "" },
    {
      label: "Findings",
      value: String(counters.findings),
      note: `${counters.blockers} blocker · ${counters.attention} attention`,
      className: counters.blockers > 0 ? "broken" : counters.attention > 0 ? "attention" : "",
    },
  ];
  return (
    <div className="state-strip">
      {items.map((item) => (
        <div className="counter" key={item.label}>
          <span className="micro">{item.label}</span>
          <span className={`num ${item.className}`}>{item.value}</span>
          <span className="micro" style={{ color: "var(--ink-faint)" }}>
            {item.note}
          </span>
        </div>
      ))}
    </div>
  );
}

/* ---------- findings ---------- */

const SEVERITY_GLYPH: Record<Severity, string> = { blocker: "✕", attention: "⚠", note: "○" };
const SEVERITY_WORD: Record<Severity, string> = { blocker: "Blocker", attention: "Attention", note: "Note" };

export function FindingRow({
  finding,
  agents,
  index,
  selected,
  onSelect,
  onAction,
  showSeverityWord,
}: {
  finding: Finding;
  agents?: Agent[];
  index: number;
  selected: boolean;
  onSelect: () => void;
  onAction: () => void;
  showSeverityWord?: boolean;
}) {
  const agentNames = (finding.agents ?? [])
    .map((id) => agents?.find((agent) => agent.id === id)?.name ?? id)
    .join(", ");
  const action =
    finding.kind === "secret_in_plaintext"
      ? "Open file"
      : finding.kind === "broken_symlink"
        ? "Copy fix"
        : finding.kind === "skill_drift" || finding.kind === "skill_duplicate"
          ? "Compare"
          : finding.remediation
            ? "Copy fix"
            : "Inspect";
  // A row that contains an action cannot itself be a button: nested buttons are
  // invalid HTML and fire twice. The row is a keyed div, the action a real one.
  return (
    <div
      className={`finding sev-${finding.severity} ${selected ? "selected" : ""}`}
      role="button"
      tabIndex={0}
      onClick={onSelect}
      onKeyDown={(event) => {
        if (event.key === "Enter" || event.key === " ") {
          event.preventDefault();
          onSelect();
        }
      }}
      aria-label={`${showSeverityWord ? SEVERITY_WORD[finding.severity] + ": " : ""}${finding.title}. ${
        agentNames ? `${agentNames}. ` : ""
      }${finding.evidence.file}`}
    >
      <span className="glyph" aria-hidden="true">
        {SEVERITY_GLYPH[finding.severity]}
      </span>
      <span className="titlerow">
        <span className="title">{finding.title}</span>
        {finding.agents?.length ? (
          <span className="finding-agents" title={agentNames}>
            {finding.agents.slice(0, 6).map((id) => (
              <AgentMark
                key={id}
                id={id}
                size={12}
                title={agents?.find((agent) => agent.id === id)?.name ?? id}
              />
            ))}
            {finding.agents.length > 6 ? (
              <span className="micro finding-more">+{finding.agents.length - 6}</span>
            ) : null}
          </span>
        ) : null}
      </span>
      <span className="path">
        {finding.evidence.file}
        {finding.evidence.line ? `:${finding.evidence.line}` : ""}
      </span>
      <button
        type="button"
        className="action"
        onClick={(event) => {
          event.stopPropagation();
          onAction();
        }}
      >
        {action}
      </button>
    </div>
  );
}

/// The full findings array plus a display limit: callers must never slice, or a
/// selection index would be relative to the truncation. Indices stay global.
export function FindingList({
  findings,
  agents,
  selection,
  onSelect,
  onAction,
  showSeverity,
  totals,
  limit,
}: {
  findings: Finding[];
  agents?: Agent[];
  selection: Selection;
  onSelect: (index: number) => void;
  onAction: (finding: Finding) => void;
  showSeverity?: boolean;
  /** True group sizes when this list is a truncation of the full set. */
  totals?: Partial<Record<Severity, number>>;
  /** Rows to show; the array itself stays complete. */
  limit?: number;
}) {
  const shown = limit === undefined ? findings : findings.slice(0, limit);
  const groups: Array<{ severity: Severity; label: string }> = [
    { severity: "blocker", label: "Blockers" },
    { severity: "attention", label: "Attention" },
    { severity: "note", label: "Notes" },
  ];
  return (
    <div>
      {groups.map(({ severity, label }) => {
        const group = shown.filter((f) => f.severity === severity);
        const total = totals?.[severity] ?? group.length;
        if (total === 0) return null;
        return (
          <div className="finding-group" key={severity}>
            <div className="section-head" style={{ marginBottom: 4 }}>
              <span className="title">
                {label} · {total}
              </span>
              {group.length < total ? (
                <span className="micro" style={{ marginLeft: "auto", color: "var(--ink-faint)" }}>
                  showing {group.length}
                </span>
              ) : null}
            </div>
            {group.map((finding) => {
              const index = findings.indexOf(finding);
              return (
                <FindingRow
                  key={`${finding.kind}-${finding.evidence.file}-${index}`}
                  finding={finding}
                  agents={agents}
                  index={index}
                  selected={selection?.kind === "finding" && selection.index === index}
                  onSelect={() => onSelect(index)}
                  onAction={() => onAction(finding)}
                  showSeverityWord={showSeverity}
                />
              );
            })}
          </div>
        );
      })}
    </div>
  );
}

/* ---------- mono ---------- */

export function MonoBlock({ text, lines }: { text: string; lines?: boolean }) {
  const [copied, setCopied] = useState(false);
  return (
    <div className="mono-block">
      <button
        className="copy"
        onClick={() => {
          copyText(text);
          setCopied(true);
          setTimeout(() => setCopied(false), 1200);
        }}
      >
        {copied ? "Copied" : "Copy"}
      </button>
      {text.split("\n").map((line, index) => (
        <div key={index}>
          {lines ? <span className="ln">{index + 1}</span> : null}
          {line || " "}
        </div>
      ))}
    </div>
  );
}

/* ---------- reach strip ---------- */

/// How one agent reaches a skill: through the global shared directory, through
/// another vendor's directory it also reads, or through its own entry as a
/// symlink or a real copy. An owned entry is the agent's own statement, so it
/// wins over a copy the agent merely reads.
type ReachKind = "global" | "inherited" | "symlink" | "copy";

const REACH_WORD: Record<ReachKind, string> = {
  global: "global shared directory",
  inherited: "read from another agent's directory",
  symlink: "local symlink",
  copy: "local copy",
};

/// The one copy an agent is said to reach a skill through, used by both the
/// agent panel's "Also reads" rows and the reach strip so the two cannot name
/// different files for the same agent. An owned entry wins; then a shared
/// directory the agent reads, preferring the ~/.agents hub; and only then a
/// directory that belongs to another vendor.
export function reachFor(
  copies: SkillCopy[],
  agentId: string,
): { copy: SkillCopy; kind: ReachKind } | undefined {
  const rank = (copy: SkillCopy) =>
    copy.owners.includes(agentId) ? 2 : copy.owners.length ? 0 : 1;
  let best: { copy: SkillCopy; kind: ReachKind } | undefined;
  let bestRank = -1;
  for (const copy of copies ?? []) {
    if (!copy.agents.includes(agentId) || rank(copy) <= bestRank) continue;
    bestRank = rank(copy);
    best = {
      copy,
      kind: copy.owners.includes(agentId)
        ? copy.is_symlink
          ? "symlink"
          : "copy"
        : copy.owners.length
          ? "inherited"
          : "global",
    };
  }
  return best;
}

/// The shared hub as one mark: the count, with the group named in its tooltip.
/// Wider than a single agent mark, and no wider for thirty agents than for
/// three, so the strip stops growing with the hub.
function ReachCapsule({
  copy,
  agents,
  allAgents,
  switchedOff,
}: {
  copy: SkillCopy;
  agents: string[];
  allAgents: Agent[];
  switchedOff: number;
}) {
  const names = agents.map((id) => allAgents.find((a) => a.id === id)?.name ?? id);
  const note = copy.broken
    ? " · broken link"
    : !copy.valid
      ? " · invalid copy"
      : copy.mismatch
        ? " · name ≠ dir"
        : "";
  const offNote = switchedOff ? ` · ${switchedOff} switched off in the app` : "";
  // The names are the answer the count would otherwise hide; wrap them so the
  // tooltip stays a few lines instead of one long ribbon.
  const lanes: string[] = [];
  for (let i = 0; i < names.length; i += 6) {
    lanes.push(names.slice(i, i + 6).join(", "));
  }
  return (
    <span
      className="init group"
      role="img"
      aria-label={`${agents.length} agents reach this through the shared directory`}
      title={[
        `${agents.length} agents · ${REACH_WORD.global} · ${copy.dir}${note}${offNote}`,
        ...lanes,
      ].join("\n")}
    >
      +{agents.length}
    </span>
  );
}

export function Reach({ skill, allAgents }: { skill: Skill; allAgents: Agent[] }) {
  const copies = skill.copies ?? [];
  const ids = Array.from(new Set(copies.flatMap((copy) => copy.agents)));
  const off = skill.disabled_in ?? [];
  // The ~/.agents hub is read by most agents, so its agents are one capsule with
  // a count rather than a wall of brand marks: the strip stays a provenance
  // line. An agent an app switched off is not part of the group — it is drawn on
  // its own, muted, because the capsule means "loads this skill".
  const hub = copies.find((copy) => !copy.owners.length && copy.place === "hub");
  const hubIds = hub ? ids.filter((id) => reachFor(copies, id)?.copy === hub) : [];
  const grouped = hubIds.filter((id) => !off.includes(id));
  const capsule = hub && grouped.length > 1 ? { copy: hub, agents: grouped } : null;
  const inCapsule = new Set(capsule?.agents ?? []);
  const nameOf = (id: string) => allAgents.find((a) => a.id === id)?.name ?? id;
  // Marks read in agent-name order, and the group comes last: the capsule is the
  // remainder of the strip, not the first agent in it.
  const marks = ids
    .filter((id) => !inCapsule.has(id))
    .sort(
      (a, b) =>
        nameOf(a).localeCompare(nameOf(b), undefined, { sensitivity: "base" }) ||
        a.localeCompare(b),
    );

  return (
    <span className="reach" aria-label={`Visible to ${ids.length} agents`}>
      {marks.map((id) => {
        const agent = allAgents.find((a) => a.id === id);
        const reach = reachFor(copies, id);
        if (!reach) return null;
        const { copy, kind } = reach;
        // The setting lives in the app's own file, so the mark for that agent
        // greys out; the row keeps its state and the copy is still counted.
        const switchedOff = off.includes(id);
        const note = copy.broken
          ? " · broken link"
          : !copy.valid
            ? " · invalid copy"
            : copy.mismatch
              ? " · name ≠ dir"
              : "";
        const name = agent?.name ?? id;
        return (
          <span
            className={`init ${kind}${switchedOff ? " off" : ""}`}
            key={id}
            title={`${name} · ${REACH_WORD[kind]} · ${copy.dir}${note}${
              switchedOff ? " · switched off in the app" : ""
            }`}
            aria-label={switchedOff ? `${name}: switched off in the app` : undefined}
          >
            <AgentMark id={id} size={11} />
          </span>
        );
      })}
      {capsule ? (
        <ReachCapsule
          copy={capsule.copy}
          agents={capsule.agents}
          allAgents={allAgents}
          switchedOff={hubIds.length - grouped.length}
        />
      ) : null}
    </span>
  );
}

/* ---------- jack field ---------- */

export type PortState = "wired" | "disabled" | "absent" | "divergent";

export function portState(server: McpServer | undefined, divergent: boolean): PortState {
  if (!server) return "absent";
  if (!server.enabled) return "disabled";
  return divergent ? "divergent" : "wired";
}

/// Which config values actually differ between the agents declaring a server.
/// Mirrors the Rust detector: normalised transport, command, args, URL, env and
/// headers only — never the file, since every agent writes a different format.
function differingMapKeys(
  rows: McpServer[],
  pick: (server: McpServer) => Record<string, string> | undefined,
): string[] {
  const keys = new Set(rows.flatMap((row) => Object.keys(pick(row) ?? {})));
  return Array.from(keys).filter(
    (key) => new Set(rows.map((row) => (pick(row) ?? {})[key] ?? "")).size > 1,
  );
}

export function divergenceFields(servers: McpServer[]): Map<string, string[]> {
  const groups = new Map<string, McpServer[]>();
  for (const server of servers) {
    const rows = groups.get(server.name) ?? [];
    rows.push(server);
    groups.set(server.name, rows);
  }
  const out = new Map<string, string[]>();
  for (const [name, rows] of groups) {
    if (rows.length < 2) continue;
    const differs = (values: string[]) => new Set(values).size > 1;
    const fields: string[] = [];
    if (differs(rows.map((row) => row.transport))) fields.push("transport");
    if (differs(rows.map((row) => row.command ?? ""))) fields.push("command");
    if (differs(rows.map((row) => (row.args ?? []).join(" ")))) fields.push("args");
    if (differs(rows.map((row) => row.url ?? ""))) fields.push("url");
    const env = differingMapKeys(rows, (row) => row.env);
    if (env.length) fields.push(`env (${env.join(", ")})`);
    const headers = differingMapKeys(rows, (row) => row.headers);
    if (headers.length) fields.push(`headers (${headers.join(", ")})`);
    if (fields.length) out.set(name, fields);
  }
  return out;
}

/* ---------- inspector ---------- */

function nativeForm(server: McpServer): string {
  const args = server.args ?? [];
  const env = server.env ?? {};
  const headers = server.headers ?? {};
  if (server.source.file.endsWith(".toml")) {
    const lines = [`[mcp_servers.${server.name}]`];
    if (server.command) lines.push(`command = "${server.command}"`);
    if (args.length) lines.push(`args = [${args.map((a) => `"${a}"`).join(", ")}]`);
    if (server.url) lines.push(`url = "${server.url}"`);
    if (!server.enabled) lines.push("enabled = false");
    if ((server.redacted ?? []).length) lines.push("# credential present and redacted");
    return lines.join("\n");
  }
  const body: Record<string, unknown> = {};
  if (server.transport === "stdio") {
    body.command = server.command;
    if (args.length) body.args = args;
  } else {
    body.url = server.url;
  }
  if (Object.keys(env).length) body.env = env;
  if (Object.keys(headers).length) body.headers = headers;
  if (!server.enabled) body.enabled = false;
  return JSON.stringify({ [server.name]: body }, null, 2);
}

export function Inspector({
  snapshot,
  selection,
  onClose,
  onToggleServer,
  onAskApply,
}: {
  snapshot: Snapshot;
  selection: Selection;
  onClose: () => void;
  onToggleServer: (server: McpServer, enabled: boolean) => void;
  onAskApply: (plan: Plan) => void;
}) {
  const agent = selection?.kind === "agent" ? snapshot.agents.find((a) => a.id === selection.id) : undefined;
  const server =
    selection?.kind === "server"
      ? snapshot.mcp.find((s) => s.name === selection.name && s.agent === selection.agent)
      : undefined;
  const overviewName = selection?.kind === "server_overview" ? selection.name : undefined;
  const overview = overviewName ? snapshot.mcp.filter((s) => s.name === overviewName) : [];
  const overviewEnabled = overview.filter((s) => s.enabled).length;
  // One line per agent, not per declaration: an agent can list the same server
  // in two files, and the overview is about who has it, not how many times.
  const overviewByAgent = Array.from(
    overview.reduce((map, entry) => {
      const list = map.get(entry.agent) ?? [];
      list.push(entry);
      map.set(entry.agent, list);
      return map;
    }, new Map<string, McpServer[]>()),
  ).map(([id, rows]) => ({
    id,
    rows,
    own: rows.some((row) => !row.shared),
    enabled: rows.some((row) => row.enabled),
  }));
  const overviewAgentCount = overviewByAgent.length;
  const overviewAgentsEnabled = overviewByAgent.filter((entry) => entry.enabled).length;
  const overviewTransports = Array.from(
    new Set(overview.map((s) => TRANSPORT_WORD[s.transport])),
  );
  const overviewDelta = overviewName
    ? (divergenceFields(snapshot.mcp).get(overviewName) ?? [])
    : [];
  const serverOwner = server
    ? (snapshot.agents.find((entry) => entry.id === server.agent)?.name ?? server.agent)
    : "";
  const skill = selection?.kind === "skill" ? snapshot.skills.find((s) => s.name === selection.name) : undefined;
  const finding =
    selection?.kind === "finding" ? snapshot.findings[selection.index] : undefined;
  const appDatabase = finding ? appDatabaseFor(snapshot, finding.evidence.file) : null;
  const agentName = (id: string) => snapshot.agents.find((entry) => entry.id === id)?.name ?? id;
  // Own configuration first, then what the agent merely also reads.
  const agentMcp = agent
    ? snapshot.mcp.filter((server) => server.agent === agent.id && !server.shared)
    : [];
  const agentMcpShared = agent
    ? snapshot.mcp.filter((server) => server.agent === agent.id && server.shared)
    : [];
  const agentSkills = agent
    ? snapshot.skills.filter((entry) => entry.owners.includes(agent.id))
    : [];
  const agentSkillsShared = agent
    ? snapshot.skills.filter(
        (entry) => entry.agents.includes(agent.id) && !entry.owners.includes(agent.id),
      )
    : [];

  if (!selection) {
    return (
      <aside className="inspector" aria-label="Scan provenance">
        <div className="inspector-head">
          <span className="title">Scan provenance</span>
          <span className="micro" style={{ marginLeft: "auto" }}>
            {snapshot.probes.length} probes
          </span>
        </div>
        <div className="inspector-body">
          <div className="field">
            <span className="micro">Generated</span>
            <span className="value">
              {snapshot.generated_at} · {snapshot.duration_ms}ms
            </span>
          </div>
          <div className="field">
            <span className="micro">Probed paths</span>
            <div style={{ display: "flex", flexDirection: "column", gap: 2, marginTop: 4 }}>
              {snapshot.probes.slice(0, 40).map((probe: Probe) => (
                <div key={probe.path} style={{ display: "flex", gap: 8, alignItems: "baseline" }}>
                  <span
                    aria-hidden="true"
                    style={{
                      color:
                        probe.result === "found"
                          ? "var(--lamp-ok)"
                          : probe.result === "absent"
                            ? "var(--ink-faint)"
                            : "var(--lamp-broken)",
                    }}
                  >
                    {probe.result === "found" ? "●" : probe.result === "absent" ? "○" : "✕"}
                  </span>
                  <span className="mono" style={{ color: "var(--ink-muted)", wordBreak: "break-all" }}>
                    {probe.path}
                  </span>
                </div>
              ))}
            </div>
          </div>
          <p className="dim" style={{ margin: 0, fontSize: 12 }}>
            Select a row to see the file and line it came from.
          </p>
        </div>
      </aside>
    );
  }

  return (
    <aside className="inspector" aria-label="Inspector">
      <div className="inspector-head">
        <span className="title">
          {agent?.name ?? server?.name ?? overviewName ?? skill?.name ?? finding?.title ?? "Selection"}
        </span>
        <button className="iconbtn" style={{ marginLeft: "auto" }} onClick={onClose} aria-label="Close inspector">
          ✕
        </button>
      </div>
      <div className="inspector-body">
        {agent ? (
          <>
            <div className="chiprow">
              <Stamp state={agent.state} />
              {(agent.surfaces ?? [])
                .filter((surface) => surface.state !== "not_found")
                .map((surface) => (
                  <span key={surface.surface} className={`stamp ${surface.state}`}>
                    {SURFACE_WORD[surface.surface]}
                  </span>
                ))}
            </div>

            {agent.sessions !== undefined ? (
              <div className="field">
                <span className="micro">Usage · Agents View</span>
                <span className="value plain">
                  {agent.sessions.toLocaleString()} sessions
                  {agent.tokens !== undefined ? ` · ${agent.tokens.toLocaleString()} tokens` : ""}
                  {agent.cost_usd !== undefined ? ` · $${agent.cost_usd.toFixed(2)}` : ""}
                  {agent.last_used ? ` · last ${agent.last_used}` : ""}
                </span>
              </div>
            ) : null}

            {(agent.surfaces ?? []).map((surface) => (
              <div className="field" key={surface.surface}>
                <span className="micro">
                  {SURFACE_WORD[surface.surface]} · {SURFACE_STATE_WORD[surface.state]}
                </span>
                {surface.binary ? (
                  <PathLine
                    label={surface.surface === "cli" ? "binary" : "app binary"}
                    text={surface.binary}
                  />
                ) : null}
                {surface.app ? <PathLine label="bundle" text={surface.app} /> : null}
                {(surface.roots ?? []).map((root) => (
                  <PathLine
                    key={root.path}
                    label="config"
                    marker={root.exists ? "●" : "○"}
                    tone={root.exists ? "var(--lamp-ok)" : "var(--ink-faint)"}
                    text={root.path}
                  />
                ))}
                {!surface.binary && !surface.app && (surface.roots ?? []).length === 0 ? (
                  <span className="value">No path registered for this surface</span>
                ) : null}
              </div>
            ))}

            <div className="field">
              <span className="micro">Wiring</span>
              <span className="value plain">
                {agentMcp.length} own MCP · {agentMcpShared.length} read in · {agentSkills.length} own
                skills · {agentSkillsShared.length} read in
              </span>
            </div>

            <div className="field">
              <span className="micro">MCP servers · {agentMcp.length} own</span>
              {agentMcp.length === 0 ? (
                <span className="value plain" style={{ color: "var(--ink-faint)" }}>
                  None configured in this agent's own files.
                </span>
              ) : (
                <McpGroups entries={agentMcp} />
              )}
            </div>

            <div className="field">
              <span className="micro">
                Also reads · {agentMcpShared.length} MCP{" "}
                {agentMcpShared.length === 1 ? "server" : "servers"}
              </span>
              {agentMcpShared.length === 0 ? (
                <span className="value plain" style={{ color: "var(--ink-faint)" }}>
                  No other agent's MCP file is read.
                </span>
              ) : (
                <McpGroups entries={agentMcpShared} />
              )}
            </div>

            <div className="field">
              <span className="micro">Skills · {agentSkills.length} own</span>
              {agentSkills.length === 0 ? (
                <span className="value plain" style={{ color: "var(--ink-faint)" }}>
                  None installed in this agent's own directories.
                </span>
              ) : (
                <SkillList entries={agentSkills} agentId={agent.id} appName={agent.name} />
              )}
            </div>

            <div className="field">
              <span className="micro">Also reads · {agentSkillsShared.length} skills</span>
              {agentSkillsShared.length === 0 ? (
                <span className="value plain" style={{ color: "var(--ink-faint)" }}>
                  No other agent's skills directory is read.
                </span>
              ) : (
                <SkillList
                  entries={agentSkillsShared}
                  agentId={agent.id}
                  appName={agent.name}
                />
              )}
            </div>
          </>
        ) : null}

        {server ? (
          <>
            <div style={{ display: "flex", gap: 8, alignItems: "center" }}>
              <Lamp
                tone={server.enabled ? "ok" : "attention"}
                glyph={server.enabled ? "●" : "◐"}
              >
                {server.enabled ? "Wired" : "Disabled"}
              </Lamp>
              <span className="micro">{TRANSPORT_WORD[server.transport]}</span>
            </div>
            <div className="field">
              <span className="micro">Source</span>
              <span className="value">
                {server.source.file}
                {server.source.line ? `:${server.source.line}` : ""}
              </span>
            </div>
            {server.command ? (
              <div className="field">
                <span className="micro">Command</span>
                <span className="value">
                  {server.command} {(server.args ?? []).join(" ")}
                </span>
              </div>
            ) : null}
            {server.url ? (
              <div className="field">
                <span className="micro">Endpoint</span>
                <span className="value">{server.url}</span>
              </div>
            ) : null}
            {Object.keys(server.env ?? {}).length ? (
              <div className="field">
                <span className="micro">Environment</span>
                {Object.entries(server.env ?? {}).map(([key, value]) => (
                  <span className="value" key={key}>
                    {key}=
                    {value === "⟨redacted⟩" ? <span className="redaction">redacted value</span> : value}
                  </span>
                ))}
              </div>
            ) : null}
            {Object.keys(server.headers ?? {}).length ? (
              <div className="field">
                <span className="micro">Headers</span>
                {Object.entries(server.headers ?? {}).map(([key, value]) => (
                  <span className="value" key={key}>
                    {key}:{" "}
                    {value === "⟨redacted⟩" ? (
                      <span className="redaction" aria-label="redacted value">
                        ⟨redacted⟩
                      </span>
                    ) : (
                      value
                    )}
                  </span>
                ))}
              </div>
            ) : null}
            <div className="field">
              <span className="micro">Native form · values redacted</span>
              <MonoBlock text={nativeForm(server)} />
            </div>
            <div className="actions">
              {server.read_only ? (
                <span className="value plain" style={{ color: "var(--ink-muted)" }}>
                  {serverOwner} keeps this server in its own database. Enable or disable it inside the
                  app — there is no config file for Agent Toolbox to edit.
                </span>
              ) : !server.writable ? (
                <span className="value plain" style={{ color: "var(--ink-muted)" }}>
                  {server.shared
                    ? `${serverOwner} declares this server; Agent Toolbox edits it in that agent's own file.`
                    : `${server.source.file} is a file Agent Toolbox reads but cannot edit. Change it in the file.`}
                </span>
              ) : (
                <button className="btn" onClick={() => onToggleServer(server, !server.enabled)}>
                  {server.enabled ? "Disable…" : "Enable…"}
                </button>
              )}
              <button
                className="btn"
                onClick={() => copyText(`${server.source.file}${server.source.line ? `:${server.source.line}` : ""}`)}
              >
                Copy path
              </button>
            </div>
          </>
        ) : null}

        {overviewName ? (
          <>
            <div className="chiprow">
              <Lamp
                tone={overviewAgentsEnabled === overviewAgentCount ? "ok" : "attention"}
                glyph={overviewAgentsEnabled === overviewAgentCount ? "●" : "◐"}
              >
                {overviewAgentsEnabled} of {overviewAgentCount} agents enabled
              </Lamp>
              <span className="micro">{overviewTransports.join(" · ")}</span>
            </div>

            {overviewDelta.length ? (
              <div className="field">
                <span className="micro" style={{ color: "var(--lamp-attention)" }}>
                  ⚠ defined differently
                </span>
                <span className="value plain">Differs in {overviewDelta.join(", ")}.</span>
              </div>
            ) : null}

            <div className="field">
              <span className="micro">
                Installed in {overviewAgentCount} agent{overviewAgentCount === 1 ? "" : "s"}
              </span>
              {overview.length === 0 ? (
                <span className="value plain" style={{ color: "var(--ink-faint)" }}>
                  No agent declares this server.
                </span>
              ) : (
                <div className="inspectgroup">
                  {overviewByAgent
                    .slice()
                    .sort((a, b) => a.id.localeCompare(b.id))
                    .map((entry) => {
                      const owner = snapshot.agents.find((a) => a.id === entry.id);
                      const files = entry.rows.map((row) => row.source.file);
                      return (
                        <span className="inspectrow" key={entry.id}>
                          <span className="inspecttop">
                            <AgentMark
                              id={entry.id}
                              size={12}
                              title={owner?.name ?? entry.id}
                            />
                            <span className="listname">{owner?.name ?? entry.id}</span>
                            <span className={`stamp ${entry.own ? "" : "config_only"}`}>
                              {entry.own ? "own" : "read in"}
                            </span>
                            <span
                              className={`stamp ${entry.enabled ? "installed" : "config_only"}`}
                            >
                              {entry.enabled ? "enabled" : "disabled"}
                            </span>
                          </span>
                          <span className="inspectpath" title={files.join("\n")}>
                            {files.length === 1
                              ? shortPath(files[0], "file")
                              : `${files.length} files`}
                          </span>
                        </span>
                      );
                    })}
                </div>
              )}
            </div>
          </>
        ) : null}

        {skill ? (
          <>
            <div style={{ display: "flex", gap: 8, alignItems: "center" }}>
              <SkillStateLamp skill={skill} />
              <span className="micro">
                {skill.copies.length} {skill.copies.length === 1 ? "copy" : "copies"}
              </span>
            </div>
            {skill.description ? (
              <div className="field">
                <span className="micro">Description</span>
                <span className="value plain">{skill.description}</span>
              </div>
            ) : null}
            <div className="field">
              <span className="micro">Copies</span>
              {(skill.copies ?? []).map((copy) => {
                const readers = copy.agents.filter((id) => !copy.owners.includes(id));
                const kind = copyKind(copy);
                // The setting belongs to the app, so a shared copy can be off for
                // one of its readers: name every agent whose settings name it.
                const offHere = copy.agents.filter((id) =>
                  (skill.disabled_in ?? []).includes(id),
                );
                return (
                <div key={copy.dir} className="copyblock">
                  <span className="pathrow">
                    <span className={`stamp ${kind.tone}`} title={kind.note}>
                      {kind.word}
                    </span>
                    <span className="value" style={{ flex: 1, minWidth: 0 }}>
                      {copy.dir}
                    </span>
                    <CopyPath text={copy.dir} label="copy path" />
                  </span>
                  {copy.is_symlink ? (
                    <span className="pathrow">
                      <span
                        className="value"
                        style={{ flex: 1, minWidth: 0, color: "var(--ink-faint)" }}
                      >
                        → {copy.real_path}
                      </span>
                      <CopyPath text={copy.real_path} label="target path" />
                    </span>
                  ) : null}
                  <span className="micro" style={{ color: "var(--ink-faint)" }}>
                    {copy.owners.length
                      ? `owned by ${copy.owners.map(agentName).join(", ")}`
                      : "shared directory"}
                    {readers.length
                      ? ` · read by ${readers.length} agent${readers.length === 1 ? "" : "s"}`
                      : ""}
                    {!copy.valid ? " · invalid" : ""}
                    {offHere.length
                      ? ` · switched off in ${offHere.map(agentName).join(", ")}`
                      : ""}
                  </span>
                  {copy.problem && !copy.valid ? (
                    <Lamp tone="broken" glyph="✕">
                      {copy.problem}
                    </Lamp>
                  ) : null}
                  {copy.mismatch && copy.valid ? (
                    <span className="mismatch" title={copy.problem}>
                      name ≠ dir
                    </span>
                  ) : null}
                </div>
                );
              })}
            </div>
            <div className="field">
              <span className="micro">Size</span>
              <span className="value">
                {skill.lines} lines · {(skill.bytes / 1024).toFixed(1)} KB
              </span>
            </div>
            <div className="actions">
              <button className="btn" onClick={() => copyText(skill.copies[0]?.real_path ?? skill.name)}>
                Copy path
              </button>
              <button className="btn" onClick={() => copyText(`npx skills add ${skill.name}`)}>
                Copy command
              </button>
            </div>
          </>
        ) : null}

        {finding ? (
          <>
            <Lamp
              tone={finding.severity === "blocker" ? "broken" : finding.severity === "attention" ? "attention" : "faint"}
              glyph={SEVERITY_GLYPH[finding.severity]}
            >
              {SEVERITY_WORD[finding.severity]}
            </Lamp>
            <p style={{ margin: 0, color: "var(--ink-muted)", fontSize: 12.5, lineHeight: "19px" }}>{finding.detail}</p>
            <div className="field">
              <span className="micro">Evidence</span>
              <span className="value">
                {finding.evidence.file}
                {finding.evidence.line ? `:${finding.evidence.line}` : ""}
              </span>
            </div>
            {appDatabase ? (
              <div className="field">
                <span className="micro" style={{ color: "var(--lamp-attention)" }}>
                  app database
                </span>
                <span className="value plain">
                  Change this server inside {appDatabase} — its settings live in the app's own
                  database, so Agent Toolbox cannot rewrite them.
                </span>
              </div>
            ) : null}
            <div className="field">
              <span className="micro">Kind</span>
              <span className="value">{finding.kind.replace(/_/g, " ")}</span>
            </div>
            {finding.agents?.length ? (
              <div className="field">
                <span className="micro">Agents</span>
                <div className="finding-agentlist">
                  {finding.agents.map((id) => {
                    const name = snapshot.agents.find((entry) => entry.id === id)?.name ?? id;
                    return (
                      <span className="finding-agent" key={id}>
                        <AgentMark id={id} size={12} title={name} />
                        <span className="value">{name}</span>
                      </span>
                    );
                  })}
                </div>
              </div>
            ) : null}
            {finding.remediation ? (
              <div className="field">
                <span className="micro">Remediation</span>
                <span className="value plain">{finding.remediation}</span>
              </div>
            ) : null}
            <div className="actions">
              <button
                className="btn"
                onClick={() => copyText(finding.remediation ?? finding.evidence.file)}
              >
                {finding.remediation ? "Copy fix" : "Copy path"}
              </button>
            </div>
          </>
        ) : null}
      </div>
    </aside>
  );
}

/* ---------- dialogs ---------- */

const FOCUSABLE =
  "button, [href], input, select, textarea, [tabindex]:not([tabindex='-1'])";

/// Keep Tab inside a dialog, and give focus back to whatever opened it. A dialog
/// that declares `aria-modal` without this lets the keyboard wander behind it
/// and drops focus to `<body>` when it closes.
function useFocusTrap<T extends HTMLElement>() {
  const ref = useRef<T>(null);
  useEffect(() => {
    const opener = document.activeElement as HTMLElement | null;
    return () => {
      opener?.focus?.();
    };
  }, []);
  const trap = (event: React.KeyboardEvent) => {
    if (event.key !== "Tab") return;
    const nodes = ref.current?.querySelectorAll<HTMLElement>(FOCUSABLE);
    if (!nodes || nodes.length === 0) return;
    const first = nodes[0];
    const last = nodes[nodes.length - 1];
    const active = document.activeElement;
    if (event.shiftKey && (active === first || active === ref.current)) {
      event.preventDefault();
      last.focus();
    } else if (!event.shiftKey && active === last) {
      event.preventDefault();
      first.focus();
    }
  };
  return { ref, trap };
}

/* ---------- command palette ---------- */

interface PaletteEntry {
  id: string;
  label: string;
  kind: string;
  run: () => void;
}

export function CommandPalette({
  snapshot,
  onClose,
  onNavigate,
  onSelect,
  onRescan,
}: {
  snapshot: Snapshot;
  onClose: () => void;
  onNavigate: (view: View) => void;
  onSelect: (selection: Selection) => void;
  onRescan: () => void;
}) {
  const [query, setQuery] = useState("");
  const [active, setActive] = useState(0);
  const inputRef = useRef<HTMLInputElement>(null);
  const { ref, trap } = useFocusTrap<HTMLDivElement>();
  const listId = "palette-results";

  useEffect(() => {
    inputRef.current?.focus();
  }, []);

  const entries = useMemo<PaletteEntry[]>(() => {
    const destinations: Array<[View, string]> = [
      ["overview", "Overview"],
      ["agents", "Agents"],
      ["mcp", "MCP"],
      ["skills", "Skills"],
      ["usage", "Usage"],
      ["findings", "Findings"],
    ];
    const list: PaletteEntry[] = destinations.map(([view, label]) => ({
      id: `view-${view}`,
      label,
      kind: "Destination",
      run: () => onNavigate(view),
    }));
    for (const agent of snapshot.agents.filter((a) => a.state !== "not_found")) {
      list.push({
        id: `agent-${agent.id}`,
        label: agent.name,
        kind: "Agent",
        run: () => {
          onNavigate("agents");
          onSelect({ kind: "agent", id: agent.id });
        },
      });
    }
    const seen = new Set<string>();
    for (const server of snapshot.mcp) {
      if (seen.has(server.name)) continue;
      seen.add(server.name);
      list.push({
        id: `server-${server.name}`,
        label: server.name,
        kind: "MCP server",
        run: () => {
          onNavigate("mcp");
          onSelect({ kind: "server", name: server.name, agent: server.agent });
        },
      });
    }
    for (const skill of snapshot.skills) {
      list.push({
        id: `skill-${skill.name}`,
        label: skill.name,
        kind: "Skill",
        run: () => {
          onNavigate("skills");
          onSelect({ kind: "skill", name: skill.name });
        },
      });
    }
    list.push({ id: "action-rescan", label: "Rescan", kind: "Action", run: onRescan });
    return list;
  }, [snapshot, onNavigate, onSelect, onRescan]);

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    if (!q) return entries.slice(0, 40);
    return entries
      .filter((entry) => entry.label.toLowerCase().includes(q) || entry.kind.toLowerCase().includes(q))
      .slice(0, 40);
  }, [entries, query]);

  const groups = useMemo(() => {
    const map = new Map<string, PaletteEntry[]>();
    for (const entry of filtered) {
      if (!map.has(entry.kind)) map.set(entry.kind, []);
      map.get(entry.kind)!.push(entry);
    }
    return Array.from(map.entries());
  }, [filtered]);

  const flat = groups.flatMap(([, items]) => items);

  const commit = (entry: PaletteEntry | undefined) => {
    if (!entry) return;
    entry.run();
    onClose();
  };

  return (
    <div className="scrim" onMouseDown={onClose}>
      <div
        className="palette"
        ref={ref}
        role="dialog"
        aria-modal="true"
        aria-label="Command palette"
        onMouseDown={(event) => event.stopPropagation()}
        onKeyDown={(event) => {
          trap(event);
          if (event.key === "Escape") onClose();
          if (event.key === "ArrowDown") {
            event.preventDefault();
            setActive((index) => Math.min(flat.length - 1, index + 1));
          }
          if (event.key === "ArrowUp") {
            event.preventDefault();
            setActive((index) => Math.max(0, index - 1));
          }
          if (event.key === "Enter") {
            event.preventDefault();
            commit(flat[active]);
          }
        }}
      >
        <input
          ref={inputRef}
          value={query}
          onChange={(event) => {
            setQuery(event.target.value);
            setActive(0);
          }}
          placeholder="Search agents, MCP servers, skills, actions…"
          aria-label="Search"
          role="combobox"
          aria-expanded="true"
          aria-autocomplete="list"
          aria-controls={listId}
          aria-activedescendant={flat[active] ? `palette-option-${active}` : undefined}
        />
        <div className="palette-results" id={listId} role="listbox" aria-label="Results">
          {groups.length === 0 ? (
            <div className="palette-group dim">No match for “{query}”.</div>
          ) : (
            groups.map(([kind, items]) => (
              <div key={kind} role="group" aria-label={kind}>
                <div className="palette-group" aria-hidden="true">
                  <span className="micro">{kind}</span>
                </div>
                {items.map((entry) => {
                  const index = flat.indexOf(entry);
                  return (
                    <div
                      key={entry.id}
                      id={`palette-option-${index}`}
                      role="option"
                      aria-selected={index === active}
                      tabIndex={-1}
                      className={`palette-item ${index === active ? "active" : ""}`}
                      onMouseEnter={() => setActive(index)}
                      // Keep the caret in the input so typing continues.
                      onMouseDown={(event) => event.preventDefault()}
                      onClick={() => commit(entry)}
                    >
                      {entry.label}
                      <span className="kind">{entry.kind}</span>
                    </div>
                  );
                })}
              </div>
            ))
          )}
        </div>
      </div>
    </div>
  );
}

/* ---------- diff sheet ---------- */

export function DiffSheet({
  plan,
  busy,
  onClose,
  onApply,
}: {
  plan: Plan;
  busy: boolean;
  onClose: () => void;
  onApply: () => void;
}) {
  const counts = plan.diff.reduce(
    (acc, line: DiffLine) => {
      if (line.kind === "add") acc.add += 1;
      if (line.kind === "remove") acc.remove += 1;
      return acc;
    },
    { add: 0, remove: 0 },
  );

  const { ref, trap } = useFocusTrap<HTMLDivElement>();
  return (
    <div
      className="diffsheet"
      ref={ref}
      role="dialog"
      aria-modal="true"
      aria-label="Diff"
      onKeyDown={trap}
    >
      <div className="diffsheet-head">
        <span className="micro">{plan.op}</span>
        <span className="path">{plan.target}</span>
        <span className="micro" style={{ marginLeft: "auto", color: "var(--ink-faint)" }}>
          +{counts.add} −{counts.remove}
        </span>
        <button className="iconbtn" onClick={onClose}>
          Close
        </button>
      </div>
      <div className="diffsheet-body">
        {plan.diff.map((line, index) => (
          <div className={`diff-line ${line.kind}`} key={index}>
            {line.kind === "add" ? "+ " : line.kind === "remove" ? "- " : line.kind === "skip" ? "  " : "  "}
            {line.text}
          </div>
        ))}
      </div>
      <div className="diffsheet-foot">
        <span className="dim" style={{ fontSize: 12 }}>
          A backup is written before the change and <span className="mono">atb undo</span> restores it.
        </span>
        <span style={{ marginLeft: "auto" }} />
        <button className="btn" onClick={onClose}>
          Cancel
        </button>
        <button className="btn primary" disabled={busy} onClick={onApply}>
          {busy ? "Applying…" : "Apply diff"}
        </button>
      </div>
    </div>
  );
}

/* ---------- empty ---------- */

export function EmptyState({
  title,
  children,
  action,
}: {
  title: string;
  children: React.ReactNode;
  action?: React.ReactNode;
}) {
  return (
    <div className="empty">
      <span className="title">{title}</span>
      <p>{children}</p>
      {action}
    </div>
  );
}
