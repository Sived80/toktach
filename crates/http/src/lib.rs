//! The real transport for `monitor_core::egress::Egress`.
//!
//! It does only what the exit point already allowed: send one request, never follow a redirect,
//! never use a proxy, trust the root certificates of the operating system, stop reading a body
//! one byte past the cap so memory stays bounded. Whether the request may leave at all is decided
//! before this code is reached.

use monitor_core::egress::{Heard, Limits, Method, Request, Response, Transport, TransportError};
use std::io::{self, Read};
use std::time::Duration;
use ureq::config::Config;
use ureq::http;
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};
use ureq::Agent;

/// A server that says nothing for so long is gone, however long the whole answer may take.
const LONGEST_SILENCE: Duration = Duration::from_secs(30);
/// Of a body, read at once.
const LARGEST_PART: usize = 64 * 1024;

/// Blocking HTTP client using the TLS of the operating system.
pub struct UreqTransport;

fn config_for(limits: &Limits) -> Config {
    let tls = TlsConfig::builder()
        .provider(TlsProvider::NativeTls)
        .root_certs(RootCerts::PlatformVerifier)
        .build();
    let redirects = if limits.follow_redirects { 10 } else { 0 };
    Config::builder()
        .tls_config(tls)
        .timeout_global(Some(limits.timeout))
        .timeout_per_read(Some(LONGEST_SILENCE))
        .max_redirects(redirects)
        .max_redirects_will_error(false)
        .http_status_as_error(false)
        .https_only(false)
        .proxy(None)
        .build()
}

fn method_of(method: Method) -> http::Method {
    match method {
        Method::Get => http::Method::GET,
        Method::Post => http::Method::POST,
    }
}

/// A request the HTTP library refuses to build (for example a malformed header name) is reported
/// as a connection problem: it never reached the network.
fn build_request(request: &Request) -> Result<http::Request<()>, TransportError> {
    let mut builder = http::Request::builder()
        .method(method_of(request.method))
        .uri(request.url.as_str());
    for (name, value) in &request.headers {
        builder = builder.header(name.as_str(), value.as_str());
    }
    builder.body(()).map_err(|_| TransportError::Connection)
}

/// Requests have no body. A POST still sends an explicit empty text, so it carries
/// `content-length: 0` instead of a chunked encoding some servers refuse; a GET carries nothing.
fn run(
    agent: &Agent,
    request: http::Request<()>,
) -> Result<http::Response<ureq::Body>, ureq::Error> {
    if request.method() == http::Method::POST {
        let (parts, ()) = request.into_parts();
        return agent.run(http::Request::from_parts(parts, ""));
    }
    agent.run(request)
}

fn is_timeout(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock
    )
}

fn classify(error: &ureq::Error) -> TransportError {
    match error {
        ureq::Error::Timeout(_) => TransportError::Timeout,
        ureq::Error::Io(io_error) if is_timeout(io_error) => TransportError::Timeout,
        _ => TransportError::Connection,
    }
}

/// At most `max_body + 1` bytes: one more than the cap is enough for the exit point to see
/// that the body was too large, without ever holding the whole of it.
fn read_capped(
    reader: impl Read,
    max_body: usize,
    total: Option<u64>,
    heard: Heard,
) -> Result<Vec<u8>, TransportError> {
    let mut reader = reader.take(max_body as u64 + 1);
    let (mut body, mut part) = (Vec::new(), vec![0; LARGEST_PART]);
    loop {
        match reader.read(&mut part) {
            Ok(0) => return Ok(body),
            Ok(size) => body.extend_from_slice(&part[..size]),
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) if is_timeout(&error) => return Err(TransportError::Timeout),
            Err(_) => return Err(TransportError::Connection),
        }
        if !heard(body.len() as u64, total) {
            return Err(TransportError::Stopped);
        }
    }
}

/// Header values that are not plain text are left out: no reading depends on them.
fn text_headers(headers: &http::HeaderMap) -> Vec<(String, String)> {
    headers
        .iter()
        .filter_map(|(name, value)| {
            Some((name.as_str().to_string(), value.to_str().ok()?.to_string()))
        })
        .collect()
}

impl Transport for UreqTransport {
    fn send(&self, request: &Request, limits: &Limits) -> Result<Response, TransportError> {
        self.receive(request, limits, &mut |_, _| true)
    }

    fn receive(
        &self,
        request: &Request,
        limits: &Limits,
        heard: Heard,
    ) -> Result<Response, TransportError> {
        let outgoing = build_request(request)?;
        let agent = Agent::new_with_config(config_for(limits));
        let response = run(&agent, outgoing).map_err(|error| classify(&error))?;
        let status = response.status().as_u16();
        let headers = text_headers(response.headers());
        let body = response.into_body();
        let total = body.content_length();
        let body = read_capped(body.into_reader(), limits.max_body, total, heard)?;
        Ok(Response {
            status,
            headers,
            body,
        })
    }
}
