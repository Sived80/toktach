//! Reading every AI of the catalog the way its plan says.
//!
//! The routes of a plan are tried in order; the first one that gives at least one value ends the
//! search, even when other fields are absent. A route the program cannot run alone yet (a key, a
//! consent or another machine is involved) is skipped and never sent. An exclusive pin supplies no
//! fallback routes, including after a failed or skipped read.

use crate::entries::{load_entries, Entry, Loaded, Unusable};
use crate::locallog::{read_local, LogAccess};
use crate::logcache::LogCache;
use crate::report::MODEL_NAMES;
use monitor_core::consent::ConsentSet;
use monitor_core::conversation::Latest;
use monitor_core::daily::DailyUse;
use monitor_core::detect::{detect, Probe};
use monitor_core::egress::{Egress, Transport};
use monitor_core::fetch::{read_route, read_some, ReadResult, RouteReading};
use monitor_core::health::{HealthBook, DEFAULT_PAUSE, DEFAULT_THRESHOLD};
use monitor_core::plan::{plan_ai, AiInput, AiPlan, Choice, Context, State};
use monitor_core::route::{Read, RouteSpec};
use std::collections::HashMap;
use std::io;
use std::path::Path;
use std::time::Duration;

/// What the user agreed to and chose.
#[derive(Debug, Clone, Default)]
pub struct Preferences {
    pub consents: ConsentSet,
    /// By AI.
    pub choices: HashMap<String, Choice>,
}

/// What the local files of a route give besides their readings.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Local {
    /// The route looks for the limits of the account, whether they were found or not.
    pub has_limits: bool,
    pub daily: Option<DailyUse>,
    /// The last conversation and the plan, as far as the files say them.
    pub latest: Latest,
    /// The limits of the other account the program is used with here.
    pub other: Vec<ReadResult>,
    /// The day the prices were checked, as `YYYY-MM-DD`.
    pub prices_on: Option<String>,
}

/// What happened with one route.
#[derive(Debug, Clone, PartialEq)]
pub enum Attempt {
    /// The program cannot run this route alone yet; nothing was sent.
    Skipped { route: String },
    Read {
        reading: RouteReading,
        /// For each log with something to say, its name and what was left out.
        notes: Vec<(String, String)>,
        local: Box<Local>,
    },
}

/// The plan of an AI and the routes tried, in order. Only the last one can have given values.
#[derive(Debug, Clone, PartialEq)]
pub struct AiReading {
    /// The short name to show.
    pub name: String,
    /// Its place among the others, the first ones first.
    pub rank: u64,
    /// Its models run on this machine.
    pub runs_here: bool,
    pub plan: AiPlan,
    /// Its program is installed and cannot start.
    pub broken: bool,
    pub attempts: Vec<Attempt>,
}

/// The plan of one entry now. Nothing has failed yet in a single run, so every route is healthy.
pub fn plan_entry(entry: &Entry, probe: &dyn Probe, preferences: &Preferences) -> AiPlan {
    let presence = detect(&entry.detect, probe);
    let book = HealthBook::new(DEFAULT_THRESHOLD, DEFAULT_PAUSE);
    let health = book.view(Duration::ZERO);
    let context = Context {
        consents: &preferences.consents,
        health: &health,
        choices: &preferences.choices,
    };
    plan_ai(
        &AiInput {
            id: &entry.id,
            routes: &entry.routes,
            presence: &presence,
        },
        &context,
    )
}

fn attempt<T: Transport>(
    route: &RouteSpec,
    access: &LogAccess,
    cache: &mut LogCache,
    make_egress: &impl Fn(&RouteSpec) -> Egress<T>,
) -> Attempt {
    if !route.automatic() {
        return Attempt::Skipped {
            route: route.id.clone(),
        };
    }
    if !route.local.is_empty() {
        let found = read_local(route, access, cache);
        let logs = &route.local.logs;
        let in_logs = logs.iter().any(|log| !log.limits.is_empty());
        let elsewhere = !route.local.snapshots.is_empty() || !route.local.answers.is_empty();
        return Attempt::Read {
            reading: found.reading,
            notes: found.notes,
            local: Box::new(Local {
                has_limits: in_logs || elsewhere,
                daily: found.daily,
                latest: found.latest,
                other: found.other,
                prices_on: route.local.prices.as_ref().map(|p| p.verified_at.clone()),
            }),
        };
    }
    Attempt::Read {
        reading: read_route(&make_egress(route), route),
        notes: Vec::new(),
        local: Box::default(),
    }
}

fn is_broken(entry: &Entry, probe: &dyn Probe) -> bool {
    let programs = entry.detect.executables.iter();
    let mut here = programs.filter(|name| probe.on_path(name)).peekable();
    here.peek().is_some() && here.all(|name| !probe.can_start(name))
}

/// The routes of the plan in the order to try: the chosen one, then the ones that follow.
fn routes_in_order<'a>(entry: &'a Entry, plan: &'a AiPlan) -> impl Iterator<Item = &'a RouteSpec> {
    let ids = plan.chosen.iter().chain(&plan.fallbacks);
    ids.filter_map(|id| entry.routes.iter().find(|route| &route.id == id))
}

fn gave_values(attempt: &Attempt) -> bool {
    matches!(attempt, Attempt::Read { reading, .. } if reading.data_state().usable())
}

/// Ask again which models are in memory, to a program that answered the last time. True when the
/// answer has changed; without a good one, what is known stays until the next full reading.
pub fn read_models_again<T: Transport>(
    found: &mut AiReading,
    routes: &[RouteSpec],
    make_egress: impl Fn(&RouteSpec) -> Egress<T>,
) -> bool {
    let Some(Attempt::Read { reading, .. }) = found.attempts.last_mut() else {
        return false;
    };
    let Some(route) = routes.iter().find(|route| route.id == reading.route_id) else {
        return false;
    };
    let good = |read: &Read| {
        let mut results = reading.results.iter();
        results.any(|known| known.path == read.path && known.outcome.is_ok())
    };
    let names_models = |read: &Read| read.recipe.fields.iter().any(|f| f.name == MODEL_NAMES);
    let wanted = |read: &Read| names_models(read) && good(read);
    let answers = read_some(&make_egress(route), route, wanted);
    let mut changed = false;
    for answer in answers.into_iter().filter(|answer| answer.outcome.is_ok()) {
        let mut results = reading.results.iter_mut();
        if let Some(known) = results.find(|known| known.path == answer.path) {
            changed |= *known != answer;
            *known = answer;
        }
    }
    changed
}

/// Read every AI, in file order. With the cache of an earlier call, only what was added to the
/// logs is read.
pub fn read_catalog<T: Transport>(
    dir: &Path,
    probe: &dyn Probe,
    preferences: &Preferences,
    access: &LogAccess,
    cache: &mut LogCache,
    make_egress: impl Fn(&RouteSpec) -> Egress<T>,
) -> io::Result<Vec<Result<AiReading, Unusable>>> {
    let mut read_entry = |entry: &Entry| {
        let plan = plan_entry(entry, probe, preferences);
        let mut attempts = Vec::new();
        if plan.state == State::Chosen {
            for route in routes_in_order(entry, &plan) {
                attempts.push(attempt(route, access, cache, &make_egress));
                if attempts.last().is_some_and(gave_values) {
                    break;
                }
            }
        }
        AiReading {
            name: entry.name.clone(),
            rank: entry.rank,
            runs_here: entry.local,
            broken: is_broken(entry, probe),
            plan,
            attempts,
        }
    };
    Ok(load_entries(dir)?
        .into_iter()
        .map(|loaded| match loaded {
            Loaded::Unusable(why) => Err(why),
            Loaded::Entry(entry) => Ok(read_entry(&entry)),
        })
        .collect())
}
