//! Run the reads of a route through the single exit point and apply each recipe.

use crate::egress::{is_loopback, Egress, EgressError, Method, Policy, Request, Transport};
use crate::recipe::{apply, Outcome, Source};
use crate::route::{Read, RouteSpec};
use serde_json::Value;
use std::time::Duration;

const READ_TIMEOUT: Duration = Duration::from_secs(2);
const MAX_BODY_BYTES: usize = 1 << 20;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FetchError {
    /// The route lists no host to talk to.
    NoHost,
    /// A route on this machine needs a port to build its address.
    NoPort,
    Egress(EgressError),
    Status(u16),
    NotJson,
    /// The folder of a local log could not be listed.
    LogUnreadable,
    /// A local file is there and could not be read.
    FileUnreadable,
}

/// What one read gave: the path asked and either the readings or the reason there are none.
#[derive(Debug, Clone, PartialEq)]
pub struct ReadResult {
    pub path: String,
    pub outcome: Result<Outcome, FetchError>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RouteReading {
    pub route_id: String,
    pub results: Vec<ReadResult>,
}

/// What a whole reading is worth. A server that answers is not yet a server that gives data.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DataState {
    /// The route has no reads: nothing was asked.
    NotRead,
    /// Every read failed: transport, status or format.
    Failed,
    /// At least one read was answered, but no field asked for could be read.
    Empty,
    /// Some values, with a field missing or another read failed.
    Partial,
    /// Every read answered with every field.
    Complete,
}

impl DataState {
    /// At least one value was read. A real zero is a value; a missing field is not.
    pub fn usable(self) -> bool {
        matches!(self, Self::Partial | Self::Complete)
    }
}

impl RouteReading {
    /// The one place that decides whether a reading gave data, for fallback and for health.
    pub fn data_state(&self) -> DataState {
        let answered = || self.results.iter().filter_map(|r| r.outcome.as_ref().ok());
        if self.results.is_empty() {
            DataState::NotRead
        } else if answered().next().is_none() {
            DataState::Failed
        } else if answered().all(|outcome| outcome.readings.is_empty()) {
            DataState::Empty
        } else if answered().count() < self.results.len()
            || answered().any(|outcome| !outcome.missing.is_empty())
        {
            DataState::Partial
        } else {
            DataState::Complete
        }
    }
}

/// The policy for a route: its hosts and nothing else.
pub fn route_policy(route: &RouteSpec, user_agent: &str) -> Policy {
    Policy {
        allowed_hosts: route.hosts.clone(),
        timeout: READ_TIMEOUT,
        max_body: MAX_BODY_BYTES,
        user_agent: user_agent.to_string(),
    }
}

/// The address every read of the route starts from: plain http on this machine, https elsewhere.
fn base_url(route: &RouteSpec) -> Result<String, FetchError> {
    let host = route.hosts.first().ok_or(FetchError::NoHost)?;
    match (is_loopback(host), route.port) {
        (true, Some(port)) => Ok(format!("http://{host}:{port}")),
        (true, None) => Err(FetchError::NoPort),
        (false, Some(port)) => Ok(format!("https://{host}:{port}")),
        (false, None) => Ok(format!("https://{host}")),
    }
}

fn needs_json(read: &Read) -> bool {
    read.recipe
        .fields
        .iter()
        .any(|field| matches!(field.source, Source::Json(_)))
}

fn read_one<T: Transport>(
    egress: &Egress<T>,
    base: &str,
    read: &Read,
) -> Result<Outcome, FetchError> {
    let request = Request {
        method: Method::Get,
        url: format!("{base}{}", read.path),
        headers: Vec::new(),
    };
    let response = egress.send(&request).map_err(FetchError::Egress)?;
    if !(200..300).contains(&response.status) {
        return Err(FetchError::Status(response.status));
    }
    let body: Option<Value> = if needs_json(read) {
        Some(serde_json::from_slice(&response.body).map_err(|_| FetchError::NotJson)?)
    } else {
        None
    };
    let headers: Vec<(&str, &str)> = response
        .headers
        .iter()
        .map(|(name, value)| (name.as_str(), value.as_str()))
        .collect();
    Ok(apply(&read.recipe, body.as_ref(), &headers))
}

/// Run the wanted reads of the route; one failing read never stops the others.
pub fn read_some<T: Transport>(
    egress: &Egress<T>,
    route: &RouteSpec,
    wanted: impl Fn(&Read) -> bool,
) -> Vec<ReadResult> {
    let base = base_url(route);
    let reads = route.reads.iter().filter(|read| wanted(read));
    reads
        .map(|read| ReadResult {
            path: read.path.clone(),
            outcome: base.clone().and_then(|base| read_one(egress, &base, read)),
        })
        .collect()
}

/// Run every read of the route.
pub fn read_route<T: Transport>(egress: &Egress<T>, route: &RouteSpec) -> RouteReading {
    RouteReading {
        route_id: route.id.clone(),
        results: read_some(egress, route, |_| true),
    }
}
