//! parse: a part of the usage read.

use super::client::HttpErr;
use super::*;

/// Which cause a failed request reports: only a timeout is constructed here as
/// `Timeout`, because a refusal is a daemon that is not running.
pub(super) fn cause_for(error: &HttpErr) -> UsageCause {
    if error.is_timeout() {
        UsageCause::Timeout
    } else {
        UsageCause::DaemonNotRunning
    }
}

/// A harness Agents View names that maps to no registry row. Keeping it makes
/// the gap between the agent rows and the fleet total explainable.
pub(super) fn unmapped_entry<'a>(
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

/// `/api/v1/agents`: the session count that matches `/api/v1/sessions` when both
/// are asked to include one-shot sessions.
///
/// Returns whether the body actually carried the list: an empty array is a read
/// list (nothing has sessions), while a 200 with another shape is not, and
/// callers must not read a zero out of it.
pub(super) fn absorb_agents(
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
pub(super) fn absorb_providers(
    body: &Value,
    by_agent: &BTreeMap<String, AgentUsage>,
) -> Option<Vec<String>> {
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
pub(super) fn absorb_usage_summary(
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
pub(super) fn absorb_daily(body: &Value, by_agent: &mut BTreeMap<String, AgentUsage>, today: &str) {
    let Some(days) = body.get("daily").and_then(Value::as_array) else {
        return;
    };
    // The caller passes the full ISO stamp; the date part is all a window
    // needs, and a short or malformed value is refused rather than sliced.
    let today = today.get(..10).unwrap_or(today);
    let (Some(d7), Some(d30), Some(d365)) = (
        crate::time::date_minus_days(today, 6),
        crate::time::date_minus_days(today, 29),
        crate::time::date_minus_days(today, 364),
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
pub(super) fn absorb_analytics_summary(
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
        let Some(entry) = crate::registry::usage_agent_id(name)
            .map(|id| by_agent.entry(id.to_string()).or_default())
        else {
            // A name that maps to no registry id is the only unmapped case.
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
