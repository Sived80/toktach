//! `status`: read each AI the way the plan says and print what the recipes found.
//!
//! Lines: `<ai> <route> <path> <name>=<value>`, `<name>=absent` when a field could not be read,
//! `<ai> <route> <log> <name>=<value> estimated` for a sum from a local log,
//! `<ai> <route> <log> <name>=<used>% window_minutes=... resets_at=... read_at=...` for a limit, and
//! `<ai> <route> <log> cost_<window>s[.<model>]=<dollars> USD estimated` for a cost at public prices,
//! `<ai> <route> <log> notes=<what was left out>` when there is something to say,
//! `<ai> <route> <path> error=<reason>`, `<ai> <route> failed_trying_next`,
//! `<ai> <route> empty_trying_next` when it answered but held no value asked for,
//! `<ai> <route> skipped=not_automatic`, `<ai> skipped=<state>` when nothing can be read yet, and
//! `<entry> error=...` for entries that cannot be used. Values are the ones the recipes asked for.

use crate::planning::{state_name, PlanArgs};
use monitor_core::cost::Cost;
use monitor_core::detect::Probe;
use monitor_core::egress::{Egress, EgressError, Transport, TransportError};
use monitor_core::fetch::{DataState, FetchError, RouteReading};
use monitor_core::plan::State;
use monitor_core::quota::Limit;
use monitor_core::recipe::Reading;
use monitor_core::route::RouteSpec;
use monitor_core::window::WindowKind;
use monitor_reader::locallog::LogAccess;
use monitor_reader::logcache::LogCache;
use monitor_reader::reading::{read_catalog, AiReading, Attempt};
use std::io;
use std::path::Path;

fn error_name(error: &FetchError) -> String {
    match error {
        FetchError::NoHost => "no_host".into(),
        FetchError::NoPort => "no_port".into(),
        FetchError::NotJson => "not_json".into(),
        FetchError::LogUnreadable => "log_unreadable".into(),
        FetchError::FileUnreadable => "file_unreadable".into(),
        FetchError::Status(code) => format!("status_{code}"),
        FetchError::Egress(egress) => egress_error_name(egress).into(),
    }
}

fn egress_error_name(error: &EgressError) -> &'static str {
    match error {
        EgressError::InvalidUrl => "invalid_url",
        EgressError::SchemeNotAllowed => "scheme_not_allowed",
        EgressError::HostNotAllowed(_) => "host_not_allowed",
        EgressError::ForbiddenHeader(_) => "forbidden_header",
        EgressError::BodyTooLarge => "body_too_large",
        EgressError::Transport(TransportError::Timeout) => "timeout",
        EgressError::Transport(TransportError::Connection) => "connection",
        EgressError::Transport(TransportError::Stopped) => "stopped",
    }
}

fn cost_text(cost: &Cost) -> String {
    let unpriced = match cost.unpriced {
        0 => String::new(),
        count => format!(" responses_without_price={count}"),
    };
    format!("{:.2} USD estimated{unpriced}", cost.dollars)
}

fn limit_text(limit: &Limit) -> String {
    let window = limit
        .window_minutes
        .map_or_else(|| "unknown".into(), |minutes| minutes.to_string());
    let resets_at = limit
        .resets_at
        .map_or_else(|| "none".into(), |at| at.to_string());
    format!(
        "{}% window_minutes={window} resets_at={resets_at} read_at={}",
        limit.used_percent, limit.read_at
    )
}

fn one_line(text: &str) -> String {
    text.replace(['\n', '\r'], " ")
}

fn list_text<T: ToString>(items: &[T]) -> String {
    let items: Vec<String> = items.iter().map(T::to_string).collect();
    format!("[{}]", one_line(&items.join(", ")))
}

fn value_text(reading: &Reading) -> String {
    match reading {
        Reading::Number(number) => number.to_string(),
        Reading::Estimate(number) => format!("{number:.0} estimated"),
        Reading::Percent(percent) => format!("{percent}%"),
        Reading::Instant(seconds) => seconds.to_string(),
        Reading::Text(text) => one_line(text),
        Reading::Texts(texts) => list_text(texts),
        Reading::Numbers(numbers) => list_text(numbers),
        Reading::Instants(instants) => list_text(instants),
        Reading::Window(WindowKind::Short) => "short".into(),
        Reading::Window(WindowKind::Long) => "long".into(),
        Reading::Limit(limit) => limit_text(limit),
        Reading::Cost(cost) => cost_text(cost),
    }
}

fn reading_lines(ai: &str, reading: &RouteReading) -> Vec<String> {
    let mut lines = Vec::new();
    for result in &reading.results {
        let head = format!("{ai} {} {}", reading.route_id, result.path);
        match &result.outcome {
            Err(error) => lines.push(format!("{head} error={}", error_name(error))),
            Ok(outcome) => {
                for (name, value) in &outcome.readings {
                    lines.push(format!("{head} {name}={}", value_text(value)));
                }
                for name in &outcome.missing {
                    lines.push(format!("{head} {name}=absent"));
                }
            }
        }
    }
    lines
}

/// Why the search went on to the next route; nothing when it ended here.
fn moving_on(state: DataState) -> Option<&'static str> {
    match state {
        DataState::Empty => Some("empty_trying_next"),
        state => (!state.usable()).then_some("failed_trying_next"),
    }
}

fn attempt_lines(ai: &str, attempt: &Attempt, is_last: bool) -> Vec<String> {
    let (reading, notes) = match attempt {
        Attempt::Skipped { route } => return vec![format!("{ai} {route} skipped=not_automatic")],
        Attempt::Read { reading, notes, .. } => (reading, notes),
    };
    let route = &reading.route_id;
    let mut lines = reading_lines(ai, reading);
    for (log, notes) in notes {
        lines.push(format!("{ai} {route} {log} notes={notes}"));
    }
    let next = moving_on(reading.data_state()).filter(|_| !is_last);
    lines.extend(next.map(|why| format!("{ai} {route} {why}")));
    lines
}

fn ai_lines(found: &AiReading) -> Vec<String> {
    let ai = &found.plan.ai;
    match found.plan.state {
        State::Chosen => {
            let count = found.attempts.len();
            let attempts = found.attempts.iter().enumerate();
            attempts
                .flat_map(|(index, attempt)| attempt_lines(ai, attempt, index + 1 == count))
                .collect()
        }
        state @ (State::NeedsConsent | State::NeedsKey | State::NoRoute) => {
            vec![format!("{ai} skipped={}", state_name(state))]
        }
        State::NotPresent | State::Disabled => Vec::new(),
    }
}

/// One set of lines per catalog file, in file order.
pub fn status<T: Transport>(
    dir: &Path,
    probe: &dyn Probe,
    args: &PlanArgs,
    access: &LogAccess,
    cache: &mut LogCache,
    make_egress: impl Fn(&RouteSpec) -> Egress<T>,
) -> io::Result<Vec<String>> {
    let found = read_catalog(dir, probe, &args.preferences, access, cache, make_egress)?;
    let lines = found.iter().flat_map(|entry| match entry {
        Ok(reading) => ai_lines(reading),
        Err(why) => vec![why.to_string()],
    });
    Ok(lines.collect())
}
