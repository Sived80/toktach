//! The planner: for each AI, which route to use now, which ones follow, and why.
//!
//! A pure function of what is known (the catalog routes, what was found on this machine, the
//! consents given, the health of each route, the choices of the user): no network, no clock, no
//! state. The reasons are codes, not sentences, so the interface can translate them.

use crate::detect::Presence;
use crate::route::{Auth, Level, RouteSpec, Status};
use std::collections::HashMap;

/// Has the user agreed to the use of a route that needs it?
pub trait Consents {
    fn granted(&self, route_id: &str) -> bool;
}

/// Is a route fit to be tried now (for example, its circuit breaker is not open)?
pub trait Health {
    fn usable(&self, route_id: &str) -> bool;
}

/// What the user decided for an AI; it always wins.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Choice {
    /// Use this route and no other.
    Pin(String),
    /// Do not read this AI at all.
    Disable,
}

pub struct Context<'a> {
    pub consents: &'a dyn Consents,
    pub health: &'a dyn Health,
    pub choices: &'a HashMap<String, Choice>,
}

pub struct AiInput<'a> {
    pub id: &'a str,
    pub routes: &'a [RouteSpec],
    pub presence: &'a Presence,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Chosen,
    NeedsConsent,
    NeedsKey,
    NoRoute,
    NotPresent,
    Disabled,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reason {
    Excluded,
    NoReads,
    NeedsConsent,
    NeedsKey,
    Unhealthy,
    PinnedByUser,
    UnknownPin,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Note {
    pub route: String,
    pub reason: Reason,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AiPlan {
    pub ai: String,
    pub state: State,
    pub chosen: Option<String>,
    /// The routes that would follow, best first.
    pub fallbacks: Vec<String>,
    pub notes: Vec<Note>,
}

impl AiPlan {
    fn new(ai: &str) -> Self {
        Self {
            ai: ai.to_string(),
            state: State::NoRoute,
            chosen: None,
            fallbacks: Vec::new(),
            notes: Vec::new(),
        }
    }
}

/// Why a route cannot be used now; `Ok` means it can.
type Verdict = Result<(), Reason>;

/// A route that reads a session of another program, or says so itself, needs the user's consent.
fn needs_consent(route: &RouteSpec) -> bool {
    route.consent_required
        || route.level == Level::L3
        || matches!(route.auth, Auth::Session | Auth::Oauth)
}

fn verdict(route: &RouteSpec, presence: &Presence, context: &Context) -> Verdict {
    if route.status == Status::Excluded {
        return Err(Reason::Excluded);
    }
    if !route.has_reads() {
        return Err(Reason::NoReads);
    }
    if needs_consent(route) && !context.consents.granted(&route.id) {
        return Err(Reason::NeedsConsent);
    }
    if matches!(route.auth, Auth::ApiKey | Auth::AdminKey) && !presence.configured() {
        return Err(Reason::NeedsKey);
    }
    if !context.health.usable(&route.id) {
        return Err(Reason::Unhealthy);
    }
    Ok(())
}

/// Best first: least effort, then least risk with the terms, official before not, measured before
/// estimated, more confidence, and the name last so that the order is always the same.
fn rank(route: &RouteSpec) -> impl Ord + '_ {
    (
        route.effort,
        route.terms_risk,
        !route.official,
        route.provenance,
        route.confidence,
        route.id.as_str(),
    )
}

/// Every route of the AI with its verdict, best first.
fn evaluate<'a>(input: &AiInput<'a>, context: &Context) -> Vec<(&'a RouteSpec, Verdict)> {
    let mut routes: Vec<&RouteSpec> = input.routes.iter().collect();
    routes.sort_by(|a, b| rank(a).cmp(&rank(b)));
    routes
        .into_iter()
        .map(|route| (route, verdict(route, input.presence, context)))
        .collect()
}

fn ready_ids(evaluated: &[(&RouteSpec, Verdict)]) -> Vec<String> {
    evaluated
        .iter()
        .filter(|(_, verdict)| verdict.is_ok())
        .map(|(route, _)| route.id.clone())
        .collect()
}

fn notes_of(evaluated: &[(&RouteSpec, Verdict)]) -> Vec<Note> {
    evaluated
        .iter()
        .filter_map(|(route, verdict)| {
            verdict.err().map(|reason| Note {
                route: route.id.clone(),
                reason,
            })
        })
        .collect()
}

fn state_for(reason: Reason) -> State {
    match reason {
        Reason::NeedsConsent => State::NeedsConsent,
        Reason::NeedsKey => State::NeedsKey,
        _ => State::NoRoute,
    }
}

/// With nothing ready, what the best route still lacks tells what the user could do.
fn blocked_state(evaluated: &[(&RouteSpec, Verdict)]) -> State {
    evaluated
        .iter()
        .find_map(|(_, verdict)| match verdict {
            Err(reason @ (Reason::NeedsConsent | Reason::NeedsKey)) => Some(state_for(*reason)),
            _ => None,
        })
        .unwrap_or(State::NoRoute)
}

/// A pin is exclusive: only the selected route may run, with no fallbacks.
/// `None` means the caller must report an unknown pin without automatic selection.
fn pinned_plan(mut plan: AiPlan, id: &str, evaluated: &[(&RouteSpec, Verdict)]) -> Option<AiPlan> {
    let verdict = evaluated
        .iter()
        .find(|(route, _)| route.id == id)
        .map(|(_, verdict)| *verdict)?;
    match verdict {
        Ok(()) => {
            plan.state = State::Chosen;
            plan.chosen = Some(id.to_string());
            plan.notes = notes_of(evaluated);
            plan.notes.push(Note {
                route: id.to_string(),
                reason: Reason::PinnedByUser,
            });
        }
        Err(reason) => {
            plan.state = state_for(reason);
            plan.notes.push(Note {
                route: id.to_string(),
                reason,
            });
        }
    }
    Some(plan)
}

pub fn plan_ai(input: &AiInput, context: &Context) -> AiPlan {
    let mut plan = AiPlan::new(input.id);
    let choice = context.choices.get(input.id);
    if matches!(choice, Some(Choice::Disable)) {
        plan.state = State::Disabled;
        return plan;
    }
    if !input.presence.any() {
        plan.state = State::NotPresent;
        return plan;
    }
    let evaluated = evaluate(input, context);
    if let Some(Choice::Pin(id)) = choice {
        if let Some(pinned) = pinned_plan(plan.clone(), id, &evaluated) {
            return pinned;
        }
        plan.notes.push(Note {
            route: id.clone(),
            reason: Reason::UnknownPin,
        });
        return plan;
    }
    plan.notes.extend(notes_of(&evaluated));
    let ready = ready_ids(&evaluated);
    match ready.split_first() {
        Some((first, rest)) => {
            plan.state = State::Chosen;
            plan.chosen = Some(first.clone());
            plan.fallbacks = rest.to_vec();
        }
        None => plan.state = blocked_state(&evaluated),
    }
    plan
}

pub fn plan(inputs: &[AiInput], context: &Context) -> Vec<AiPlan> {
    inputs.iter().map(|input| plan_ai(input, context)).collect()
}
