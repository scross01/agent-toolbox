//! Usage from Agents View's documented HTTP API.
//!
//! Decision D2: this module never opens `~/.agentsview/sessions.db`. It reads the
//! daemon's runtime record, probes `/api/ping`, and speaks HTTP. Probing is
//! passive — nothing here starts a daemon, and the token is used in memory only.

use crate::model::{
    AgentUsage, UnmappedHarness, UsageCause, UsageState, UsageWindow, UsageWindows,
};
use crate::paths;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::io::{self, Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::time::Duration;

const TIMEOUT: Duration = Duration::from_millis(1200);

struct Daemon {
    addr: String,
    api_version: Option<String>,
    require_auth: bool,
}

/// The endpoint chosen in `~/.config/agent-toolbox/config.toml`, if any.
pub fn configured_endpoint() -> Option<String> {
    crate::config::Config::load().agentsview_url
}

/// The token stored beside that endpoint, if any. Read at call time, like the
/// daemon's own token, and held in memory for the request only.
fn configured_token() -> Option<String> {
    crate::config::Config::load().agentsview_token
}

pub fn fetch() -> UsageState {
    let mut state = collect();
    state.total_sessions = total_sessions(&state.by_agent, &state.unmapped);
    state
}

/// Start the Agents View daemon: the same program and arguments the CLI uses,
/// so the terminal and the two interfaces cannot diverge. Only an explicit user
/// action reaches this; a scan never starts a process.
pub fn start_daemon() -> Result<(), String> {
    match std::process::Command::new("agentsview")
        .args(["serve", "--background"])
        .status()
    {
        Ok(status) if status.success() => Ok(()),
        Ok(status) => Err(format!("agentsview exited {}", status.code().unwrap_or(-1))),
        Err(error) => Err(format!("cannot run agentsview: {error}")),
    }
}

/// Poll after a start: a fixed delay is either longer than needed or shorter
/// than the start takes, and the daemon answers when it is ready.
pub fn fetch_when_ready() -> UsageState {
    const STEP: std::time::Duration = std::time::Duration::from_millis(200);
    const LIMIT: std::time::Duration = std::time::Duration::from_secs(5);
    let start = std::time::Instant::now();
    loop {
        let usage = fetch();
        if usage.available || start.elapsed() >= LIMIT {
            return usage;
        }
        std::thread::sleep(STEP);
    }
}

/// Fleet sessions, summed only when every reported agent has a count. Unmapped
/// harnesses are sessions too, and the UI says they are included. An unknown
/// added as zero would be a wrong number, not a small one; the UI shows the
/// core's total instead of adding rows itself.
fn total_sessions(
    by_agent: &BTreeMap<String, AgentUsage>,
    unmapped: &[UnmappedHarness],
) -> Option<u64> {
    if by_agent.is_empty() && unmapped.is_empty() {
        return None;
    }
    let mut total = 0u64;
    for entry in by_agent.values() {
        total += entry.sessions?;
    }
    for entry in unmapped {
        total += entry.sessions;
    }
    Some(total)
}

fn collect() -> UsageState {
    let dir = paths::home().join(".agentsview");
    let daemon = discover(&dir);
    let configured = configured_endpoint();
    let from_config = configured.is_some();

    // The config file wins; the daemon's runtime record is the fallback.
    let endpoint = configured.clone().or_else(|| {
        daemon
            .as_ref()
            .map(|entry| format!("http://{}", entry.addr))
    });

    let Some(endpoint) = endpoint else {
        let cause = if dir.exists() {
            UsageCause::DaemonNotRunning
        } else {
            UsageCause::NotInstalled
        };
        return UsageState {
            available: false,
            cause: Some(cause),
            total_tokens: None,
            total_sessions: None,
            endpoint: None,
            path: Some(paths::display(&dir)),
            detail: Some(if cause == UsageCause::NotInstalled {
                "Agents View is not installed. Usage is read from its API, so nothing else is affected.".into()
            } else {
                "Agents View is installed but its daemon is not running. Usage comes from its API, not its database.".into()
            }),
            by_agent: BTreeMap::new(),
            unmapped: Vec::new(),
            monitored: None,
            sessions_detail: None,
        };
    };

    // One parser for a stored and a discovered endpoint. A hand-edited file can
    // hold anything; nothing is resolved and no token is read until this passes.
    let addr = match loopback_authority(&endpoint) {
        Ok(addr) => addr,
        Err(message) => {
            return unavailable(
                UsageCause::DaemonNotRunning,
                &endpoint,
                Some(format!("{message}; no request or token left this machine")),
            )
        }
    };

    // The advertised version describes the daemon record, so the gate only
    // applies when that record is what supplied the address.
    if !from_config {
        if let Err((cause, detail)) = api_version_gate(daemon.as_ref()) {
            return unavailable(cause, &endpoint, Some(detail));
        }
    }

    // An explicitly stored token wins over the daemon record's: it is there
    // because the daemon's own token was missing or not enough. Otherwise read
    // the daemon's token only when it says it wants one.
    let mut token = configured_token().or_else(|| {
        daemon
            .as_ref()
            .filter(|entry| entry.require_auth)
            .and_then(|_| read_token(&dir))
    });

    let mut ping = http_get(&addr, "/api/ping", token.as_deref());
    // A configured endpoint may want the token the daemon record did not mention.
    if matches!(&ping, Ok((401, _)) | Ok((403, _))) && token.is_none() {
        if let Some(discovered) = read_token(&dir) {
            token = Some(discovered);
            ping = http_get(&addr, "/api/ping", token.as_deref());
        }
    }

    let ping = match ping {
        Ok((status, body)) => {
            if status == 401 || status == 403 {
                return unavailable(
                    UsageCause::TokenRejected,
                    &endpoint,
                    Some("Agents View rejected the token.".into()),
                );
            }
            if status != 200 {
                return unavailable(
                    UsageCause::DaemonNotRunning,
                    &endpoint,
                    Some(format!("ping returned HTTP {status}")),
                );
            }
            body
        }
        Err(err) => {
            let detail = if from_config {
                format!(
                    "{err} (endpoint from {})",
                    paths::display(&crate::config::path())
                )
            } else {
                err.to_string()
            };
            return unavailable(cause_for(&err), &endpoint, Some(detail));
        }
    };

    if ping.get("ok").and_then(|v| v.as_bool()) != Some(true) {
        return unavailable(
            UsageCause::DaemonNotRunning,
            &endpoint,
            Some("ping did not report ok".into()),
        );
    }

    let mut by_agent: BTreeMap<String, AgentUsage> = BTreeMap::new();
    let mut unmapped: BTreeMap<String, UnmappedHarness> = BTreeMap::new();

    // `include_one_shot=1` because Agents View hides the sessions it classifies
    // as one-shot unless asked, and a hidden session still spent tokens: with the
    // flag off, a harness whose whole history is one-shot has no row at all and
    // every other count is short by its own one-shot sessions.
    //
    // Only a body that actually carried the list can turn a summary-only
    // agent's omission into a zero: a failure, a timeout, or a shape this
    // build cannot parse leaves that count unknown. `read_agents` asks once
    // more before it gives up on the list.
    let (agents_read, sessions_detail) = match read_agents(
        || http_get(&addr, "/api/v1/agents?include_one_shot=1", token.as_deref()),
        &mut by_agent,
        &mut unmapped,
    ) {
        AgentsOutcome::Read => (true, None),
        AgentsOutcome::TokenRejected => {
            return unavailable(
                UsageCause::TokenRejected,
                &endpoint,
                Some("Agents View rejected the token.".into()),
            );
        }
        AgentsOutcome::Unread(reason) => (false, Some(reason)),
    };

    // Tokens and cost are the one thing `/api/v1/agents` does not carry. The
    // usage summary reports them per agent (and a fleet total) over a window, so
    // ask for the whole archive rather than the default 30 days: the session
    // counts beside them are not windowed either.
    let mut total_tokens = None;
    match http_get(
        &addr,
        "/api/v1/usage/summary?from=1970-01-01",
        token.as_deref(),
    ) {
        Ok((200, body)) => {
            total_tokens = absorb_usage_summary(&body, &mut by_agent, &mut unmapped, agents_read);
            let today = crate::scan::iso_now();
            absorb_daily(&body, &mut by_agent, &today);
        }
        // Daemons older than the usage endpoint still expose the analytics
        // summary, whose shape has shipped both as a list and as a named map.
        _ => {
            if let Ok((200, body)) = http_get(&addr, "/api/v1/analytics/summary", token.as_deref())
            {
                absorb_analytics_summary(&body, &mut by_agent, &mut unmapped);
            }
        }
    }

    // Whether the product is watched at all is a different question from
    // whether it has sessions: `/api/v1/settings` lists every session provider,
    // including the ones that found nothing. A product it does not list is not
    // watched, which is not the same as zero sessions. The same payload carries
    // the daemon's auth token; only provider ids are read here and nothing from
    // this response is kept.
    let monitored = match http_get(&addr, "/api/v1/settings", token.as_deref()) {
        Ok((200, body)) => absorb_providers(&body, &by_agent),
        _ => None,
    };

    let mut unmapped: Vec<UnmappedHarness> = unmapped.into_values().collect();
    unmapped.sort_by(|a, b| {
        b.sessions
            .cmp(&a.sessions)
            .then_with(|| a.name.cmp(&b.name))
    });

    UsageState {
        available: true,
        cause: None,
        total_tokens,
        total_sessions: None,
        endpoint: Some(endpoint),
        path: Some(paths::display(&dir)),
        detail: None,
        by_agent,
        unmapped,
        monitored,
        sessions_detail,
    }
}

fn unavailable(cause: UsageCause, endpoint: &str, detail: Option<String>) -> UsageState {
    UsageState {
        available: false,
        cause: Some(cause),
        total_tokens: None,
        total_sessions: None,
        endpoint: Some(endpoint.to_string()),
        path: Some(paths::display(&paths::home().join(".agentsview"))),
        detail,
        by_agent: BTreeMap::new(),
        unmapped: Vec::new(),
        monitored: None,
        sessions_detail: None,
    }
}

/// A failed request, with the io kind kept: a daemon that accepted the socket
/// and then went quiet is a different cause on screen from one that is not
/// running at all.
#[derive(Debug)]
struct HttpErr {
    kind: io::ErrorKind,
    detail: String,
}

impl HttpErr {
    fn other(detail: impl Into<String>) -> Self {
        Self {
            kind: io::ErrorKind::Other,
            detail: detail.into(),
        }
    }

    /// The socket timed out: the daemon may be there but is not answering.
    fn is_timeout(&self) -> bool {
        matches!(
            self.kind,
            io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock
        )
    }
}

impl std::fmt::Display for HttpErr {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.detail)
    }
}

impl From<io::Error> for HttpErr {
    fn from(error: io::Error) -> Self {
        Self {
            kind: error.kind(),
            detail: error.to_string(),
        }
    }
}

/// Which cause a failed request reports: only a timeout is constructed here as
/// `Timeout`, because a refusal is a daemon that is not running.
fn cause_for(error: &HttpErr) -> UsageCause {
    if error.is_timeout() {
        UsageCause::Timeout
    } else {
        UsageCause::DaemonNotRunning
    }
}

/// The advertised API version against this build's minimum. A newer daemon is
/// accepted on purpose: Agents View's API is additive-only (PRODUCT.md D2), so
/// a higher number is not a failure. An old or unreadable one is named.
fn api_version_gate(daemon: Option<&Daemon>) -> Result<(), (UsageCause, String)> {
    let Some(daemon) = daemon else {
        return Ok(());
    };
    match daemon
        .api_version
        .as_deref()
        .and_then(|v| v.parse::<u32>().ok())
    {
        Some(version) if version >= crate::AGENTSVIEW_API_MIN => Ok(()),
        Some(version) => Err((
            UsageCause::ApiVersionNotUnderstood,
            format!(
                "Agents View advertises API version {version}; this build supports {} and later.",
                crate::AGENTSVIEW_API_MIN
            ),
        )),
        None => Err((
            UsageCause::ApiVersionNotUnderstood,
            format!(
                "Agents View did not advertise a numeric api_version (got {:?}).",
                daemon.api_version
            ),
        )),
    }
}

/// A harness Agents View names that maps to no registry row. Keeping it makes
/// the gap between the agent rows and the fleet total explainable.
fn unmapped_entry<'a>(
    map: &'a mut BTreeMap<String, UnmappedHarness>,
    name: &str,
) -> &'a mut UnmappedHarness {
    map.entry(name.to_string())
        .or_insert_with(|| UnmappedHarness {
            name: name.to_string(),
            sessions: 0,
            tokens: None,
        })
}

/// What the agents request (and its one retry) produced.
enum AgentsOutcome {
    Read,
    /// Nothing to trust; the string says what the last attempt saw.
    Unread(String),
    TokenRejected,
}

/// Read the agents list, retrying a failure once: one failed request does not
/// prove the daemon is down. The last attempt's failure is kept only when both
/// fail, so a count left unknown can say why instead of showing a silent dash.
fn read_agents<F>(
    mut get: F,
    by_agent: &mut BTreeMap<String, AgentUsage>,
    unmapped: &mut BTreeMap<String, UnmappedHarness>,
) -> AgentsOutcome
where
    F: FnMut() -> Result<(u16, Value), HttpErr>,
{
    let mut reason = String::new();
    for _ in 0..2 {
        match get() {
            Ok((200, body)) => {
                if absorb_agents(&body, by_agent, unmapped) {
                    return AgentsOutcome::Read;
                }
                reason = "returned a body without an agents list".into();
            }
            Ok((401, _)) | Ok((403, _)) => return AgentsOutcome::TokenRejected,
            Ok((status, _)) => reason = format!("answered HTTP {status}"),
            Err(err) => reason = format!("did not answer: {err}"),
        }
    }
    AgentsOutcome::Unread(reason)
}

/// `/api/v1/agents`: the session count that matches `/api/v1/sessions` when both
/// are asked to include one-shot sessions.
///
/// Returns whether the body actually carried the list: an empty array is a read
/// list (nothing has sessions), while a 200 with another shape is not, and
/// callers must not read a zero out of it.
fn absorb_agents(
    body: &Value,
    by_agent: &mut BTreeMap<String, AgentUsage>,
    unmapped: &mut BTreeMap<String, UnmappedHarness>,
) -> bool {
    let Some(list) = body.get("agents").and_then(Value::as_array) else {
        return false;
    };
    for item in list {
        let Some(name) = item.get("name").and_then(Value::as_str) else {
            continue;
        };
        let sessions = item
            .get("session_count")
            .and_then(Value::as_u64)
            .unwrap_or(0);
        match crate::registry::usage_agent_id(name) {
            Some(id) => {
                let entry = by_agent.entry(id.to_string()).or_default();
                entry.sessions = Some(entry.sessions.unwrap_or(0) + sessions);
            }
            None => unmapped_entry(unmapped, name).sessions += sessions,
        }
    }
    true
}

/// `/api/v1/settings`: `session_providers` names every provider the daemon
/// parses, and `disabled_agents` names the ones switched off. Both use Agents
/// View's provider ids, so they resolve through the same aliases as any other
/// harness name.
fn absorb_providers(body: &Value, by_agent: &BTreeMap<String, AgentUsage>) -> Option<Vec<String>> {
    // No provider list means the daemon did not answer the question; claiming
    // every missing agent is unwatched would be inventing a fact.
    let providers = body.get("session_providers").and_then(Value::as_array)?;
    let disabled: BTreeSet<&str> = body
        .get("disabled_agents")
        .and_then(Value::as_array)
        .map(|list| list.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();

    let mut monitored: BTreeSet<String> = BTreeSet::new();
    for provider in providers {
        let Some(name) = provider.get("id").and_then(Value::as_str) else {
            continue;
        };
        if disabled.contains(name) {
            continue;
        }
        if let Some(id) = crate::registry::usage_agent_id(name) {
            monitored.insert(id.to_string());
        }
        for id in crate::registry::usage_provider_rows(name) {
            monitored.insert((*id).to_string());
        }
    }
    // An agent the agents endpoint counts is watched even when its provider is
    // not listed, so a provider added after this build cannot hide a row that
    // has sessions.
    monitored.extend(by_agent.keys().cloned());
    Some(monitored.into_iter().collect())
}

/// `/api/v1/usage/summary`: per-agent output tokens and microdollar cost, plus
/// the fleet token total. The summary's own `sessionCounts` counts usage records,
/// not indexed sessions, and is ignored.
///
/// An agent named only here is added rather than dropped: usage can outlive its
/// transcripts (a billing import, an archive purge), and dropping it left those
/// tokens inside `totals.outputTokens` under no row. Its session count is the
/// zero `/api/v1/agents` means by omitting it only when that list was read; a
/// failed or timed-out request leaves the count unknown, because a zero would
/// both invent a number and raise a false unused finding.
fn absorb_usage_summary(
    body: &Value,
    by_agent: &mut BTreeMap<String, AgentUsage>,
    unmapped: &mut BTreeMap<String, UnmappedHarness>,
    agents_read: bool,
) -> Option<u64> {
    let Some(agents) = body.get("agentTotals").and_then(Value::as_array) else {
        return body
            .get("totals")
            .and_then(|totals| totals.get("outputTokens"))
            .and_then(Value::as_u64);
    };
    for item in agents {
        let Some(name) = item.get("agent").and_then(Value::as_str) else {
            continue;
        };
        let tokens = item.get("outputTokens").and_then(Value::as_u64);
        let Some(id) = crate::registry::usage_agent_id(name) else {
            if let Some(tokens) = tokens {
                unmapped_entry(unmapped, name).tokens = Some(tokens);
            }
            continue;
        };
        let entry = by_agent.entry(id.to_string()).or_default();
        if agents_read {
            entry.sessions.get_or_insert(0);
        }
        if let Some(tokens) = tokens {
            entry.tokens = Some(tokens);
        }
        if let Some(microdollars) = item
            .get("cost")
            .and_then(|cost| cost.get("microdollars"))
            .and_then(Value::as_u64)
        {
            entry.cost_usd = Some(microdollars as f64 / 1_000_000.0);
        }
    }
    body.get("totals")
        .and_then(|totals| totals.get("outputTokens"))
        .and_then(Value::as_u64)
}

/// `daily[].agentBreakdowns` is the only per-agent activity the API exposes, so
/// the newest day an agent appears in becomes its last-used date. The same
/// rows carry per-day output tokens and cost, summed here into trailing
/// 7/30/365-day windows ending at `today` — the per-period totals the usage
/// panel filters by. Sessions have no per-day figure anywhere in the API,
/// so no windowed session count exists to compute.
fn absorb_daily(body: &Value, by_agent: &mut BTreeMap<String, AgentUsage>, today: &str) {
    let Some(days) = body.get("daily").and_then(Value::as_array) else {
        return;
    };
    // The caller passes the full ISO stamp; the date part is all a window
    // needs, and a short or malformed value is refused rather than sliced.
    let today = today.get(..10).unwrap_or(today);
    let (Some(d7), Some(d30), Some(d365)) = (
        crate::scan::date_minus_days(today, 6),
        crate::scan::date_minus_days(today, 29),
        crate::scan::date_minus_days(today, 364),
    ) else {
        // A malformed date must not widen a window; no windows is the honest
        // answer.
        return;
    };
    let cutoffs = [d7, d30, d365];
    // Accumulate first, fold after: an entry borrows the map while the sums
    // for other agents are still being built. Presence is tracked apart
    // from the figures because a breakdown carrying neither still records
    // activity in its window, and completeness apart from both: one day
    // without a figure makes that window's figure unknown, not small.
    let mut sums: BTreeMap<String, [WindowSum; 3]> = BTreeMap::new();
    for day in days {
        let Some(date) = day.get("date").and_then(Value::as_str) else {
            continue;
        };
        let Some(items) = day.get("agentBreakdowns").and_then(Value::as_array) else {
            continue;
        };
        for item in items {
            let Some(name) = item.get("agent").and_then(Value::as_str) else {
                continue;
            };
            let Some(id) = crate::registry::usage_agent_id(name) else {
                continue;
            };
            // The summary may not list this agent (its tokens outlived its
            // transcripts): the daily rows still carry its activity, so it is
            // kept with an unknown session count rather than dropped.
            let entry = by_agent.entry(id.to_string()).or_default();
            if entry.last_used.as_deref().is_none_or(|seen| date > seen) {
                entry.last_used = Some(date.to_string());
            }
            let tokens = item.get("outputTokens").and_then(Value::as_u64);
            let cost = item
                .get("cost")
                .and_then(|cost| cost.get("microdollars"))
                .and_then(Value::as_u64)
                .map(|microdollars| microdollars as f64 / 1_000_000.0);
            let slots = sums
                .entry(id.to_string())
                .or_insert_with(|| [WindowSum::new(), WindowSum::new(), WindowSum::new()]);
            for (slot, cutoff) in slots.iter_mut().zip(&cutoffs) {
                if date < cutoff.as_str() {
                    continue;
                }
                slot.present = true;
                match tokens {
                    Some(tokens) => {
                        slot.window.tokens = Some(slot.window.tokens.unwrap_or(0) + tokens)
                    }
                    None => slot.tokens_complete = false,
                }
                match cost {
                    Some(cost) => {
                        slot.window.cost_usd = Some(slot.window.cost_usd.unwrap_or(0.0) + cost)
                    }
                    None => slot.cost_complete = false,
                }
            }
        }
    }
    for (id, slots) in sums {
        // No activity in any window: windows stay absent, exactly as for an
        // agent with no daily rows at all.
        if !slots.iter().any(|slot| slot.present) {
            continue;
        }
        let entry = by_agent.entry(id).or_default();
        let windows = entry.windows.get_or_insert_with(UsageWindows::default);
        if slots[0].present {
            windows.d7 = Some(slots[0].exact());
        }
        if slots[1].present {
            windows.d30 = Some(slots[1].exact());
        }
        if slots[2].present {
            windows.d365 = Some(slots[2].exact());
        }
    }
}

/// One window's running sum: the figures, whether any day landed in it, and
/// whether every day that did supplied a figure.
struct WindowSum {
    window: UsageWindow,
    present: bool,
    tokens_complete: bool,
    cost_complete: bool,
}

impl WindowSum {
    fn new() -> Self {
        Self {
            window: UsageWindow::default(),
            present: false,
            tokens_complete: true,
            cost_complete: true,
        }
    }

    /// The window to publish: a figure only when every contributing day had
    /// one, so a partial sum is never dressed as exact.
    fn exact(&self) -> UsageWindow {
        UsageWindow {
            tokens: self
                .tokens_complete
                .then(|| self.window.tokens.unwrap_or(0)),
            cost_usd: self
                .cost_complete
                .then(|| self.window.cost_usd.unwrap_or(0.0)),
        }
    }
}

/// The pre-usage-summary shape. It never carried per-agent cost here, but when
/// it does report tokens they are attached the same way.
fn absorb_analytics_summary(
    body: &Value,
    by_agent: &mut BTreeMap<String, AgentUsage>,
    unmapped: &mut BTreeMap<String, UnmappedHarness>,
) {
    let Some(agents) = body.get("agents") else {
        return;
    };
    let entries: Vec<(&str, &Value)> = match agents.as_array() {
        Some(list) => list
            .iter()
            .filter_map(|item| {
                item.get("name")
                    .and_then(Value::as_str)
                    .map(|name| (name, item))
            })
            .collect(),
        None => agents
            .as_object()
            .map(|map| {
                map.iter()
                    .map(|(name, item)| (name.as_str(), item))
                    .collect()
            })
            .unwrap_or_default(),
    };
    for (name, item) in entries {
        let tokens = item
            .get("output_tokens")
            .or_else(|| item.get("total_output_tokens"))
            .and_then(Value::as_u64);
        let cost = item
            .get("cost_usd")
            .or_else(|| item.get("cost"))
            .and_then(Value::as_f64);
        let Some(entry) = crate::registry::usage_agent_id(name).and_then(|id| by_agent.get_mut(id))
        else {
            let unknown = unmapped_entry(unmapped, name);
            unknown.sessions += item
                .get("sessions")
                .or_else(|| item.get("session_count"))
                .and_then(Value::as_u64)
                .unwrap_or(0);
            if let Some(tokens) = tokens {
                unknown.tokens = Some(tokens);
            }
            continue;
        };
        if let Some(tokens) = tokens {
            entry.tokens = Some(tokens);
        }
        if let Some(cost) = cost {
            entry.cost_usd = Some(cost);
        }
    }
}

fn discover(dir: &PathBuf) -> Option<Daemon> {
    let entries = std::fs::read_dir(dir).ok()?;
    // A killed daemon can leave its record behind: the newest file wins.
    let mut candidates: Vec<(std::time::SystemTime, Daemon)> = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if !name.starts_with("daemon.") || !name.ends_with(".json") {
            continue;
        }
        let modified = entry
            .metadata()
            .and_then(|meta| meta.modified())
            .unwrap_or(std::time::UNIX_EPOCH);
        let Ok(text) = std::fs::read_to_string(entry.path()) else {
            continue;
        };
        let Ok(value) = serde_json::from_str::<Value>(&text) else {
            continue;
        };
        let Some(addr) = value.get("address").and_then(|v| v.as_str()) else {
            continue;
        };
        let meta = value.get("metadata");
        let api_version = meta.and_then(|m| m.get("api_version")).and_then(|v| {
            v.as_str()
                .map(str::to_string)
                .or_else(|| v.as_u64().map(|n| n.to_string()))
        });
        let require_auth = meta
            .and_then(|m| m.get("require_auth"))
            .and_then(|v| v.as_str())
            .map(|s| s == "true")
            .unwrap_or(false);
        // Only loopback daemons are used; never reach across the network. The
        // same parser as the stored setting decides, so the two cannot disagree.
        if loopback_authority(&format!("http://{addr}")).is_err() {
            continue;
        }
        candidates.push((
            modified,
            Daemon {
                addr: addr.to_string(),
                api_version,
                require_auth,
            },
        ));
    }
    candidates.sort_by_key(|(modified, _)| std::cmp::Reverse(*modified));
    candidates.into_iter().next().map(|(_, daemon)| daemon)
}

/// Read the token at call time. Never logged, never stored. Parsed as TOML, so
/// a comment, a quoted value and a key that merely starts with `auth_token`
/// are all read the way the daemon wrote them.
fn read_token(dir: &Path) -> Option<String> {
    let text = std::fs::read_to_string(dir.join("config.toml")).ok()?;
    let doc = text.parse::<toml_edit::DocumentMut>().ok()?;
    doc.get("auth_token")?.as_str().map(str::to_string)
}

fn http_get(addr: &str, path: &str, token: Option<&str>) -> Result<(u16, Value), HttpErr> {
    if token.is_some_and(|value| !crate::secrets::header_value_ok(value)) {
        return Err(HttpErr::other("the token contains a line break"));
    }
    let mut stream = connect(addr)?;
    let mut request = format!(
        "GET {path} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\nAccept: application/json\r\nAccept-Encoding: identity\r\n"
    );
    if let Some(token) = token {
        request.push_str(&format!("Authorization: Bearer {token}\r\n"));
    }
    request.push_str("\r\n");

    stream.write_all(request.as_bytes())?;
    // A daemon that streams without end must not grow this process: one byte
    // over the cap is enough to know the response is not ours to parse.
    let mut raw = Vec::new();
    (&mut stream)
        .take(MAX_RESPONSE as u64 + 1)
        .read_to_end(&mut raw)?;
    if raw.len() > MAX_RESPONSE {
        return Err(HttpErr::other("the response is too large"));
    }

    let text = String::from_utf8_lossy(&raw);
    let (head, body) = text.split_once("\r\n\r\n").unwrap_or((text.as_ref(), ""));
    let status: u16 = head
        .lines()
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);

    // De-chunk if the server ignored Accept-Encoding and used chunked framing.
    let body = if head
        .to_ascii_lowercase()
        .contains("transfer-encoding: chunked")
    {
        dechunk(body.as_bytes())
    } else {
        body.as_bytes().to_vec()
    };

    let value = serde_json::from_slice(&body).unwrap_or(Value::Null);
    Ok((status, value))
}

/// The authority of a loopback endpoint, with a port. `config::normalize_url`
/// is the one place that decides what a valid endpoint is.
fn loopback_authority(raw: &str) -> Result<String, String> {
    let canonical = crate::config::normalize_url(raw)?;
    let authority = canonical.strip_prefix("http://").unwrap_or(&canonical);
    let port = if authority.starts_with('[') {
        authority.rsplit_once("]:").map(|(_, port)| port)
    } else {
        authority.rsplit_once(':').map(|(_, port)| port)
    };
    match port.and_then(|port| port.parse::<u16>().ok()) {
        Some(port) if port > 0 => Ok(authority.to_string()),
        _ => Err(format!(
            "{authority} needs a port, for example 127.0.0.1:8080"
        )),
    }
}

fn connect(addr: &str) -> Result<TcpStream, HttpErr> {
    // Resolve every address, then connect only to a socket that is loopback.
    // Sending the bearer token after checking a hostname prefix would let a name
    // that resolves off-machine receive it. `localhost` can resolve to `::1`
    // first while the daemon listens on `127.0.0.1`, so try each candidate.
    let mut last_error = None;
    for candidate in addr.to_socket_addrs()? {
        if !candidate.ip().is_loopback() {
            continue;
        }
        match TcpStream::connect_timeout(&candidate, TIMEOUT) {
            Ok(stream) => {
                // The connect timeout covers only the handshake. A listener that
                // accepts and then says nothing would otherwise wedge the
                // caller forever.
                stream.set_read_timeout(Some(TIMEOUT))?;
                stream.set_write_timeout(Some(TIMEOUT))?;
                return Ok(stream);
            }
            Err(error) => last_error = Some(error),
        }
    }
    Err(last_error.map(HttpErr::from).unwrap_or_else(|| {
        HttpErr::other("the endpoint does not resolve to a loopback address; no token was sent")
    }))
}

/// The declared body size of the response, in bytes. Agents View answers in
/// small JSON documents; anything this large is not a summary this build reads.
const MAX_RESPONSE: usize = 8 << 20;

/// De-chunk over bytes, not `str`: the server's chunk size counts bytes, so a
/// boundary can fall inside a multi-byte character, and slicing a string there
/// would panic.
fn dechunk(body: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut rest = body;
    while let Some(split) = rest.windows(2).position(|window| window == b"\r\n") {
        let size_line = &rest[..split];
        let tail = &rest[split + 2..];
        // A size line may carry extensions (`a;ext=1`); only the size counts.
        let size_text = size_line.split(|byte| *byte == b';').next().unwrap_or(b"");
        let Ok(size_text) = std::str::from_utf8(size_text) else {
            break;
        };
        let Ok(size) = usize::from_str_radix(size_text.trim(), 16) else {
            // A line this build cannot read: keep what was read and stop rather
            // than inventing a boundary for the rest.
            break;
        };
        if size == 0 {
            // Trailers follow the last chunk; the body ends before them.
            break;
        }
        let take = tail.len().min(size);
        out.extend_from_slice(&tail[..take]);
        rest = &tail[take..];
        while rest.starts_with(b"\r\n") {
            rest = &rest[2..];
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_loopback_endpoint_with_a_port_is_used() {
        assert_eq!(
            loopback_authority("http://127.0.0.1:8080").unwrap(),
            "127.0.0.1:8080"
        );
        assert_eq!(
            loopback_authority("http://localhost:8080/").unwrap(),
            "localhost:8080"
        );
        assert!(loopback_authority("http://example.com:8080").is_err());
        assert!(loopback_authority("https://127.0.0.1:8080").is_err());
        assert!(loopback_authority("http://127.0.0.1").is_err());
    }

    #[test]
    fn the_fleet_total_needs_a_count_from_every_reported_agent() {
        let mut by: BTreeMap<String, AgentUsage> = BTreeMap::new();
        assert_eq!(total_sessions(&by, &[]), None);
        by.insert(
            "a".into(),
            AgentUsage {
                sessions: Some(2),
                ..Default::default()
            },
        );
        by.insert("b".into(), AgentUsage::default());
        assert_eq!(total_sessions(&by, &[]), None, "b has no count to add");
        by.get_mut("b").expect("b is there").sessions = Some(3);
        assert_eq!(total_sessions(&by, &[]), Some(5));

        // An unmapped harness is still a session the fleet spent.
        let unmapped = [UnmappedHarness {
            name: "other".into(),
            sessions: 4,
            tokens: None,
        }];
        assert_eq!(total_sessions(&by, &unmapped), Some(9));
    }

    fn summary() -> Value {
        serde_json::json!({
            "agentTotals": [
                { "agent": "codex", "outputTokens": 10, "cost": { "microdollars": 500_000 } },
                { "agent": "deepseek-tui", "outputTokens": 7, "cost": { "microdollars": 0 } }
            ],
            "totals": { "outputTokens": 17 },
            "daily": [
                { "date": "2026-12-01", "agentBreakdowns": [{ "agent": "codex" }] },
                { "date": "2026-12-05", "agentBreakdowns": [{ "agent": "codex" }] },
                { "date": "2026-11-20", "agentBreakdowns": [{ "agent": "codex" }] }
            ]
        })
    }

    #[test]
    fn a_chunk_extension_and_a_trailer_do_not_lose_the_body() {
        assert_eq!(dechunk(b"5;foo=bar\r\nhello\r\n0\r\n"), b"hello");
        assert_eq!(
            dechunk(b"5\r\nhello\r\n0\r\nX-Trailer: v\r\n"),
            b"hello",
            "the body ends at the last chunk, not after the trailers"
        );
    }

    #[test]
    fn a_size_line_this_build_cannot_read_keeps_what_was_read() {
        assert_eq!(dechunk(b"2\r\nok\r\nzz\r\nrest"), b"ok");
    }

    /// A chunk boundary inside a multi-byte character is a byte split, not a
    /// character split: the bytes are reassembled before any decoding.
    #[test]
    fn a_chunk_boundary_inside_a_character_keeps_its_bytes() {
        let text = "héllo";
        let bytes = text.as_bytes();
        // `h` then the two bytes of `é`, with the size counting bytes.
        let body = [
            b"1\r\n",
            &bytes[..1],
            b"\r\n2\r\n",
            &bytes[1..3],
            b"\r\n3\r\n",
            &bytes[3..],
            b"\r\n0\r\n",
        ]
        .concat();
        let decoded = String::from_utf8(dechunk(&body)).expect("the bytes are valid UTF-8");
        assert_eq!(decoded, text);
    }

    #[test]
    fn the_token_is_read_as_toml() {
        let dir = std::env::temp_dir().join(format!("atb-usage-token-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("config.toml"),
            "# the daemon writes this\nauth_token_extra = \"shadow\"\nauth_token = \"secret\"\n",
        )
        .unwrap();
        assert_eq!(read_token(&dir).as_deref(), Some("secret"));

        std::fs::write(dir.join("config.toml"), "auth_token = [\n").unwrap();
        assert_eq!(read_token(&dir), None, "a malformed file is not a panic");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The advertised version is compared to the minimum; a newer daemon is
    /// accepted because the API is additive-only.
    #[test]
    fn the_api_version_gate_names_old_and_unreadable_versions() {
        let daemon = |version: Option<&str>| Daemon {
            addr: "127.0.0.1:1".into(),
            api_version: version.map(str::to_string),
            require_auth: false,
        };
        assert!(api_version_gate(None).is_ok());
        assert!(api_version_gate(Some(&daemon(Some("1")))).is_ok());
        assert!(
            api_version_gate(Some(&daemon(Some("999")))).is_ok(),
            "the API is additive-only"
        );
        assert!(matches!(
            api_version_gate(Some(&daemon(Some("0")))),
            Err((UsageCause::ApiVersionNotUnderstood, _))
        ));
        assert!(matches!(
            api_version_gate(Some(&daemon(None))),
            Err((UsageCause::ApiVersionNotUnderstood, _))
        ));
    }

    /// A killed daemon can leave its record behind: the newest file wins, not
    /// whichever `read_dir` happens to list first.
    #[test]
    fn the_newest_daemon_record_wins() {
        let dir = std::env::temp_dir().join(format!("atb-usage-daemon-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let record = |name: &str, addr: &str| {
            let path = dir.join(name);
            std::fs::write(
                &path,
                format!("{{\"address\":\"{addr}\",\"metadata\":{{}}}}"),
            )
            .unwrap();
            path
        };
        let old = record("daemon.old.json", "127.0.0.1:1111");
        record("daemon.new.json", "127.0.0.1:2222");
        std::fs::File::options()
            .write(true)
            .open(&old)
            .unwrap()
            .set_modified(std::time::SystemTime::now() - std::time::Duration::from_secs(60))
            .unwrap();

        let found = discover(&dir).expect("one record");
        assert_eq!(found.addr, "127.0.0.1:2222");

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Daily rows carry activity for an agent the summary did not list: keep it
    /// with an unknown session count rather than dropping the tokens.
    #[test]
    fn a_daily_agent_the_summary_did_not_list_keeps_its_activity() {
        let mut by_agent = std::collections::BTreeMap::new();
        let body = serde_json::json!({
            "daily": [{
                "date": "2026-12-14",
                "agentBreakdowns": [{
                    "agent": "kilo",
                    "outputTokens": 10,
                    "cost": { "microdollars": 5000 }
                }]
            }]
        });
        absorb_daily(&body, &mut by_agent, "2026-12-14");

        let entry = by_agent.get("kilo").expect("kept");
        assert_eq!(entry.sessions, None, "a session count was never given");
        assert_eq!(entry.last_used.as_deref(), Some("2026-12-14"));
        let windows = entry.windows.as_ref().expect("windows");
        assert_eq!(windows.d7.as_ref().unwrap().tokens, Some(10));
    }

    #[test]
    fn a_timeout_is_not_a_daemon_that_is_not_running() {
        let timed_out = HttpErr::from(io::Error::new(io::ErrorKind::TimedOut, "timed out"));
        let refused = HttpErr::from(io::Error::new(io::ErrorKind::ConnectionRefused, "refused"));
        assert_eq!(cause_for(&timed_out), UsageCause::Timeout);
        assert_eq!(cause_for(&refused), UsageCause::DaemonNotRunning);
    }

    #[test]
    fn agents_endpoint_counts_sessions_and_names_unmapped_harnesses() {
        let body = serde_json::json!({ "agents": [
            { "name": "codex", "session_count": 3 },
            { "name": "freebuff", "session_count": 70 },
            { "name": "deepseek-tui", "session_count": 4 }
        ]});
        let mut by_agent = BTreeMap::new();
        let mut unmapped = BTreeMap::new();
        assert!(
            absorb_agents(&body, &mut by_agent, &mut unmapped),
            "a body with the list was read"
        );
        assert_eq!(by_agent["codex"].sessions, Some(3));
        // Agents View's `freebuff` is the CLI, not the desktop app.
        assert_eq!(by_agent["freebuff-cli"].sessions, Some(70));
        assert!(!by_agent.contains_key("freebuff"));
        assert_eq!(unmapped["deepseek-tui"].sessions, 4);
    }

    #[test]
    fn a_failed_agents_read_is_retried_once() {
        let mut attempts = 0;
        let mut by_agent = BTreeMap::new();
        let mut unmapped = BTreeMap::new();
        let outcome = read_agents(
            || {
                attempts += 1;
                if attempts == 1 {
                    Err(HttpErr::other("timed out"))
                } else {
                    Ok((
                        200,
                        serde_json::json!({ "agents": [{ "name": "codex", "session_count": 3 }] }),
                    ))
                }
            },
            &mut by_agent,
            &mut unmapped,
        );
        assert!(matches!(outcome, AgentsOutcome::Read));
        assert_eq!(attempts, 2, "one retry is enough");
        assert_eq!(by_agent["codex"].sessions, Some(3));
    }

    #[test]
    fn two_failed_agents_reads_keep_the_reason() {
        let mut attempts = 0;
        let mut by_agent = BTreeMap::new();
        let mut unmapped = BTreeMap::new();
        let outcome = read_agents(
            || {
                attempts += 1;
                Ok((503, Value::Null))
            },
            &mut by_agent,
            &mut unmapped,
        );
        assert_eq!(attempts, 2);
        match outcome {
            AgentsOutcome::Unread(reason) => {
                assert_eq!(reason, "answered HTTP 503");
            }
            _ => panic!("an unread list must say why"),
        }
    }

    #[test]
    fn a_rejected_token_is_not_retried() {
        let mut attempts = 0;
        let mut by_agent = BTreeMap::new();
        let mut unmapped = BTreeMap::new();
        let outcome = read_agents(
            || {
                attempts += 1;
                Ok((401, Value::Null))
            },
            &mut by_agent,
            &mut unmapped,
        );
        assert_eq!(attempts, 1, "credentials do not improve on a retry");
        assert!(matches!(outcome, AgentsOutcome::TokenRejected));
    }

    #[test]
    fn a_200_without_the_agents_list_was_not_read() {
        // A shape this build does not recognise must not be mistaken for "no
        // harness has sessions", or its summary-only agents get a false zero.
        for body in [
            serde_json::json!({}),
            serde_json::json!({ "agents": { "codex": 3 } }),
            serde_json::json!({ "agents": null }),
        ] {
            let mut by_agent = BTreeMap::new();
            let mut unmapped = BTreeMap::new();
            assert!(!absorb_agents(&body, &mut by_agent, &mut unmapped));
            assert!(by_agent.is_empty() && unmapped.is_empty());
        }
        // An empty list is a real read: the daemon is saying nothing has run.
        let mut by_agent = BTreeMap::new();
        let mut unmapped = BTreeMap::new();
        assert!(absorb_agents(
            &serde_json::json!({ "agents": [] }),
            &mut by_agent,
            &mut unmapped
        ));
        assert!(by_agent.is_empty() && unmapped.is_empty());
    }

    #[test]
    fn a_summary_only_agent_keeps_its_usage() {
        // Usage can outlive the transcripts, so the summary names an agent that
        // `/api/v1/agents` has no row for; it must not vanish with them.
        let body = serde_json::json!({
            "agentTotals": [{ "agent": "commandcode", "outputTokens": 1200 }],
            "totals": { "outputTokens": 1200 },
            "daily": [{ "date": "2026-12-05", "agentBreakdowns": [{ "agent": "commandcode" }] }]
        });
        let mut by_agent = BTreeMap::new();
        let mut unmapped = BTreeMap::new();
        absorb_usage_summary(&body, &mut by_agent, &mut unmapped, true);
        absorb_daily(&body, &mut by_agent, "2026-12-10");
        let commandcode = &by_agent["commandcode"];
        assert_eq!(commandcode.sessions, Some(0));
        assert_eq!(commandcode.tokens, Some(1200));
        assert_eq!(commandcode.last_used.as_deref(), Some("2026-12-05"));
        assert!(unmapped.is_empty(), "a mapped name is not unmapped");
    }

    /// One day without a figure makes the whole window's figure unknown, not
    /// smaller; presence is still recorded.
    #[test]
    fn a_day_without_a_figure_makes_the_window_unknown() {
        let body = serde_json::json!({
            "daily": [
                { "date": "2026-12-09", "agentBreakdowns": [{ "agent": "codex", "outputTokens": 100, "cost": { "microdollars": 1_000_000 } }] },
                { "date": "2026-12-08", "agentBreakdowns": [{ "agent": "codex" }] }
            ]
        });
        let mut by_agent = BTreeMap::from([("codex".to_string(), AgentUsage::default())]);
        absorb_daily(&body, &mut by_agent, "2026-12-10");

        let d7 = by_agent["codex"]
            .windows
            .as_ref()
            .expect("windows")
            .d7
            .as_ref()
            .expect("present");
        assert_eq!(d7.tokens, None, "a partial sum is not exact");
        assert_eq!(d7.cost_usd, None);
    }

    /// Activity older than every window leaves the windows absent, not an
    /// empty set: the same as an agent with no daily rows at all.
    #[test]
    fn old_activity_keeps_windows_absent() {
        let body = serde_json::json!({
            "daily": [{
                "date": "2024-12-10",
                "agentBreakdowns": [{ "agent": "codex", "outputTokens": 5 }]
            }]
        });
        let mut by_agent = BTreeMap::new();
        absorb_daily(&body, &mut by_agent, "2026-12-10");
        assert!(by_agent["codex"].windows.is_none());
    }

    #[test]
    fn daily_breakdowns_sum_into_trailing_windows() {
        // Today is 2026-12-10: the 7-day window starts 12-04, the 30-day
        // 11-11, the year 2025-12-11. Days outside a window never enter it.
        let body = serde_json::json!({
            "daily": [
                { "date": "2026-12-09", "agentBreakdowns": [{ "agent": "codex", "outputTokens": 100, "cost": { "microdollars": 1_000_000 } }] },
                { "date": "2026-12-01", "agentBreakdowns": [{ "agent": "codex", "outputTokens": 50, "cost": { "microdollars": 500_000 } }] },
                { "date": "2026-01-15", "agentBreakdowns": [{ "agent": "codex", "outputTokens": 25, "cost": { "microdollars": 250_000 } }] },
                { "date": "2025-06-01", "agentBreakdowns": [{ "agent": "codex", "outputTokens": 10, "cost": { "microdollars": 100_000 } }] },
                { "date": "2026-12-09", "agentBreakdowns": [{ "agent": "pi" }] }
            ]
        });
        let mut by_agent = BTreeMap::from([
            ("codex".to_string(), AgentUsage::default()),
            ("pi".to_string(), AgentUsage::default()),
        ]);
        absorb_daily(&body, &mut by_agent, "2026-12-10");

        let windows = by_agent["codex"].windows.as_ref().expect("windows summed");
        let d7 = windows.d7.as_ref().expect("last 7 days");
        assert_eq!(d7.tokens, Some(100));
        assert_eq!(d7.cost_usd, Some(1.0));
        let d30 = windows.d30.as_ref().expect("last 30 days");
        assert_eq!(d30.tokens, Some(150));
        assert_eq!(d30.cost_usd, Some(1.5));
        let d365 = windows.d365.as_ref().expect("last year");
        assert_eq!(d365.tokens, Some(175));
        assert_eq!(d365.cost_usd, Some(1.75));

        // Activity with no figures still records presence in its windows.
        let pi = by_agent["pi"].windows.as_ref().expect("pi windows");
        assert!(pi.d7.is_some(), "pi was active, unmeasured");
        assert_eq!(pi.d7.as_ref().expect("d7").tokens, None);
    }

    #[test]
    fn settings_name_every_provider_agents_view_parses() {
        // `/api/v1/settings` lists providers that found no sessions too, which
        // is the only way to tell "nothing recorded" from "not watched at
        // all". The real payload also carries the daemon's auth token; only
        // provider ids are read.
        let body = serde_json::json!({
            "session_providers": [
                { "id": "codex" },
                { "id": "codebuff" },
                { "id": "vscode-copilot" },
                { "id": "gemini" }
            ],
            "disabled_agents": ["gemini"],
            "auth_token": "never-persisted"
        });
        let by_agent = BTreeMap::from([("hanzo".to_string(), AgentUsage::default())]);
        let monitored = absorb_providers(&body, &by_agent).expect("providers listed");
        assert!(monitored.contains(&"codex".to_string()));
        assert!(
            monitored.contains(&"freebuff-cli".to_string()),
            "codebuff is the provider behind the Freebuff CLI"
        );
        assert!(
            monitored.contains(&"vscode".to_string()),
            "VS Code Copilot sessions belong to VS Code"
        );
        assert!(
            monitored.contains(&"hanzo".to_string()),
            "an agent with sessions is watched even when its provider is unlisted"
        );
        assert!(
            !monitored.contains(&"gemini".to_string()),
            "a provider switched off in Agents View is not watched"
        );
        assert!(!monitored.contains(&"continue".to_string()));
        assert!(
            !monitored.iter().any(|id| id.contains("never-persisted")),
            "no value from the payload is carried out"
        );
    }

    #[test]
    fn a_settings_payload_without_providers_stays_unknown() {
        let body = serde_json::json!({ "disabled_agents": [] });
        assert_eq!(absorb_providers(&body, &BTreeMap::new()), None);
    }

    #[test]
    fn an_unread_agents_list_does_not_make_a_summary_only_agent_zero() {
        // A timeout on `/api/v1/agents` says nothing about the session count,
        // and writing 0 here showed 3 tokens beside "0 sessions" for Forge and
        // raised a false unused-agent finding for an installed harness.
        let body = serde_json::json!({
            "agentTotals": [{ "agent": "forge", "outputTokens": 463 }],
            "totals": { "outputTokens": 463 }
        });
        let mut by_agent = BTreeMap::new();
        let mut unmapped = BTreeMap::new();
        absorb_usage_summary(&body, &mut by_agent, &mut unmapped, false);
        assert_eq!(by_agent["forge"].sessions, None, "unknown, not zero");
        assert_eq!(by_agent["forge"].tokens, Some(463));

        let mut by_agent = BTreeMap::new();
        let mut unmapped = BTreeMap::new();
        absorb_usage_summary(&body, &mut by_agent, &mut unmapped, true);
        assert_eq!(by_agent["forge"].sessions, Some(0), "an omission is a zero");
    }

    #[test]
    fn summary_fills_tokens_cost_and_last_used() {
        let mut by_agent = BTreeMap::from([(
            "codex".to_string(),
            AgentUsage {
                sessions: Some(3),
                ..Default::default()
            },
        )]);
        let mut unmapped = BTreeMap::new();
        let total = absorb_usage_summary(&summary(), &mut by_agent, &mut unmapped, true);
        absorb_daily(&summary(), &mut by_agent, "2026-12-10");
        let codex = &by_agent["codex"];
        assert_eq!(codex.sessions, Some(3), "the agents list's count is kept");
        assert_eq!(codex.tokens, Some(10));
        assert_eq!(codex.cost_usd, Some(0.5));
        assert_eq!(codex.last_used.as_deref(), Some("2026-12-05"));
        assert_eq!(total, Some(17));
        assert_eq!(unmapped["deepseek-tui"].tokens, Some(7));
    }
}
