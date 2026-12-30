//! The single exit point for network traffic.
//!
//! Every request goes through `Egress::send`, which refuses anything outside the policy before
//! the transport (the part that really talks to the network) ever sees it. The transport is a
//! trait so tests can replace it with a spy and prove that refused requests never leave.
//!
//! Diagnostics show a fixed list of safe facts (method, scheme and host, well-formed header names,
//! status, sizes) and nothing else: what is not on the list is left out, not searched for secrets.

use std::fmt;
use std::time::Duration;

const LOOPBACK_HOSTS: [&str; 2] = ["127.0.0.1", "localhost"];
const FORBIDDEN_HEADERS: [&str; 3] = ["cookie", "set-cookie", "user-agent"];
const MAX_PORT_DIGITS: usize = 5;
const UNUSABLE_URL: &str = "<unusable url>";
const MALFORMED_NAME: &str = "<malformed name>";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method {
    Get,
    Post,
}

#[derive(Clone)]
pub struct Request {
    pub method: Method,
    pub url: String,
    pub headers: Vec<(String, String)>,
}

impl fmt::Debug for Request {
    /// User information, path, query, fragment and header values can carry secrets.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Request")
            .field("method", &self.method)
            .field("origin", &safe_origin(&self.url))
            .field("header_names", &safe_header_names(&self.headers))
            .finish()
    }
}

#[derive(Clone)]
pub struct Response {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl fmt::Debug for Response {
    /// Header values and the body belong to the user: only the size of the body is shown.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Response")
            .field("status", &self.status)
            .field("header_names", &safe_header_names(&self.headers))
            .field("body_bytes", &self.body.len())
            .finish()
    }
}

/// What the transport must respect for every call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Limits {
    pub timeout: Duration,
    pub max_body: usize,
    pub follow_redirects: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TransportError {
    Timeout,
    Connection,
    /// Whoever waited for the body did not want the rest.
    Stopped,
}

/// Told, as a body comes, how many bytes arrived and how many they will be when it is known.
/// False stops it.
pub type Heard<'a> = &'a mut dyn FnMut(u64, Option<u64>) -> bool;

pub trait Transport {
    fn send(&self, request: &Request, limits: &Limits) -> Result<Response, TransportError>;

    /// The same, for a long body. Here it is told once, when it is whole.
    fn receive(
        &self,
        request: &Request,
        limits: &Limits,
        heard: Heard,
    ) -> Result<Response, TransportError> {
        let response = self.send(request, limits)?;
        let size = response.body.len() as u64;
        if heard(size, Some(size)) {
            Ok(response)
        } else {
            Err(TransportError::Stopped)
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EgressError {
    InvalidUrl,
    SchemeNotAllowed,
    /// The host, already checked to hold only characters a host can have.
    HostNotAllowed(String),
    /// The name of the header, or a fixed text when the name is malformed.
    ForbiddenHeader(String),
    BodyTooLarge,
    Transport(TransportError),
}

#[derive(Debug, Clone)]
pub struct Policy {
    pub allowed_hosts: Vec<String>,
    pub timeout: Duration,
    pub max_body: usize,
    pub user_agent: String,
}

pub struct Egress<T: Transport> {
    transport: T,
    policy: Policy,
}

struct Target<'a> {
    scheme: &'a str,
    host: &'a str,
}

fn has_control_or_space(text: &str) -> bool {
    text.chars().any(|c| c.is_control() || c.is_whitespace())
}

fn valid_port(port: &str) -> bool {
    !port.is_empty() && port.len() <= MAX_PORT_DIGITS && port.bytes().all(|b| b.is_ascii_digit())
}

fn valid_host(host: &str) -> bool {
    !host.is_empty()
        && host
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'))
}

/// The host (without port) of an authority, or `None` when it is not acceptable.
fn host_of(authority: &str) -> Option<&str> {
    let host = match authority.rsplit_once(':') {
        Some((host, port)) if valid_port(port) => host,
        Some(_) => return None,
        None => authority,
    };
    valid_host(host).then_some(host)
}

fn parse_target(url: &str) -> Result<Target<'_>, EgressError> {
    if has_control_or_space(url) {
        return Err(EgressError::InvalidUrl);
    }
    let (scheme, rest) = url.split_once("://").ok_or(EgressError::InvalidUrl)?;
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let host = host_of(&rest[..end]).ok_or(EgressError::InvalidUrl)?;
    Ok(Target { scheme, host })
}

/// Scheme and host of an acceptable web address, or a fixed text that repeats nothing of it.
fn safe_origin(url: &str) -> String {
    match parse_target(url) {
        Ok(target) if matches!(target.scheme, "http" | "https") => {
            format!("{}://{}", target.scheme, target.host)
        }
        _ => UNUSABLE_URL.into(),
    }
}

/// A header name made only of the characters HTTP allows, or a fixed text.
fn safe_header_name(name: &str) -> &str {
    let allowed = |b: u8| b.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&b);
    if !name.is_empty() && name.bytes().all(allowed) {
        name
    } else {
        MALFORMED_NAME
    }
}

fn safe_header_names(headers: &[(String, String)]) -> Vec<&str> {
    headers
        .iter()
        .map(|(name, _)| safe_header_name(name))
        .collect()
}

/// True for the names that mean this machine.
pub fn is_loopback(host: &str) -> bool {
    LOOPBACK_HOSTS.iter().any(|h| h.eq_ignore_ascii_case(host))
}

fn header_is_forbidden(name: &str, value: &str) -> bool {
    let bad_name = name.is_empty()
        || name
            .chars()
            .any(|c| c.is_control() || c.is_whitespace() || c == ':');
    let bad_value = value.chars().any(|c| c == '\r' || c == '\n' || c == '\0');
    let reserved = FORBIDDEN_HEADERS
        .iter()
        .any(|h| h.eq_ignore_ascii_case(name));
    bad_name || bad_value || reserved
}

impl<T: Transport> Egress<T> {
    pub fn new(transport: T, policy: Policy) -> Self {
        Self { transport, policy }
    }

    /// Check the URL against the policy: scheme first, then the exact host.
    fn check_target(&self, url: &str) -> Result<(), EgressError> {
        let target = parse_target(url)?;
        let scheme_ok =
            target.scheme == "https" || (target.scheme == "http" && is_loopback(target.host));
        if !scheme_ok {
            return Err(EgressError::SchemeNotAllowed);
        }
        let listed = self
            .policy
            .allowed_hosts
            .iter()
            .any(|h| h.eq_ignore_ascii_case(target.host));
        if listed {
            Ok(())
        } else {
            Err(EgressError::HostNotAllowed(
                target.host.to_ascii_lowercase(),
            ))
        }
    }

    fn check_headers(request: &Request) -> Result<(), EgressError> {
        match request
            .headers
            .iter()
            .find(|(n, v)| header_is_forbidden(n, v))
        {
            Some((name, _)) => Err(EgressError::ForbiddenHeader(
                safe_header_name(name).to_string(),
            )),
            None => Ok(()),
        }
    }

    fn limits(&self) -> Limits {
        Limits {
            timeout: self.policy.timeout,
            max_body: self.policy.max_body,
            follow_redirects: false,
        }
    }

    pub fn send(&self, request: &Request) -> Result<Response, EgressError> {
        self.receive(request, &mut |_, _| true)
    }

    /// As `send`, for a long body: whoever waits is told how far it is and can stop it.
    pub fn receive(&self, request: &Request, heard: Heard) -> Result<Response, EgressError> {
        self.check_target(&request.url)?;
        Self::check_headers(request)?;
        let mut outgoing = request.clone();
        outgoing
            .headers
            .push(("User-Agent".into(), self.policy.user_agent.clone()));
        let response = self
            .transport
            .receive(&outgoing, &self.limits(), heard)
            .map_err(EgressError::Transport)?;
        if response.body.len() > self.policy.max_body {
            return Err(EgressError::BodyTooLarge);
        }
        Ok(response)
    }
}
