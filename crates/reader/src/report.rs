//! What was read, in the two plain documents an interface receives: the present limits of each AI,
//! and its use by day and model. Both are version 1; their form is the contract between who reads
//! and who draws, and neither knows the other.

use crate::ask::{AskError, Moments};
use crate::reading::{AiReading, Attempt, Local};
use monitor_core::conversation::Context;
use monitor_core::cost::EURO;
use monitor_core::daily::{DailyUse, Day, DayUse};
use monitor_core::egress::EgressError;
use monitor_core::fetch::{FetchError, ReadResult, RouteReading};
use monitor_core::plan::State;
use monitor_core::quota::{percent_used, Limit};
use monitor_core::recipe::Reading;
use serde_json::{json, Value};
use std::cmp::Reverse;
use std::collections::{BTreeSet, HashMap};

const VERSION: u8 = 1;
/// The reading that says which models are in memory.
pub const MODEL_NAMES: &str = "model_names";
const GIGABYTE: f64 = 1e9;
/// A model that leaves the memory later than this stays there for good.
const LONGEST_WAIT: i64 = 30 * 86_400;
/// The clock of a service can be a little behind this one: a window has ended for both after this.
const CLOCK_MARGIN: i64 = 60;
/// The windows of an account: when all of them end at the same moments, two accounts are one.
const WINDOWS: usize = 2;

/// A number that also says when it resets is worth one read this much later that does not.
const RESET_WORTH: i64 = 30 * 60;
/// Two numbers told within this can be compared.
const SAME_TIME: i64 = 5 * 60;
/// Two accounts can both have used next to nothing: below this, equal numbers say nothing.
const TELLING: f64 = 5.0;
/// Between two readings at the same time the week of one account moves less than this.
const WEEK_MOVES: f64 = 3.0;

/// The limits found and those already reset: the second ones say that new data are awaited. Of two
/// with the same window, from two sources, the one read last, unless one read shortly before also
/// says when it resets; the shortest window comes first.
fn limits_of<'a>(results: impl Iterator<Item = &'a ReadResult> + Clone) -> Vec<Limit> {
    let outcomes = || results.clone().flat_map(|result| &result.outcome);
    let present = outcomes()
        .flat_map(|outcome| &outcome.readings)
        .filter_map(|(_, reading)| match reading {
            Reading::Limit(limit) => Some(*limit),
            _ => None,
        });
    let expired = outcomes().flat_map(|outcome| outcome.expired.iter().copied());
    let mut limits: Vec<Limit> = present.chain(expired).collect();
    let worth = |limit: &Limit| {
        let more = limit.resets_at.map_or(0, |_| RESET_WORTH);
        limit.read_at.saturating_add(more)
    };
    limits.sort_by_key(|limit| (limit.window_minutes, Reverse(worth(limit))));
    limits.dedup_by_key(|limit| limit.window_minutes);
    limits
}

/// Without the length of its window a limit cannot be told from the others. One that is no longer
/// good always has the instant it ended.
fn limit_json(limit: &Limit, now_unix: i64) -> Option<Value> {
    let minutes = limit.window_minutes?;
    let ended = Some(limit.good_until()).filter(|end| *end <= now_unix);
    Some(json!({
        "usedPercent": limit.used_percent,
        "windowMinutes": minutes,
        "resetsAt": ended.or(limit.resets_at),
    }))
}

/// The limits of the account the entry is for.
fn own_results(found: &AiReading) -> &[ReadResult] {
    match found.attempts.last() {
        Some(Attempt::Read { reading, .. }) => &reading.results,
        _ => &[],
    }
}

/// The limits of the other account; none after it was not used for as long as its longest window.
fn other_results(found: &AiReading, now_unix: i64) -> &[ReadResult] {
    let other = local_of(found).map_or(&[][..], |local| &local.other);
    let limits = limits_of(other.iter());
    let in_use = limits.iter().any(|limit| limit.good_until() > now_unix);
    if in_use {
        other
    } else {
        &[]
    }
}

/// Whether the two accounts of an AI are one, from when their windows end; `None` while this does
/// not say it, as when one of them has not been used since a reset.
fn is_one(own: &[Limit], other: &[Limit], now_unix: i64) -> Option<bool> {
    let end = |limit: &Limit| limit.resets_at.filter(|end| *end > now_unix);
    let same = |one: &Limit| {
        let mut other = other.iter();
        let other = other.find(|other| other.window_minutes == one.window_minutes)?;
        Some((end(one)? - end(other)?).abs() <= CLOCK_MARGIN)
    };
    let same: Vec<bool> = own.iter().filter_map(same).collect();
    if same.contains(&false) {
        Some(false)
    } else {
        (same.len() >= WINDOWS).then_some(true)
    }
}

/// The same from the numbers alone, for a source that never says when a window ends: they are told
/// at the same time, and the longest window says no while all of them say yes.
fn is_one_by_numbers(own: &[Limit], other: &[Limit]) -> Option<bool> {
    let pair = |one: &Limit| {
        let mut other = other.iter();
        let other = other.find(|other| other.window_minutes == one.window_minutes)?;
        let comparable = (one.read_at - other.read_at).abs() <= SAME_TIME;
        comparable.then_some((one.used_percent, other.used_percent))
    };
    let pairs: Vec<(f64, f64)> = own.iter().filter_map(pair).collect();
    let apart = |(one, other): &(f64, f64)| (one - other).abs();
    if pairs.len() < WINDOWS {
        None
    } else if pairs.last().is_some_and(|last| apart(last) > WEEK_MOVES) {
        Some(false)
    } else {
        let same = |pair: &(f64, f64)| apart(pair) <= 1.0 && pair.0.min(pair.1) >= TELLING;
        pairs.iter().all(same).then_some(true)
    }
}

/// For each AI with two accounts here, whether they are one, when it can be told.
pub fn one_account(found: &[AiReading], now_unix: i64) -> Vec<(&str, bool)> {
    let one = |one: &'_ AiReading| {
        let own = limits_of(own_results(one).iter());
        let other = limits_of(other_results(one, now_unix).iter());
        is_one(&own, &other, now_unix).or_else(|| {
            let good = |limits: &[Limit]| {
                let good = limits.iter().filter(|limit| limit.good_until() > now_unix);
                good.copied().collect::<Vec<_>>()
            };
            // Two that say when they end were already compared.
            let silent = other.iter().any(|limit| limit.resets_at.is_none());
            silent.then(|| is_one_by_numbers(&good(&own), &good(&other)))?
        })
    };
    let known = found.iter();
    known
        .filter_map(|ai| Some((ai.plan.ai.as_str(), one(ai)?)))
        .collect()
}

/// Nothing is known here of the account of the command line program, only of the one of the app.
pub fn only_app(found: &AiReading, now_unix: i64) -> bool {
    let used = local_of(found).and_then(|local| local.latest.last_use());
    used.is_none()
        && limits_of(own_results(found).iter()).is_empty()
        && !other_results(found, now_unix).is_empty()
}

/// The state, when it was read and the limits. A quota that should be there and is not known is
/// not available, which is not the same as having none.
fn quota_of(
    found: &AiReading,
    limits: &[Limit],
    now_unix: i64,
) -> (&'static str, Option<i64>, Vec<Value>) {
    let nothing = ("unavailable", None, Vec::new());
    let Some(Attempt::Read { reading, local, .. }) = found.attempts.last() else {
        return nothing;
    };
    let shown: Vec<Value> = limits
        .iter()
        .filter_map(|limit| limit_json(limit, now_unix))
        .collect();
    if !shown.is_empty() {
        // The oldest one, so that no value looks newer than it is.
        let read_at = limits.iter().map(|limit| limit.read_at).min();
        ("ready", read_at, shown)
    } else if !local.has_limits && reading.data_state().usable() {
        ("no_limit", Some(now_unix), shown)
    } else {
        nothing
    }
}

/// Every AI of this machine, in the order of the catalog.
fn on_this_machine(found: &[AiReading]) -> Vec<&AiReading> {
    let hidden = [State::NotPresent, State::Disabled];
    let mut present: Vec<&AiReading> = found
        .iter()
        .filter(|one| !hidden.contains(&one.plan.state))
        .collect();
    present.sort_by_key(|one| one.rank);
    present
}

/// What the last route read gives besides its readings.
fn local_of(found: &AiReading) -> Option<&Local> {
    found
        .attempts
        .iter()
        .rev()
        .find_map(|attempt| match attempt {
            Attempt::Read { local, .. } => Some(local.as_ref()),
            Attempt::Skipped { .. } => None,
        })
}

fn moments_of(found: &AiReading, now_unix: i64) -> Moments {
    let limits = limits_of(own_results(found).iter());
    let ends = limits.iter().map(Limit::good_until);
    Moments {
        used: local_of(found).and_then(|local| local.latest.last_use()),
        reset: ends.filter(|end| end + CLOCK_MARGIN <= now_unix).max(),
        // The oldest one: a window that is not told again must still be asked about.
        told: limits.iter().map(|limit| limit.read_at).min(),
    }
}

/// What is known of each AI that says when it is time to ask its program again.
pub fn last_moments(found: &[AiReading], now_unix: i64) -> HashMap<String, Moments> {
    let one = |one: &AiReading| (one.plan.ai.clone(), moments_of(one, now_unix));
    found.iter().map(one).collect()
}

fn context_json(context: &Context) -> Value {
    json!({
        "usedPercent": context.used_percent,
        "model": context.model,
        "effort": context.effort,
    })
}

/// What is known besides the limits.
fn facts_of(found: &AiReading) -> Value {
    let plan = local_of(found).and_then(|local| local.latest.plan());
    plan.map_or_else(|| json!({}), |plan| json!({ "plan": plan }))
}

/// Which conversations a provider of the snapshot is for.
#[derive(Clone, Copy, PartialEq)]
enum Of {
    Both,
    Own,
    Other,
}

/// How full the last conversation is.
fn context_of(found: &AiReading, of: Of) -> Option<Value> {
    let latest = &local_of(found)?.latest;
    let context = match of {
        Of::Both => latest.context(),
        Of::Own => latest.own_context(),
        Of::Other => latest.other_context(),
    };
    context.as_ref().map(context_json)
}

/// The value of the reading with this name, taken as what it should be.
fn value_of<T>(
    reading: &RouteReading,
    name: &str,
    take: impl Fn(&Reading) -> Option<T>,
) -> Option<T> {
    let outcomes = reading.results.iter().flat_map(|result| &result.outcome);
    let mut readings = outcomes.flat_map(|outcome| &outcome.readings);
    let (_, found) = readings.find(|(found, _)| found == name)?;
    take(found)
}

/// The models of a program that runs them on this machine: how many there are and, for each one in
/// memory, its size, its share of the graphics card and when it leaves. The names of the readings
/// are the ones the catalog gives them.
fn models_of(found: &AiReading, now_unix: i64) -> Option<Value> {
    let Some(Attempt::Read { reading, .. }) = found.attempts.last() else {
        return None;
    };
    let numbers = |name: &str| {
        let numbers = value_of(reading, name, |value| match value {
            Reading::Numbers(numbers) => Some(numbers.clone()),
            _ => None,
        });
        numbers.unwrap_or_default()
    };
    let installed = value_of(reading, "installed", |value| match value {
        Reading::Number(count) => Some(*count as u64),
        _ => None,
    })?;
    let names = value_of(reading, MODEL_NAMES, |value| match value {
        Reading::Texts(names) => Some(names.clone()),
        _ => None,
    })?;
    let instants = value_of(reading, "model_unloads_at", |value| match value {
        Reading::Instants(instants) => Some(instants.clone()),
        _ => None,
    });
    let instants = instants.unwrap_or_default();
    let (bytes, on_card) = (numbers("model_bytes"), numbers("model_gpu_bytes"));
    let model = |(index, name): (usize, &String)| {
        let size = bytes.get(index).copied();
        let share = size.and_then(|size| percent_used(*on_card.get(index)?, size));
        let soon = |at: &&i64| **at - now_unix <= LONGEST_WAIT;
        json!({
            "name": name,
            "gigabytes": size.map(|size| size / GIGABYTE),
            "gpuPercent": share,
            "unloadsAt": instants.get(index).filter(soon),
        })
    };
    let loaded: Vec<Value> = names.iter().enumerate().map(model).collect();
    Some(json!({"installed": installed, "memoryGigabytes": null, "loaded": loaded}))
}

/// Why the last question to a program had no good answer.
fn asking_problem(error: AskError) -> &'static str {
    match error {
        AskError::NoProgram => "no_program",
        AskError::NotStarted => "broken_program",
        AskError::TooLong => "too_long",
        AskError::BadAnswer => "no_answer",
        AskError::Paid => "stopped",
        AskError::Refused => "refused",
    }
}

/// What to tell the user about an AI that is here, as one of a few fixed names. Without a way to
/// read it there is nothing to tell: it is not a problem of the AI.
fn problem_of(
    found: &AiReading,
    state: &str,
    still_good: bool,
    app_alone: bool,
    failed: &[(String, AskError)],
) -> Option<&'static str> {
    let mut failed = failed.iter().filter(|(ai, _)| *ai == found.plan.ai);
    let asking = failed.next().map(|(_, error)| *error);
    if state != "unavailable" {
        // While limits from elsewhere are good, a program that is not there, or not used, is not missed.
        let is_missed = |error: &AskError| !(app_alone || *error == AskError::NoProgram);
        let missed = asking.filter(|error| !still_good || is_missed(error));
        return missed.map(asking_problem);
    }
    if found.broken {
        return Some("broken_program");
    }
    if let Some(error) = asking {
        return Some(asking_problem(error));
    }
    let Some(Attempt::Read { reading, .. }) = found.attempts.last() else {
        return None;
    };
    let silent =
        |error: &FetchError| matches!(error, FetchError::Egress(EgressError::Transport(_)));
    let mut errors = reading
        .results
        .iter()
        .map(|result| result.outcome.as_ref().err());
    let off = !reading.results.is_empty() && errors.all(|error| error.is_some_and(silent));
    Some(if off { "not_running" } else { "no_data" })
}

/// The other account of an AI, beside the one of its command line program.
fn other_json(found: &AiReading, now_unix: i64) -> Value {
    let limits = limits_of(other_results(found, now_unix).iter());
    let (state, read_at, limits) = quota_of(found, &limits, now_unix);
    json!({
        "id": format!("{}-app", found.plan.ai),
        "family": found.plan.ai,
        "account": "app",
        "name": found.name,
        "state": state,
        "readAt": read_at,
        "limits": limits,
        "context": context_of(found, Of::Other),
        "facts": {},
        "local": null,
        "runsHere": found.runs_here,
        "problem": null,
    })
}

/// One provider or, for an AI used here with two accounts, two.
fn providers_of(
    found: &AiReading,
    failed: &[(String, AskError)],
    now_unix: i64,
    one_account: &BTreeSet<String>,
) -> Vec<Value> {
    let (own, other) = (own_results(found), other_results(found, now_unix));
    let app_alone = only_app(found, now_unix);
    let split = !other.is_empty() && !app_alone && !one_account.contains(&found.plan.ai);
    let (limits, of) = if split {
        (limits_of(own.iter()), Of::Own)
    } else {
        (limits_of(own.iter().chain(other)), Of::Both)
    };
    let (state, read_at, limits) = quota_of(found, &limits, now_unix);
    let ends = limits.iter().filter_map(|limit| limit["resetsAt"].as_i64());
    let still_good = ends.max().is_none_or(|last| last > now_unix);
    let first = json!({
        "id": found.plan.ai,
        "family": found.plan.ai,
        "account": split.then_some("terminal"),
        "name": found.name,
        "state": state,
        "readAt": read_at,
        "limits": limits,
        "context": context_of(found, of),
        "facts": facts_of(found),
        "local": models_of(found, now_unix),
        "runsHere": found.runs_here,
        "problem": problem_of(found, state, still_good, app_alone, failed),
    });
    let second = split.then(|| other_json(found, now_unix));
    std::iter::once(first).chain(second).collect()
}

/// The present limits of each AI that is on this machine. `failed` are the ones whose program gave
/// no good answer, `one_account` those whose two accounts are known to be one.
pub fn snapshot_of(
    found: &[AiReading],
    failed: &[(String, AskError)],
    now_unix: i64,
    one_account: &BTreeSet<String>,
) -> Value {
    let present = on_this_machine(found).into_iter();
    let providers: Vec<Value> = present
        .flat_map(|one| providers_of(one, failed, now_unix, one_account))
        .collect();
    json!({"version": VERSION, "providers": providers})
}

/// What the local files of an AI say about its days, with the date of its prices.
fn daily_of(found: &AiReading) -> Option<(&DailyUse, &str)> {
    let local = local_of(found)?;
    Some((local.daily.as_ref()?, local.prices_on.as_deref()?))
}

/// A day without rows is zero only when the source covers it.
fn covers(daily: &DailyUse, days: &[Day], index: usize) -> bool {
    let ends = days.get(index + 1).map_or(i64::MAX, |next| next.starts);
    !daily.incomplete && daily.since.is_some_and(|since| since < ends)
}

fn series_json(provider: &str, model: &str, uses: &[(bool, &DayUse)]) -> Value {
    let list = |value: &dyn Fn(&DayUse) -> Option<f64>| -> Vec<Option<f64>> {
        let known = uses
            .iter()
            .map(|(covered, found)| (*covered || found.any()).then_some(*found));
        known.map(|found| found.and_then(value)).collect()
    };
    let cost =
        |found: &DayUse| (found.cost.priced > 0 || !found.any()).then_some(found.cost.dollars);
    let unpriced: Vec<u64> = uses.iter().map(|(_, found)| found.cost.unpriced).collect();
    json!({
        "provider": provider,
        "model": model,
        "input": list(&|found| found.amounts[0]),
        "output": list(&|found| found.amounts[1]),
        "cached": list(&|found| found.amounts[2]),
        "cost": list(&cost),
        "unpriced": unpriced,
    })
}

/// The use of each day and model, from the first day any source knows. `None` without any use.
/// The date of the prices is the oldest among the sources.
pub fn usage_of(found: &[AiReading], days: &[Day]) -> Option<Value> {
    let sources: Vec<_> = on_this_machine(found)
        .into_iter()
        .filter_map(|one| daily_of(one).map(|(daily, on)| (one.plan.ai.as_str(), daily, on)))
        .filter(|(_, daily, _)| !daily.models.is_empty())
        .collect();
    let since = sources
        .iter()
        .filter_map(|(_, daily, _)| daily.since)
        .min()?;
    let first = days
        .partition_point(|day| day.starts <= since)
        .saturating_sub(1);
    let prices_on = sources.iter().map(|(_, _, on)| *on).min()?;
    let series = sources.iter().flat_map(|(provider, daily, _)| {
        daily.models.iter().map(move |(model, uses)| {
            let uses = uses.iter().enumerate().skip(first);
            let uses: Vec<_> = uses
                .map(|(index, found)| (covers(daily, days, index), found))
                .collect();
            series_json(provider, model, &uses)
        })
    });
    let names: Vec<&str> = days[first..].iter().map(|day| day.name.as_str()).collect();
    Some(json!({
        "version": VERSION,
        "currency": "USD",
        "pricesOn": prices_on,
        "euro": {"dollars": EURO.dollars, "on": EURO.on},
        "days": names,
        "series": series.collect::<Vec<_>>(),
    }))
}
