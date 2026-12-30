//! `plan`: which route each AI would use now, and why, without any network access.

use crate::args::{next_value, require, unknown_flag, ArgsError};
use monitor_core::detect::Probe;
use monitor_core::plan::{AiPlan, Choice, Reason, State};
use monitor_reader::entries::{load_entries, Loaded};
use monitor_reader::reading::{plan_entry, Preferences};
use std::collections::HashMap;
use std::io;
use std::path::Path;

/// What the command line says: the catalog folder, the consents given and the choices made.
#[derive(Debug, Clone)]
pub struct PlanArgs {
    pub catalog: String,
    pub preferences: Preferences,
}

/// `AI=ROUTE`, both parts present and no second `=`.
fn parse_pin(text: &str) -> Result<(String, String), ArgsError> {
    match text.split_once('=') {
        Some((ai, route)) if !ai.is_empty() && !route.is_empty() && !route.contains('=') => {
            Ok((ai.to_string(), route.to_string()))
        }
        _ => Err(ArgsError::BadValue("--pin".into())),
    }
}

/// One choice per AI: a second one for the same AI is a conflict, never a silent replacement.
fn add_choice(
    choices: &mut HashMap<String, Choice>,
    ai: String,
    choice: Choice,
) -> Result<(), ArgsError> {
    if choices.contains_key(&ai) {
        return Err(ArgsError::Conflict(ai));
    }
    choices.insert(ai, choice);
    Ok(())
}

pub fn parse_plan_args(args: &[String]) -> Result<PlanArgs, ArgsError> {
    let mut catalog = None;
    let mut preferences = Preferences::default();
    let mut items = args.iter();
    while let Some(flag) = items.next() {
        match flag.as_str() {
            "--catalog" => catalog = Some(next_value(&mut items, flag)?),
            "--consent" => preferences.consents.grant(&next_value(&mut items, flag)?),
            "--pin" => {
                let (ai, route) = parse_pin(&next_value(&mut items, flag)?)?;
                add_choice(&mut preferences.choices, ai, Choice::Pin(route))?;
            }
            "--disable" => add_choice(
                &mut preferences.choices,
                next_value(&mut items, flag)?,
                Choice::Disable,
            )?,
            other => return Err(unknown_flag(other)),
        }
    }
    Ok(PlanArgs {
        catalog: require(catalog, "--catalog")?,
        preferences,
    })
}

pub fn state_name(state: State) -> &'static str {
    match state {
        State::Chosen => "chosen",
        State::NeedsConsent => "needs_consent",
        State::NeedsKey => "needs_key",
        State::NoRoute => "no_route",
        State::NotPresent => "not_present",
        State::Disabled => "disabled",
    }
}

fn reason_name(reason: Reason) -> &'static str {
    match reason {
        Reason::Excluded => "excluded",
        Reason::NoReads => "no_reads",
        Reason::NeedsConsent => "needs_consent",
        Reason::NeedsKey => "needs_key",
        Reason::Unhealthy => "unhealthy",
        Reason::PinnedByUser => "pinned_by_user",
        Reason::UnknownPin => "unknown_pin",
    }
}

fn joined(items: Vec<String>) -> String {
    if items.is_empty() {
        "none".into()
    } else {
        items.join(",")
    }
}

fn plan_line(plan: &AiPlan) -> String {
    let notes = plan
        .notes
        .iter()
        .map(|note| format!("{}:{}", note.route, reason_name(note.reason)))
        .collect();
    format!(
        "{} state={} route={} fallbacks={} notes={}",
        plan.ai,
        state_name(plan.state),
        plan.chosen.as_deref().unwrap_or("none"),
        joined(plan.fallbacks.clone()),
        joined(notes)
    )
}

/// One line per AI: `<ai> state=... route=... fallbacks=... notes=...`; see the tests.
pub fn plan_lines(dir: &Path, probe: &dyn Probe, args: &PlanArgs) -> io::Result<Vec<String>> {
    Ok(load_entries(dir)?
        .iter()
        .map(|loaded| match loaded {
            Loaded::Unusable(why) => why.to_string(),
            Loaded::Entry(entry) => plan_line(&plan_entry(entry, probe, &args.preferences)),
        })
        .collect())
}
