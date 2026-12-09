import { useEffect, useState } from "react";
import { AgentMark } from "../agent-mark";
import { loadConfig, saveConfig, sessionTotal } from "../api";
import type { AppConfig } from "../api";
import { copyText } from "../mono";
import type { UsageCause } from "../types";
import type { ViewProps } from "../view-shared";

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
    body: "Its auth_token may have changed since this build read it from ~/.agentsview/config.toml.",
    commands: ["agentsview token --show"],
    note: "The token is held in memory only and never written to the snapshot or logs.",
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
/// and disappears in demo/static mode where nothing can write it.
function EndpointSetting({ onRescan }: { onRescan: () => void }) {
  const [config, setConfig] = useState<AppConfig | null>(null);
  const [value, setValue] = useState("");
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

  const store = async (next: string | null) => {
    setSaving(true);
    setError(null);
    setSaved(false);
    try {
      const reply = await saveConfig(next);
      setConfig(reply);
      setValue(reply.agentsview_url ?? "");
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
        <span className="title">Agents View endpoint</span>
        <span className="micro" style={{ marginLeft: "auto", color: "var(--ink-faint)" }}>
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
          void store(value.trim() ? value.trim() : null);
        }}
      >
        <input
          aria-label="Agents View endpoint"
          className="endpoint-input"
          placeholder={config.default_url}
          spellCheck={false}
          value={value}
          onChange={(event) => {
            setValue(event.target.value);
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
      </form>
      {error ? (
        <p className="faint" style={{ marginTop: "var(--space-2)", color: "var(--lamp-broken)" }}>
          {error}
        </p>
      ) : saved ? (
        <p className="faint" style={{ marginTop: "var(--space-2)" }}>
          Saved. The endpoint takes effect on the next scan.
        </p>
      ) : null}
    </div>
  );
}

export function UsageView({ snapshot, onRescan }: ViewProps) {
  const usage = snapshot.usage;

  if (!usage) {
    return (
      <div className="canvas-inner">
        <div className="page-head">
          <h1 className="page-title">Usage</h1>
          <span className="micro" style={{ marginLeft: "auto", color: "var(--ink-faint)" }}>
            reading Agents View…
          </span>
        </div>
        <p className="dim" style={{ marginTop: "var(--space-5)" }}>
          Usage is read from Agents View's API when this destination opens. The inventory scan is
          already complete without it.
        </p>
        <EndpointSetting onRescan={onRescan} />
      </div>
    );
  }

  if (!usage.available) {
    const copy = CAUSE_COPY[usage.cause ?? "daemon_not_running"];
    return (
      <div className="canvas-inner">
        <div className="page-head">
          <h1 className="page-title">Usage</h1>
          <span className="micro" style={{ marginLeft: "auto", color: "var(--ink-faint)" }}>
            unavailable
          </span>
        </div>

        <div className="section" style={{ marginTop: "var(--space-5)" }}>
          <div className="section-head">
            <span className="title">{copy.title}</span>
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
            <button className="btn" onClick={() => copyText(copy.commands[0])}>
              Copy command
            </button>
            <button className="btn" onClick={onRescan}>
              Recheck
            </button>
          </div>
          <p className="faint" style={{ fontSize: "var(--font-micro)", marginTop: "var(--space-4)" }}>
            {copy.note} Every other destination stays intact, and no count on this panel reads zero
            because of it.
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
  // An unknown written as a zero is a lie: an agent without recorded usage is a
  // dash, not zero sessions. The fleet token total is the daemon's own figure
  // when it sends one, because summing rows misses agents with no token data;
  // the session total is only summed when every row has a count to add.
  const totalSessions = sessionTotal(usage, snapshot.agents);
  const summedTokens: number | null = withTokens.length
    ? withTokens.reduce((sum, agent) => sum + (agent.tokens ?? 0), 0)
    : null;
  const totalTokens: number | null = usage.total_tokens ?? summedTokens;

  return (
    <div className="canvas-inner">
      <div className="page-head">
        <h1 className="page-title">Usage</h1>
        <span className="micro" style={{ marginLeft: "auto", color: "var(--ink-faint)" }}>
          read from {usage.endpoint}
        </span>
      </div>

      <div className="state-strip">
        <div className="counter">
          <span className="micro">Sessions</span>
          <span className="num">
            {totalSessions === null ? "—" : totalSessions.toLocaleString()}
          </span>
          <span className="micro" style={{ color: "var(--ink-faint)" }}>
            across {withUsage.length} agents
          </span>
        </div>
        <div className="counter">
          <span className="micro">Output tokens</span>
          <span className="num">
            {totalTokens === null ? "—" : totalTokens.toLocaleString()}
          </span>
          <span className="micro" style={{ color: "var(--ink-faint)" }}>
            {usage.total_tokens !== undefined
              ? "reported by Agents View"
              : totalTokens === null
                ? "not reported per agent"
                : "summed from agents"}
          </span>
        </div>
        <div className="counter">
          <span className="micro">Agents reporting</span>
          <span className="num">{withUsage.length}</span>
          <span className="micro" style={{ color: "var(--ink-faint)" }}>
            of {snapshot.counters.agents} in the registry
          </span>
        </div>
        <div className="counter">
          <span className="micro">API</span>
          <span className="num" style={{ fontSize: "var(--font-display)", lineHeight: "36px" }}>
            v1
          </span>
          <span className="micro" style={{ color: "var(--ink-faint)" }}>
            read-only
          </span>
        </div>
      </div>

      {usage.sessions_detail ? (
        <p className="faint" style={{ fontSize: "var(--font-micro)", marginTop: "var(--space-3)" }}>
          Session counts are unknown: Agents View {usage.sessions_detail}. Rows without a count show
          a dash, and so does the session total.
        </p>
      ) : null}

      <p className="provenance-line">
        Read-only from Agents View's API at <span className="mono">{usage.endpoint}</span>. Its
        database was not opened. <span className="mono">{withUsage.length}</span> agents reported
        usage, and tokens and cost cover every session in its archive.
      </p>

      <div className="tablewrap" style={{ marginTop: "var(--space-6)" }}>
        <table className="data">
          <thead>
            <tr>
              <th scope="col">Agent</th>
              <th scope="col" className="num">
                Sessions
              </th>
              <th scope="col" className="num">
                Output tokens
              </th>
              <th scope="col" className="num">
                Cost
              </th>
              <th scope="col">Last used</th>
            </tr>
          </thead>
          <tbody>
            {withUsage
              .sort((a, b) => (b.sessions ?? 0) - (a.sessions ?? 0))
              .map((agent) => (
                <tr key={agent.id}>
                  <td className="strong">
                    <span className="namecell">
                      <AgentMark id={agent.id} size={14} title={agent.name} />
                      {agent.name}
                    </span>
                  </td>
                  <td className="num">{agent.sessions ?? "—"}</td>
                  <td className="num">
                    {agent.tokens === undefined ? "—" : agent.tokens.toLocaleString()}
                  </td>
                  <td className="num">
                    {agent.cost_usd === undefined ? "—" : `$${agent.cost_usd.toFixed(2)}`}
                  </td>
                  <td className="mono">{agent.last_used ?? "—"}</td>
                </tr>
              ))}
          </tbody>
        </table>
      </div>

      {usage.unmapped && usage.unmapped.length > 0 ? (
        <p className="faint" style={{ fontSize: "var(--font-micro)", marginTop: "var(--space-3)" }}>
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

      <p className="faint" style={{ fontSize: "var(--font-micro)", marginTop: "var(--space-3)" }}>
        {totalSessions === null ? "Sessions unknown" : `${totalSessions.toLocaleString()} sessions`}{" "}
        and {totalTokens === null ? "an unreported token total" : `${totalTokens.toLocaleString()} output tokens`}{" "}
        across the fleet. A dash means Agents View did not report a value, not that it is zero.
      </p>

      <EndpointSetting onRescan={onRescan} />
    </div>
  );
}
