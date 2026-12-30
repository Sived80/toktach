use monitor_core::egress::{
    Egress, EgressError, Limits, Method, Policy, Request, Response, Transport, TransportError,
};
use std::cell::RefCell;
use std::time::Duration;

/// A spy: records every request that reaches it and answers with a fixed result.
struct Spy {
    seen: RefCell<Vec<(Request, Limits)>>,
    answer: Result<Response, TransportError>,
}

impl Spy {
    fn answering(status: u16, body: &[u8]) -> Self {
        let response = Response {
            status,
            headers: vec![],
            body: body.to_vec(),
        };
        Self {
            seen: RefCell::new(vec![]),
            answer: Ok(response),
        }
    }

    fn failing(error: TransportError) -> Self {
        Self {
            seen: RefCell::new(vec![]),
            answer: Err(error),
        }
    }
}

impl Transport for &Spy {
    fn send(&self, request: &Request, limits: &Limits) -> Result<Response, TransportError> {
        self.seen
            .borrow_mut()
            .push((request.clone(), limits.clone()));
        self.answer.clone()
    }
}

fn policy() -> Policy {
    Policy {
        allowed_hosts: vec!["api.example.com".into(), "127.0.0.1".into()],
        timeout: Duration::from_secs(8),
        max_body: 1024,
        user_agent: "monitor/0.0.1".into(),
    }
}

fn get(url: &str) -> Request {
    Request {
        method: Method::Get,
        url: url.into(),
        headers: vec![],
    }
}

fn with_header(mut request: Request, name: &str, value: &str) -> Request {
    request.headers.push((name.into(), value.into()));
    request
}

fn refused(spy: &Spy, request: &Request) -> EgressError {
    let error = Egress::new(spy, policy()).send(request).unwrap_err();
    assert!(spy.seen.borrow().is_empty(), "the request must not leave");
    error
}

#[test]
fn an_allowed_https_request_reaches_the_transport_once() {
    let spy = Spy::answering(200, b"{}");
    let response = Egress::new(&spy, policy())
        .send(&get("https://api.example.com/v1/balance"))
        .unwrap();
    assert_eq!(response.status, 200);
    assert_eq!(spy.seen.borrow().len(), 1);
}

#[test]
fn hosts_outside_the_list_never_leave() {
    let spy = Spy::answering(200, b"");
    assert_eq!(
        refused(&spy, &get("https://evil.example.net/x")),
        EgressError::HostNotAllowed("evil.example.net".into())
    );
}

#[test]
fn host_matching_is_exact_and_case_insensitive() {
    let spy = Spy::answering(200, b"");
    for url in [
        "https://api.example.com.evil.net/x",
        "https://xapi.example.com/x",
        "https://example.com/x",
    ] {
        assert!(matches!(
            refused(&spy, &get(url)),
            EgressError::HostNotAllowed(_)
        ));
    }
    assert!(Egress::new(&spy, policy())
        .send(&get("https://API.Example.COM/x"))
        .is_ok());
}

#[test]
fn credentials_in_the_url_are_refused() {
    let spy = Spy::answering(200, b"");
    assert_eq!(
        refused(&spy, &get("https://api.example.com@evil.invalid/x")),
        EgressError::InvalidUrl
    );
    assert_eq!(
        refused(&spy, &get("https://user:pw@api.example.com/x")),
        EgressError::InvalidUrl
    );
}

#[test]
fn malformed_urls_are_refused() {
    let spy = Spy::answering(200, b"");
    for url in [
        "",
        "api.example.com/x",
        "https://",
        "https:///x",
        "https://[::1]/x",
        "https://api.example.com /x",
        "https://api.example.com:notaport/x",
    ] {
        assert_eq!(refused(&spy, &get(url)), EgressError::InvalidUrl, "{url}");
    }
}

#[test]
fn only_https_is_allowed_except_on_this_machine() {
    let spy = Spy::answering(200, b"");
    assert_eq!(
        refused(&spy, &get("http://api.example.com/x")),
        EgressError::SchemeNotAllowed
    );
    assert_eq!(
        refused(&spy, &get("ftp://api.example.com/x")),
        EgressError::SchemeNotAllowed
    );
    assert!(Egress::new(&spy, policy())
        .send(&get("http://127.0.0.1:11434/api/tags"))
        .is_ok());
}

#[test]
fn ports_do_not_change_which_host_is_meant() {
    let spy = Spy::answering(200, b"");
    assert!(Egress::new(&spy, policy())
        .send(&get("https://api.example.com:8443/x"))
        .is_ok());
}

#[test]
fn cookies_and_a_caller_user_agent_are_refused() {
    let spy = Spy::answering(200, b"");
    for name in ["Cookie", "cookie", "Set-Cookie", "User-Agent", "user-agent"] {
        let request = with_header(get("https://api.example.com/x"), name, "v");
        assert_eq!(
            refused(&spy, &request),
            EgressError::ForbiddenHeader(name.into())
        );
    }
}

#[test]
fn header_injection_is_refused() {
    let spy = Spy::answering(200, b"");
    let name_bad = with_header(get("https://api.example.com/x"), "X-A\r\nX-B", "v");
    let value_bad = with_header(get("https://api.example.com/x"), "X-A", "v\r\nX-B: 1");
    assert!(matches!(
        refused(&spy, &name_bad),
        EgressError::ForbiddenHeader(_)
    ));
    assert!(matches!(
        refused(&spy, &value_bad),
        EgressError::ForbiddenHeader(_)
    ));
}

#[test]
fn the_policy_identity_and_limits_are_what_the_transport_sees() {
    let spy = Spy::answering(200, b"");
    let request = with_header(
        get("https://api.example.com/x"),
        "Authorization",
        "Bearer t",
    );
    Egress::new(&spy, policy()).send(&request).unwrap();
    let seen = spy.seen.borrow();
    let (sent, limits) = &seen[0];
    let agents: Vec<_> = sent
        .headers
        .iter()
        .filter(|(n, _)| n.eq_ignore_ascii_case("user-agent"))
        .collect();
    assert_eq!(
        agents,
        vec![&("User-Agent".to_string(), "monitor/0.0.1".to_string())]
    );
    assert!(sent.headers.iter().any(|(n, _)| n == "Authorization"));
    assert_eq!(limits.timeout, Duration::from_secs(8));
    assert_eq!(limits.max_body, 1024);
    assert!(!limits.follow_redirects);
}

#[test]
fn a_body_over_the_limit_is_refused() {
    let spy = Spy::answering(200, &[b'x'; 2000]);
    let error = Egress::new(&spy, policy())
        .send(&get("https://api.example.com/x"))
        .unwrap_err();
    assert_eq!(error, EgressError::BodyTooLarge);
}

#[test]
fn transport_failures_are_passed_on_with_their_kind() {
    let spy = Spy::failing(TransportError::Timeout);
    let error = Egress::new(&spy, policy())
        .send(&get("https://api.example.com/x"))
        .unwrap_err();
    assert_eq!(error, EgressError::Transport(TransportError::Timeout));
}

#[test]
fn debug_output_never_contains_header_values() {
    let request = with_header(
        get("https://api.example.com/x"),
        "Authorization",
        "Bearer super-secret-token",
    );
    let text = format!("{request:?}");
    assert!(!text.contains("super-secret-token"));
    assert!(text.contains("Authorization"));
}

// ---------------------------------------------------------------- nothing secret in diagnostics

/// Stands for any secret: it must never come out of a diagnostic text.
const SENTINEL: &str = "SENTINEL-7f3a";

fn both_forms(value: &impl std::fmt::Debug) -> String {
    format!("{value:?}\n{value:#?}")
}

#[test]
fn request_debug_shows_only_the_origin_of_the_url() {
    for url in [
        "https://api.example.com/v1/SENTINEL-7f3a/usage",
        "https://api.example.com/x?key=SENTINEL-7f3a",
        "https://api.example.com/x#SENTINEL-7f3a",
        "https://api.example.com?SENTINEL-7f3a",
        "https://api.example.com#SENTINEL-7f3a",
    ] {
        let text = both_forms(&get(url));
        assert!(!text.contains(SENTINEL), "{text}");
        assert!(text.contains("https://api.example.com"), "{text}");
        assert!(text.contains("Get"), "{text}");
    }
}

#[test]
fn request_debug_shows_nothing_of_a_url_that_is_not_acceptable() {
    for url in [
        "https://user:SENTINEL-7f3a@api.example.com/x",
        "https://SENTINEL-7f3a@api.example.com/x",
        "SENTINEL-7f3a",
        "SENTINEL-7f3a://api.example.com/x",
        "https://api.example.com:SENTINEL-7f3a/x",
        "https://api.example.com\\SENTINEL-7f3a/x",
        "https://api.example.com;SENTINEL-7f3a/x",
        "https://api.example.com%2FSENTINEL-7f3a/x",
        "https://api.example.com /SENTINEL-7f3a",
    ] {
        let text = both_forms(&get(url));
        assert!(!text.contains(SENTINEL), "{text}");
    }
}

#[test]
fn header_debug_shows_well_formed_names_and_never_values() {
    let request = with_header(
        with_header(get("https://api.example.com/x"), "X-Api-Key", SENTINEL),
        "X-A\r\nSENTINEL-7f3a: 1",
        "v",
    );
    let text = both_forms(&request);
    assert!(!text.contains(SENTINEL), "{text}");
    assert!(text.contains("X-Api-Key"), "{text}");
}

#[test]
fn response_debug_shows_status_header_names_and_size_only() {
    let response = Response {
        status: 418,
        headers: vec![
            ("Set-Cookie".into(), SENTINEL.into()),
            ("bad name SENTINEL-7f3a".into(), "v".into()),
        ],
        body: SENTINEL.as_bytes().to_vec(),
    };
    let text = both_forms(&response);
    assert!(!text.contains(SENTINEL), "{text}");
    // A derived form would print the body as a list of byte values.
    assert!(!text.contains("83, 69, 78"), "{text}");
    assert!(!text.contains("83,\n"), "{text}");
    assert!(
        text.contains("418") && text.contains("Set-Cookie"),
        "{text}"
    );
    assert!(text.contains(&SENTINEL.len().to_string()), "{text}");
}

#[test]
fn refusals_never_repeat_what_was_wrong_and_never_leave() {
    let spy = Spy::answering(200, b"");
    let bad_header = |name: &str| with_header(get("https://api.example.com/x"), name, "v");
    for request in [
        get("https://user:SENTINEL-7f3a@api.example.com/x"),
        get("https://api.example.com;SENTINEL-7f3a/x"),
        get("https://api.example.com\\SENTINEL-7f3a/x"),
        get("https://evil.example.net/SENTINEL-7f3a?SENTINEL-7f3a#SENTINEL-7f3a"),
        get("SENTINEL-7f3a://api.example.com/x"),
        bad_header("X-A\r\nSENTINEL-7f3a"),
        bad_header("X-A: SENTINEL-7f3a"),
        with_header(get("https://api.example.com/x"), "Cookie", SENTINEL),
    ] {
        let text = both_forms(&refused(&spy, &request));
        assert!(!text.contains(SENTINEL), "{text}");
    }
}

#[test]
fn a_host_with_characters_no_host_has_is_an_invalid_url() {
    let spy = Spy::answering(200, b"");
    for url in [
        "https://api.example.com;x/y",
        "https://api.example.com\\x/y",
        "https://api.example.com%2Fx/y",
    ] {
        assert_eq!(refused(&spy, &get(url)), EgressError::InvalidUrl, "{url}");
    }
}

#[test]
fn who_waits_for_a_body_can_stop_it_and_follows_the_same_rules() {
    let spy = Spy::answering(200, b"body");
    let egress = Egress::new(&spy, policy());
    let request = get("https://api.example.com/file");
    let mut heard = vec![];
    let whole = egress.receive(&request, &mut |got, total| {
        heard.push((got, total));
        true
    });
    assert_eq!(whole.unwrap().body, b"body");
    assert_eq!(heard, [(4, Some(4))]);
    let stopped = egress.receive(&request, &mut |_, _| false);
    assert_eq!(
        stopped.err(),
        Some(EgressError::Transport(TransportError::Stopped))
    );
    let elsewhere = get("https://other.example.com/file");
    assert!(egress.receive(&elsewhere, &mut |_, _| true).is_err());
    assert_eq!(spy.seen.borrow().len(), 2);
}
