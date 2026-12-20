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

mod client;
mod daemon;
mod parse;

use client::{http_get, HttpErr};
pub use daemon::start_daemon;
use daemon::{discover, read_token, Daemon};
use parse::{
    absorb_agents, absorb_analytics_summary, absorb_daily, absorb_providers, absorb_usage_summary,
    cause_for,
};

const TIMEOUT: Duration = Duration::from_millis(1200);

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

/// Poll after a start: a fixed delay is either longer than needed or shorter
/// than the start takes, and the daemon answers when it is ready.
pub fn fetch_when_ready() -> UsageState {
    const STEP: std::time::Duration = std::time::Duration::from_millis(200);
    const LIMIT: std::time::Duration = std::time::Duration::from_secs(5);
    let start = std::time::Instant::now();
    loop {
        // The deadline is checked before a probe, not only after one: each
        // probe is bounded, so the loop overshoots LIMIT by at most one.
        if start.elapsed() >= LIMIT {
            return fetch();
        }
        let usage = fetch();
        if usage.available {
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
            let today = crate::time::iso_now();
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

    /// The analytics fallback (old daemon) must not call a registry harness
    /// unmapped just because its row does not exist yet.
    #[test]
    fn a_known_harness_in_the_fallback_keeps_its_row() {
        let body = serde_json::json!({
            "agents": [{ "name": "codex", "output_tokens": 5, "cost_usd": 0.25 }]
        });
        let mut by_agent = BTreeMap::new();
        let mut unmapped = BTreeMap::new();
        absorb_analytics_summary(&body, &mut by_agent, &mut unmapped);

        let codex = by_agent.get("codex").expect("the registry row exists");
        assert_eq!(codex.tokens, Some(5));
        assert_eq!(codex.cost_usd, Some(0.25));
        assert_eq!(
            codex.sessions, None,
            "no session count is invented from the summary"
        );
        assert!(unmapped.is_empty(), "{unmapped:?}");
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
