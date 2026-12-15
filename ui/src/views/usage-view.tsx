import { useEffect, useState } from "react";
import { AgentMark } from "../agent-mark";
import { loadConfig, saveConfig, startAgentsView } from "../api";
import type { AppConfig } from "../api";
import { copyText, Dash } from "../mono";
import type { Agent, AgentUsage, UsageCause } from "../types";
import { compareRows, SortHeader, type ViewProps } from "../view-shared";

export type UsageSortKey = "agent" | "sessions" | "tokens" | "cost" | "last_used";
export type UsagePeriod = "all" | "d365" | "d30" | "d7";

export const USAGE_PERIODS: Array<{ id: UsagePeriod; word: string; label: string }> = [
  { id: "all", word: "All time", label: "all time" },
  { id: "d365", word: "Last year", label: "the last year" },
  { id: "d30", word: "Last 30 days", label: "the last 30 days" },
  { id: "d7", word: "Last 7 days", label: "the last 7 days" },
];

function windowValue(agent: Agent, byAgent: Record<string, AgentUsage | undefined>, period: UsagePeriod, key: "tokens" | "cost_usd"): number | null | undefined {
  if (period === "all") {
    return key === "tokens" ? agent.tokens : agent.cost_usd;
  }
  const window = byAgent[agent.id]?.windows?.[period];
  return window ? window[key] : undefined;
}

function sortValue(
  agent: Agent,
  byAgent: Record<string, AgentUsage | undefined>,
  key: UsageSortKey,
  period: UsagePeriod,
): string | number | null | undefined {
  switch (key) {
    case "agent":
      return agent.name;
    case "sessions":
      return agent.sessions;
    case "tokens":
      return windowValue(agent, byAgent, period, "tokens");
    case "cost":
      return windowValue(agent, byAgent, period, "cost_usd");
    case "last_used":
      return agent.last_used;
  }
}

/// Rows in the table's order. An unknown value sorts after every known one
/// in either direction — a dash is not a small number.
export function sortUsageAgents(
  agents: Agent[],
  byAgent: Record<string, AgentUsage | undefined>,
  key: UsageSortKey,
  dir: 1 | -1,
  period: UsagePeriod,
): Agent[] {
  const copy = [...agents];
  copy.sort((a, b) =>
    compareRows(a, b, (agent) => sortValue(agent, byAgent, key, period), dir, (x, y) =>
      x.name.localeCompare(y.name),
    ),
  );
  return copy;
}

/// Whether an agent belongs in a period's result set. With daily data, an
/// agent absent from the window had no activity in it and drops out; with
/// none at all (the analytics fallback), every row stays and its windowed
/// values read as dashes — unknown is not inactive.
export function usageVisible(
  agent: Agent,
  byAgent: Record<string, AgentUsage | undefined>,
  period: UsagePeriod,
  dailyKnown: boolean,
): boolean {
  if (period === "all") return true;
  // No daily data at all (the analytics fallback): unknown is not inactive.
  if (!dailyKnown) return true;
  return byAgent[agent.id]?.windows?.[period] !== undefined;
}

const CAUSE_COPY: Record<
  UsageCause,
  { title: string; body: string; commands: string[]; note: string }
> = {
  not_installed: {
    title: "Agents View is not installed",
    body: "Usage is read from its HTTP API, so nothing else on this panel is affected.",
    commands: ["npm install -g agentsview"],
    note: "After installing, start it once with `agentsview serve --background`.",
  },
  daemon_not_running: {
    title: "Agents View is installed but its daemon isn't running",
    body: "Usage comes from its API, not its database. Agent Toolbox probed /api/ping and got no answer.",
    commands: ["agentsview serve --background"],
    note: "This starts a background service. It is never started from a scan.",
  },
  token_rejected: {
    title: "Agents View rejected the token",
    body: "Its auth_token may have changed since this build read it from ~/.agentsview/config.toml, or a saved token may be stale.",
    commands: ["agentsview token --show"],
    note: "A token saved below is kept in a private file; no token is written to the snapshot or logs.",
  },
  api_version_not_understood: {
    title: "Agents View answered with an API version this build does not understand",
    body: "Ping succeeded, but the advertised version falls outside the supported range.",
    commands: ["agentsview --version"],
    note: "A newer Agent Toolbox may know this API; an older one may not.",
  },
  timeout: {
    title: "Agents View did not answer in time",
    body: "The probe to /api/ping timed out. The daemon may be starting or wedged.",
    commands: ["agentsview status"],
    note: "Nothing was started on your behalf.",
  },
};

/// Agents View moves between ports, so its address is a setting, not a constant.
/// It is written to the user's config file through the same core the CLI reads,
/// and disappears in demo/static mode where nothing can write it. The optional
/// token is write-only: the core stores it privately and reports only whether
/// one is set.
function EndpointSetting({ onRescan }: { onRescan: () => void }) {
  const [config, setConfig] = useState<AppConfig | null>(null);
  const [value, setValue] = useState("");
  const [token, setToken] = useState("");
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [saved, setSaved] = useState(false);

  useEffect(() => {
    let live = true;
    void loadConfig().then((next) => {
      if (!live || !next) return;
      setConfig(next);
      setValue(next.agentsview_url ?? "");
    });
    return () => {
      live = false;
    };
  }, []);

  if (!config) return null;

  const store = async (next: string | null, nextToken?: string) => {
    setSaving(true);
    setError(null);
    setSaved(false);
    try {
      const reply = await saveConfig(next, nextToken);
      setConfig(reply);
      setValue(reply.agentsview_url ?? "");
      // The token is write-only: the field is emptied after every save.
      setToken("");
      setSaved(true);
      onRescan();
    } catch (failure) {
      setError(failure instanceof Error ? failure.message : String(failure));
    } finally {
      setSaving(false);
    }
  };

  return (
    <div className="section" style={{ marginTop: "var(--space-7)" }}>
      <div className="section-head">
        <h2 className="title">Agents View endpoint</h2>
        <span className="micro meta">
          {config.agentsview_url ? "set in config" : "auto-detected"}
        </span>
      </div>
      <p className="dim" style={{ marginTop: "var(--space-2)" }}>
        Agents View usually answers on {config.default_url}. Point this at wherever its daemon is
        running now; the value is saved to <span className="mono">{config.config_file}</span> and
        read by the next scan.
      </p>
      <form
        className="endpoint-form"
        onSubmit={(event) => {
          event.preventDefault();
          void store(
            value.trim() ? value.trim() : null,
            token.trim() ? token.trim() : undefined,
          );
        }}
      >
        <input
          aria-label="Agents View endpoint"
          aria-invalid={Boolean(error)}
          aria-describedby="endpoint-error"
          className="endpoint-input"
          placeholder={config.default_url}
          spellCheck={false}
          value={value}
          onChange={(event) => {
            setValue(event.target.value);
            setSaved(false);
          }}
        />
        <input
          aria-label="Agents View token"
          autoComplete="off"
          className="endpoint-input"
          placeholder={
            config.agentsview_token_set ? "token saved — type to replace" : "optional token"
          }
          spellCheck={false}
          type="password"
          value={token}
          onChange={(event) => {
            setToken(event.target.value);
            setSaved(false);
          }}
        />
        <button className="btn primary" type="submit" disabled={saving}>
          {saving ? "Saving…" : "Save endpoint"}
        </button>
        <button
          className="btn"
          type="button"
          disabled={saving || !config.agentsview_url}
          onClick={() => void store(null)}
        >
          Clear override
        </button>
        {config.agentsview_token_set ? (
          <button
            className="btn"
            type="button"
            disabled={saving}
            onClick={() => void store(config.agentsview_url, "")}
          >
            Clear token
          </button>
        ) : null}
      </form>
      <p className="faint" style={{ marginTop: "var(--space-2)" }}>
        The token is optional and write-only: it is stored privately in{" "}
        <span className="mono">{config.token_file}</span>, never in the config file, and is never
        shown again.
      </p>
      {error ? (
        <p
          id="endpoint-error"
          role="alert"
          className="faint"
          style={{ marginTop: "var(--space-2)", color: "var(--lamp-broken)" }}
        >
          {error}
        </p>
      ) : saved ? (
        <p role="status" className="faint" style={{ marginTop: "var(--space-2)" }}>
          Saved. The endpoint takes effect on the next scan.
        </p>
      ) : null}
    </div>
  );
}

export function UsageView({ snapshot, onRescan }: ViewProps) {
  const [sort, setSort] = useState<{ key: UsageSortKey; dir: 1 | -1 }>({
    key: "sessions",
    dir: -1,
  });
  const [period, setPeriod] = useState<UsagePeriod>("all");
  // Starting the daemon is a deliberate click: this is the only caller of the
  // core start, and nothing here runs on mount.
  const [starting, setStarting] = useState(false);
  const [startError, setStartError] = useState<string | null>(null);
  const usage = snapshot.usage;
  const startIt = async () => {
    setStarting(true);
    setStartError(null);
    try {
      await startAgentsView();
      onRescan();
    } catch (failure) {
      setStartError(failure instanceof Error ? failure.message : String(failure));
    } finally {
      setStarting(false);
    }
  };

  if (!usage) {
    return (
      <div className="canvas-inner">
        <div className="page-head">
          <h1 className="page-title">Usage</h1>
          <span className="micro meta">
            reading Agents View…
          </span>
        </div>
        <p className="dim" style={{ marginTop: "var(--space-5)" }}>
          Usage is read once with the scan. This snapshot has no usage; rescan to read it
          from Agents View's API.
        </p>
        <EndpointSetting onRescan={onRescan} />
      </div>
    );
  }

  if (!usage.available) {
    // An absent cause is not a diagnosed one: say usage is unavailable and
    // show the endpoint that was asked, rather than invent a daemon failure.
    const copy = usage.cause
      ? CAUSE_COPY[usage.cause]
      : {
          title: "Usage is unavailable",
          body: "Agents View did not give a reason. Check that it is running and that its API answers.",
        };
    return (
      <div className="canvas-inner">
        <div className="page-head">
          <h1 className="page-title">Usage</h1>
          <span className="micro meta">
            unavailable
          </span>
        </div>

        <div className="section" style={{ marginTop: "var(--space-5)" }}>
          <div className="section-head">
            <h2 className="title">{copy.title}</h2>
          </div>
          <p className="dim" style={{ marginTop: "var(--space-3)" }}>
            {copy.body}
          </p>
          <dl className="kv" style={{ marginTop: "var(--space-4)" }}>
            {usage.endpoint ? (
              <>
                <dt>Endpoint called</dt>
                <dd>{usage.endpoint}/api/ping</dd>
              </>
            ) : null}
            {usage.path ? (
              <>
                <dt>Path probed</dt>
                <dd>{usage.path}</dd>
              </>
            ) : null}
            {usage.detail ? (
              <>
                <dt>Detail</dt>
                <dd>{usage.detail}</dd>
              </>
            ) : null}
          </dl>
          <div className="usage-actions">
            {usage.cause === "daemon_not_running" ? (
              <button
                className="btn primary"
                onClick={() => void startIt()}
                disabled={starting}
              >
                {starting ? "Starting…" : "Start Agents View"}
              </button>
            ) : null}
            {usage.cause === "not_installed" ? null : (
              <button className="btn" onClick={onRescan}>
                Recheck
              </button>
            )}
            {"commands" in copy ? (
              <button className="btn" onClick={() => copyText(copy.commands[0])}>
                {usage.cause === "not_installed" ? "Copy install command" : "Copy command"}
              </button>
            ) : null}
          </div>
          {startError ? (
            <p role="alert" className="faint" style={{ marginTop: "var(--space-2)", color: "var(--lamp-broken)" }}>
              {startError}
            </p>
          ) : null}
          <p className="faint" style={{ fontSize: "var(--font-code)", marginTop: "var(--space-4)" }}>
            {"note" in copy ? `${copy.note} ` : ""}Every other destination stays intact, and no
            count on this panel reads zero because of it.
          </p>
        </div>
        <EndpointSetting onRescan={onRescan} />
      </div>
    );
  }

  // Every agent the daemon reported usage for belongs in this table, even when
  // its session count is unknown: a failed agents list still leaves tokens.
  const withUsage = snapshot.agents.filter((agent) => usage.by_agent[agent.id] !== undefined);
  const withTokens = snapshot.agents.filter((agent) => agent.tokens !== undefined);
  const anyWindows = withUsage.some((agent) => usage.by_agent[agent.id]?.windows !== undefined);
  const periodWord = USAGE_PERIODS.find((p) => p.id === period)?.label ?? "all time";
  const visible = sortUsageAgents(
    withUsage.filter((agent) => usageVisible(agent, usage.by_agent, period, anyWindows)),
    usage.by_agent,
    sort.key,
    sort.dir,
    period,
  );
  const tokensOf = (agent: Agent): number | undefined =>
    period === "all"
      ? agent.tokens
      : usage.by_agent[agent.id]?.windows?.[period]?.tokens;
  const costOf = (agent: Agent): number | undefined =>
    period === "all"
      ? agent.cost_usd
      : usage.by_agent[agent.id]?.windows?.[period]?.cost_usd;
  // An unknown written as a zero is a lie: an agent without recorded usage is a
  // dash, not zero sessions. The core's session total is there only when every
  // reported agent had a count; output tokens use the daemon's total and fall
  // back to summing rows only when it sends none. In a period the daemon
  // sends no fleet total, so the counter sums the visible rows and dashes
  // when any of them is unknown.
  const totalSessions = usage.total_sessions ?? null;
  // A sum of the known rows is not the archive total: one unknown agent
  // makes it a lower bound, and a lower bound is shown as a dash.
  const anyUnknownTokens = withUsage.some((agent) => agent.tokens === undefined);
  const summedTokens: number | null =
    withTokens.length && !anyUnknownTokens
      ? withTokens.reduce((sum, agent) => sum + (agent.tokens ?? 0), 0)
      : null;
  // The counters are archive totals, as DESIGN.md states: the period narrows
  // the table, never a counter. `anyWindows` only decides whether the table can
  // offer a period at all.
  const totalTokens: number | null = usage.total_tokens ?? summedTokens;

  const header = (key: UsageSortKey, label: string, numeric = false) => (
    <SortHeader
      label={label}
      numeric={numeric}
      active={sort.key === key}
      dir={sort.dir}
      onClick={() => setSort((s) => ({ key, dir: s.key === key ? (s.dir === 1 ? -1 : 1) : 1 }))}
    />
  );

  return (
    <div className="canvas-inner">
      <div className="page-head">
        <h1 className="page-title">Usage</h1>
        <span className="micro meta">
          read from {usage.endpoint ?? "an unrecorded endpoint"}
        </span>
      </div>

      <div className="state-strip">
        <div className="counter">
          <span className="micro">Sessions</span>
          <span className="num">
            {totalSessions === null ? "—" : totalSessions.toLocaleString()}
          </span>
          <span className="micro faint">
            across {withUsage.length} agents
          </span>
        </div>
        <div className="counter">
          <span className="micro">Output tokens</span>
          <span className="num">
            {totalTokens === null ? "—" : totalTokens.toLocaleString()}
          </span>
          <span className="micro faint">
            {usage.total_tokens !== undefined
              ? "archive total, reported by Agents View"
              : totalTokens === null
                ? "not reported per agent"
                : "archive total, summed from agents"}
          </span>
        </div>
        <div className="counter">
          <span className="micro">Agents reporting</span>
          <span className="num">{withUsage.length}</span>
          <span className="micro faint">
            of {snapshot.counters.agents} in the registry
          </span>
        </div>
      </div>

      {usage.sessions_detail ? (
        <p className="faint" style={{ fontSize: "var(--font-code)", marginTop: "var(--space-3)" }}>
          Session counts are unknown: Agents View {usage.sessions_detail}. Rows without a count show
          a dash, and so does the session total.
        </p>
      ) : null}

      <p className="provenance-line">
        Read-only from Agents View's API at <span className="mono">{usage.endpoint}</span>. Its
        database was not opened. <span className="mono">{withUsage.length}</span> agents reported
        usage
        {period === "all"
          ? ", and tokens and cost cover every session in its archive."
          : `; tokens and cost below cover ${periodWord}, summed from its daily breakdowns.`}
      </p>

      <div className="chips" style={{ marginTop: "var(--space-5)" }} role="group" aria-label="Usage period">
        <span className="micro" style={{ alignSelf: "center", color: "var(--ink-faint)" }}>
          period
        </span>
        {USAGE_PERIODS.map((p) => (
          <button
            key={p.id}
            className={`chip ${period === p.id ? "on" : ""}`}
            onClick={() => setPeriod(p.id)}
            aria-pressed={period === p.id}
          >
            {p.word}
          </button>
        ))}
      </div>

      {period !== "all" ? (
        <p className="faint" style={{ fontSize: "var(--font-code)", marginTop: "var(--space-3)" }}>
          {anyWindows
            ? `Showing ${periodWord}: agents with no activity in the period drop out, and tokens and cost are period sums. Sessions stay archive totals — Agents View reports no per-period session count.`
            : "Period totals are unavailable: this daemon's summary carries no daily breakdown, so token and cost values cannot be narrowed to a period."}
        </p>
      ) : null}

      <div className="tablewrap" style={{ marginTop: "var(--space-6)" }}>
        {visible.length === 0 ? (
          <p className="dim" style={{ padding: "var(--space-5) 0" }}>
            No agent reported usage in this period.
          </p>
        ) : (
          <table className="data">
            <thead>
              <tr>
                {header("agent", "Agent")}
                {header("sessions", "Sessions", true)}
                {header("tokens", "Output tokens", true)}
                {header("cost", "Cost", true)}
                {header("last_used", "Last used")}
              </tr>
            </thead>
            <tbody>
              {visible.map((agent) => {
                const tokens = tokensOf(agent);
                const cost = costOf(agent);
                return (
                  <tr key={agent.id}>
                    <td className="strong">
                      <span className="namecell">
                        <AgentMark id={agent.id} size={14} />
                        {agent.name}
                      </span>
                    </td>
                    <td className="num">{agent.sessions ?? <Dash />}</td>
                    <td className="num">{tokens === undefined ? <Dash /> : tokens.toLocaleString()}</td>
                    <td className="num">{cost === undefined ? <Dash /> : `$${cost.toFixed(2)}`}</td>
                    <td className="mono">{agent.last_used ?? <Dash />}</td>
                  </tr>
                );
              })}
            </tbody>
          </table>
        )}
      </div>

      {usage.unmapped && usage.unmapped.length > 0 ? (
        <p className="faint" style={{ fontSize: "var(--font-code)", marginTop: "var(--space-3)" }}>
          Not mapped to a registry row:{" "}
          {usage.unmapped
            .map((harness) => {
              if (harness.sessions === 0 && harness.tokens !== undefined) {
                return `${harness.name} (${harness.tokens.toLocaleString()} tokens)`;
              }
              if (harness.sessions === 1) return `${harness.name} (1 session)`;
              return `${harness.name} (${harness.sessions.toLocaleString()} sessions)`;
            })
            .join(", ")}
          . Their usage is inside the fleet totals but has no agent row here.
        </p>
      ) : null}

      <p className="faint" style={{ fontSize: "var(--font-code)", marginTop: "var(--space-3)" }}>
        {totalSessions === null ? "Sessions unknown" : `${totalSessions.toLocaleString()} sessions`}{" "}
        and {totalTokens === null ? "an unreported token total" : `${totalTokens.toLocaleString()} output tokens`}{" "}
        across the fleet{period !== "all" ? ` in ${periodWord} (sessions are the archive total)` : ""}. A dash means Agents View
        did not report a value, not that it is zero.
      </p>

      <EndpointSetting onRescan={onRescan} />
    </div>
  );
}
