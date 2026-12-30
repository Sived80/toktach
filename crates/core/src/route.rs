//! A route of the catalog, as the engine needs it: where it may talk to, what to read, and the
//! facts used to rank it against the other routes of the same AI.
//!
//! Every scale is ordered with the best value first, so sorting routes by their facts puts the
//! best route first. A fact the catalog does not give counts as the worst value: an undocumented
//! route never wins.

use crate::cost::{parse_prices, Prices};
use crate::egress::is_loopback;
use crate::locallog::{is_inside, is_log, parse_log, LocalLog};
use crate::question::{is_answer, parse_answer, Asked, Question};
use crate::recipe::{parse_recipe, Recipe, RecipeError};
use crate::snapshot::{is_snapshot, parse_snapshot, Snapshot};
use serde_json::{Map, Value};
use std::collections::HashSet;
use std::fmt;

#[derive(Clone, PartialEq, Eq)]
pub enum RouteError {
    NotAnObject,
    MissingKey(String),
    BadValue(String),
    BadEndpoint(String),
    EndpointNotListed(String),
    Recipe(RecipeError),
}

impl fmt::Debug for RouteError {
    /// A refused endpoint can hold a query with a key in it: diagnostics never repeat it.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotAnObject => f.write_str("NotAnObject"),
            Self::MissingKey(key) => f.debug_tuple("MissingKey").field(key).finish(),
            Self::BadValue(key) => f.debug_tuple("BadValue").field(key).finish(),
            Self::BadEndpoint(_) => f.write_str("BadEndpoint(<redacted>)"),
            Self::EndpointNotListed(_) => f.write_str("EndpointNotListed(<redacted>)"),
            Self::Recipe(error) => f.debug_tuple("Recipe").field(error).finish(),
        }
    }
}

/// How much the user has to do: A nothing, B one consent, C paste a key, D guided, E all by hand.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Effort {
    A,
    B,
    C,
    D,
    E,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Auth {
    Nothing,
    ApiKey,
    AdminKey,
    Session,
    Oauth,
}

/// Where the data comes from: L1 official API with a key, L2 local read-only, L3 the session of
/// a program already installed (needs the user's consent).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    L1,
    L2,
    L3,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum TermsRisk {
    NoRisk,
    Low,
    Medium,
    High,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Provenance {
    Measured,
    Estimated,
    Absent,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Confidence {
    High,
    Medium,
    Low,
    Unverified,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Status {
    FirstRound,
    Later,
    Excluded,
}

/// Most reads of one route: each one is a request that can wait until its timeout.
pub const MAX_READS: usize = 16;

const EFFORTS: [(&str, Effort); 5] = [
    ("A", Effort::A),
    ("B", Effort::B),
    ("C", Effort::C),
    ("D", Effort::D),
    ("E", Effort::E),
];
const AUTHS: [(&str, Auth); 5] = [
    ("none", Auth::Nothing),
    ("api_key", Auth::ApiKey),
    ("admin_key", Auth::AdminKey),
    ("session", Auth::Session),
    ("oauth", Auth::Oauth),
];
const LEVELS: [(&str, Level); 3] = [("L1", Level::L1), ("L2", Level::L2), ("L3", Level::L3)];
const TERMS: [(&str, TermsRisk); 5] = [
    ("none", TermsRisk::NoRisk),
    ("low", TermsRisk::Low),
    ("medium", TermsRisk::Medium),
    ("high", TermsRisk::High),
    ("unknown", TermsRisk::Unknown),
];
const PROVENANCES: [(&str, Provenance); 3] = [
    ("measured", Provenance::Measured),
    ("estimated", Provenance::Estimated),
    ("absent", Provenance::Absent),
];
const CONFIDENCES: [(&str, Confidence); 4] = [
    ("high", Confidence::High),
    ("medium", Confidence::Medium),
    ("low", Confidence::Low),
    ("unverified", Confidence::Unverified),
];
const STATUSES: [(&str, Status); 3] = [
    ("first_round", Status::FirstRound),
    ("later", Status::Later),
    ("excluded", Status::Excluded),
];

/// One request to make (a GET of a path) and the recipe that reads its answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Read {
    pub path: String,
    pub recipe: Recipe,
}

/// What a route reads on this machine.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Local {
    pub logs: Vec<LocalLog>,
    pub snapshots: Vec<Snapshot>,
    /// What to ask to the installed program.
    pub answers: Vec<Asked>,
    /// The public prices, for the logs that ask for a cost.
    pub prices: Option<Prices>,
}

impl Local {
    pub fn is_empty(&self) -> bool {
        self.logs.is_empty() && self.snapshots.is_empty() && self.answers.is_empty()
    }

    /// All there is to ask to the program of the AI.
    pub fn questions(&self) -> impl Iterator<Item = Question> + '_ {
        self.answers.iter().map(|asked| asked.question)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct RouteSpec {
    pub id: String,
    pub hosts: Vec<String>,
    pub port: Option<u16>,
    pub reads: Vec<Read>,
    /// Files to read on this machine. A route has requests or local files, never both.
    pub local: Local,
    pub effort: Effort,
    pub auth: Auth,
    pub consent_required: bool,
    pub level: Level,
    pub terms_risk: TermsRisk,
    pub official: bool,
    pub provenance: Provenance,
    pub confidence: Confidence,
    pub status: Status,
}

impl RouteSpec {
    /// True when the route can be used with no help from the user: effort A, no key, no
    /// consent, and everything it reads is on this machine.
    pub fn automatic(&self) -> bool {
        self.effort == Effort::A
            && self.auth == Auth::Nothing
            && !self.consent_required
            && self.stays_here()
    }

    fn stays_here(&self) -> bool {
        if self.local.is_empty() {
            !self.hosts.is_empty() && self.hosts.iter().all(|host| is_loopback(host))
        } else {
            self.hosts.is_empty()
        }
    }

    pub fn has_reads(&self) -> bool {
        !self.reads.is_empty() || !self.local.is_empty()
    }

    /// True when every local file is inside a path the entry declares for detection, or is a
    /// snapshot that names the other program that writes it.
    pub fn stays_inside(&self, paths: &[String]) -> bool {
        self.local.logs.iter().all(|log| is_inside(&log.dir, paths))
            && self.local.snapshots.iter().all(|file| file.allowed(paths))
    }
}

fn required<'a>(object: &'a Map<String, Value>, key: &str) -> Result<&'a Value, RouteError> {
    object
        .get(key)
        .ok_or_else(|| RouteError::MissingKey(key.into()))
}

fn required_text(object: &Map<String, Value>, key: &str) -> Result<String, RouteError> {
    required(object, key)?
        .as_str()
        .map(str::to_string)
        .ok_or_else(|| RouteError::BadValue(key.into()))
}

fn required_flag(object: &Map<String, Value>, key: &str) -> Result<bool, RouteError> {
    required(object, key)?
        .as_bool()
        .ok_or_else(|| RouteError::BadValue(key.into()))
}

fn choose<T: Copy>(table: &[(&str, T)], key: &str, value: &Value) -> Result<T, RouteError> {
    value
        .as_str()
        .and_then(|text| table.iter().find(|(name, _)| *name == text))
        .map(|(_, choice)| *choice)
        .ok_or_else(|| RouteError::BadValue(key.into()))
}

fn required_choice<T: Copy>(
    object: &Map<String, Value>,
    key: &str,
    table: &[(&str, T)],
) -> Result<T, RouteError> {
    choose(table, key, required(object, key)?)
}

/// A value the catalog may leave out; when it is out, the worst one is used.
fn optional_choice<T: Copy>(
    object: &Map<String, Value>,
    key: &str,
    table: &[(&str, T)],
    worst: T,
) -> Result<T, RouteError> {
    object
        .get(key)
        .map_or(Ok(worst), |value| choose(table, key, value))
}

fn optional_flag(object: &Map<String, Value>, key: &str) -> Result<bool, RouteError> {
    object.get(key).map_or(Ok(false), |value| {
        value
            .as_bool()
            .ok_or_else(|| RouteError::BadValue(key.into()))
    })
}

fn text_list(items: &Value, key: &str) -> Result<Vec<String>, RouteError> {
    let bad = || RouteError::BadValue(key.into());
    items
        .as_array()
        .ok_or_else(bad)?
        .iter()
        .map(|item| item.as_str().map(str::to_string).ok_or_else(bad))
        .collect()
}

fn parse_port(object: &Map<String, Value>) -> Result<Option<u16>, RouteError> {
    let Some(value) = object.get("port") else {
        return Ok(None);
    };
    value
        .as_u64()
        .and_then(|port| u16::try_from(port).ok())
        .filter(|port| *port > 0)
        .map(Some)
        .ok_or_else(|| RouteError::BadValue("port".into()))
}

fn is_plain_path(path: &str) -> bool {
    path.starts_with('/')
        && !path.contains("://")
        && !path.contains(['?', '#'])
        && !path.chars().any(char::is_whitespace)
}

/// The path of an endpoint written as "GET /path"; only a GET of a plain path is accepted.
fn parse_endpoint(text: &str) -> Result<String, RouteError> {
    let bad = || RouteError::BadEndpoint(text.into());
    let (method, path) = text.split_once(' ').ok_or_else(bad)?;
    if method == "GET" && is_plain_path(path) {
        Ok(path.to_string())
    } else {
        Err(bad())
    }
}

fn parse_read(value: &Value, endpoints: &[String]) -> Result<Read, RouteError> {
    let object = value.as_object().ok_or(RouteError::NotAnObject)?;
    let endpoint = required_text(object, "endpoint")?;
    let path = parse_endpoint(&endpoint)?;
    if !endpoints.contains(&endpoint) {
        return Err(RouteError::EndpointNotListed(endpoint));
    }
    let recipe = parse_recipe(required(object, "recipe")?).map_err(RouteError::Recipe)?;
    Ok(Read { path, recipe })
}

/// The reads of a route: requests or local files, not a mix.
fn parse_reads(
    object: &Map<String, Value>,
    endpoints: &[String],
) -> Result<(Vec<Read>, Local), RouteError> {
    let Some(value) = object.get("reads") else {
        return Ok((Vec::new(), Local::default()));
    };
    let items = value
        .as_array()
        .filter(|items| items.len() <= MAX_READS)
        .ok_or_else(|| RouteError::BadValue("reads".into()))?;
    if items
        .iter()
        .any(|item| is_log(item) || is_snapshot(item) || is_answer(item))
    {
        let mut local = parse_local(items)?;
        local.prices = object
            .get("prices")
            .map(parse_prices)
            .transpose()
            .map_err(RouteError::BadValue)?;
        check_prices(&local)?;
        return Ok((Vec::new(), local));
    }
    let reads: Result<_, _> = items
        .iter()
        .map(|item| parse_read(item, endpoints))
        .collect();
    Ok((reads?, Local::default()))
}

/// Every log that asks for a cost must fit the prices.
fn check_prices(local: &Local) -> Result<(), RouteError> {
    for sums in local.logs.iter().filter_map(|log| log.sums.as_ref()) {
        sums.pricing(local.prices.as_ref())
            .map_err(RouteError::BadValue)?;
    }
    Ok(())
}

fn parse_local(items: &[Value]) -> Result<Local, RouteError> {
    let mut local = Local::default();
    for item in items {
        if is_snapshot(item) {
            let snapshot = parse_snapshot(item).map_err(RouteError::BadValue)?;
            local.snapshots.push(snapshot);
        } else if is_answer(item) {
            let asked = parse_answer(item).map_err(RouteError::BadValue)?;
            local.answers.push(asked);
        } else {
            local
                .logs
                .push(parse_log(item).map_err(RouteError::BadValue)?);
        }
    }
    let logs = local.logs.iter().map(|log| &log.id);
    let answers = local.answers.iter().map(|asked| &asked.id);
    let files = local.snapshots.iter().map(|file| &file.id);
    let ids: HashSet<&String> = logs.chain(files).chain(answers).collect();
    if ids.len() < items.len() {
        return Err(RouteError::BadValue("id".into()));
    }
    Ok(local)
}

/// A route that reads local files talks to nobody and needs nothing from the user.
fn check_local_route(route: RouteSpec) -> Result<RouteSpec, RouteError> {
    let quiet = route.hosts.is_empty() && route.port.is_none();
    let free = route.auth == Auth::Nothing && !route.consent_required;
    if route.local.is_empty() || (quiet && free && route.level == Level::L2) {
        Ok(route)
    } else {
        Err(RouteError::BadValue("reads".into()))
    }
}

/// Read one route of a catalog entry. Unknown keys are tolerated (forward compatibility).
pub fn route_from_json(value: &Value) -> Result<RouteSpec, RouteError> {
    let object = value.as_object().ok_or(RouteError::NotAnObject)?;
    let id = required_text(object, "id")?;
    let effort = required_choice(object, "effort", &EFFORTS)?;
    let auth = required_choice(object, "auth", &AUTHS)?;
    let consent_required = required_flag(object, "consent_required")?;
    let hosts = text_list(required(object, "hosts")?, "hosts")?;
    let endpoints = text_list(required(object, "endpoints")?, "endpoints")?;
    let (reads, local) = parse_reads(object, &endpoints)?;
    if !local.is_empty() && !endpoints.is_empty() {
        return Err(RouteError::BadValue("endpoints".into()));
    }
    check_local_route(RouteSpec {
        id,
        hosts,
        port: parse_port(object)?,
        reads,
        local,
        effort,
        auth,
        consent_required,
        level: optional_choice(object, "source_level", &LEVELS, Level::L3)?,
        terms_risk: optional_choice(object, "terms_risk", &TERMS, TermsRisk::Unknown)?,
        official: optional_flag(object, "official")?,
        provenance: optional_choice(object, "provenance", &PROVENANCES, Provenance::Absent)?,
        confidence: optional_choice(object, "confidence", &CONFIDENCES, Confidence::Unverified)?,
        status: optional_choice(object, "status", &STATUSES, Status::Later)?,
    })
}
