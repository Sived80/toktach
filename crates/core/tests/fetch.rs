use monitor_core::egress::{
    Egress, EgressError, Limits, Method, Request, Response, Transport, TransportError,
};
use monitor_core::fetch::{read_route, route_policy, DataState, FetchError};
use monitor_core::recipe::Reading;
use monitor_core::route::{route_from_json, RouteSpec};
use serde_json::{json, Value};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

/// Answers by path and remembers every request that reached it.
#[derive(Clone, Default)]
struct Fake {
    answers: Rc<RefCell<HashMap<String, Result<Response, TransportError>>>>,
    seen: Rc<RefCell<Vec<Request>>>,
}

impl Fake {
    fn answer(&self, path: &str, status: u16, headers: &[(&str, &str)], body: &str) {
        let response = Response {
            status,
            headers: headers
                .iter()
                .map(|(n, v)| (n.to_string(), v.to_string()))
                .collect(),
            body: body.as_bytes().to_vec(),
        };
        self.answers.borrow_mut().insert(path.into(), Ok(response));
    }

    fn fail(&self, path: &str, error: TransportError) {
        self.answers.borrow_mut().insert(path.into(), Err(error));
    }

    fn urls(&self) -> Vec<String> {
        self.seen.borrow().iter().map(|r| r.url.clone()).collect()
    }
}

impl Transport for Fake {
    fn send(&self, request: &Request, _limits: &Limits) -> Result<Response, TransportError> {
        self.seen.borrow_mut().push(request.clone());
        let path = request
            .url
            .split("://")
            .nth(1)
            .unwrap()
            .split_once('/')
            .unwrap()
            .1;
        self.answers
            .borrow()
            .get(&format!("/{path}"))
            .cloned()
            .unwrap_or(Err(TransportError::Connection))
    }
}

fn route(extra: Value) -> RouteSpec {
    let mut value = json!({
        "id": "demo-local", "effort": "A", "auth": "none", "consent_required": false,
        "hosts": ["127.0.0.1"], "port": 11434,
        "endpoints": ["GET /api/version", "GET /api/other"],
        "reads": [{"endpoint": "GET /api/version", "recipe": {"id": "v", "fields": [
            {"name": "version", "json": "/version", "transform": "text"}]}}]
    });
    for (key, item) in extra.as_object().unwrap() {
        value[key] = item.clone();
    }
    route_from_json(&value).unwrap()
}

fn egress_for(route: &RouteSpec, fake: &Fake) -> Egress<Fake> {
    Egress::new(fake.clone(), route_policy(route, "monitor-test/1"))
}

#[test]
fn a_read_goes_through_the_exit_point_and_is_read_by_its_recipe() {
    let fake = Fake::default();
    fake.answer("/api/version", 200, &[], "{\"version\":\"0.12.3\"}");
    let route = route(json!({}));
    let reading = read_route(&egress_for(&route, &fake), &route);
    assert_eq!(reading.route_id, "demo-local");
    let outcome = reading.results[0].outcome.as_ref().unwrap();
    assert_eq!(
        outcome.readings,
        vec![("version".to_string(), Reading::Text("0.12.3".into()))]
    );
    assert_eq!(fake.urls(), vec!["http://127.0.0.1:11434/api/version"]);
    let seen = fake.seen.borrow();
    assert_eq!(seen[0].method, Method::Get);
    assert!(seen[0]
        .headers
        .iter()
        .any(|(n, v)| n == "User-Agent" && v == "monitor-test/1"));
}

#[test]
fn a_remote_route_uses_https_and_the_host_alone() {
    let fake = Fake::default();
    fake.answer("/api/version", 200, &[], "{\"version\":\"x\"}");
    let remote = route_from_json(&route_value_without_port()).unwrap();
    let reading = read_route(&egress_for(&remote, &fake), &remote);
    assert!(reading.results[0].outcome.is_ok());
    assert_eq!(fake.urls(), vec!["https://api.example.com/api/version"]);
}

fn route_value_without_port() -> Value {
    json!({
        "id": "demo-remote", "effort": "C", "auth": "api_key", "consent_required": false,
        "hosts": ["api.example.com"],
        "endpoints": ["GET /api/version"],
        "reads": [{"endpoint": "GET /api/version", "recipe": {"id": "v", "fields": [
            {"name": "version", "json": "/version", "transform": "text"}]}}]
    })
}

#[test]
fn a_local_route_without_a_port_sends_nothing() {
    let fake = Fake::default();
    let mut value = route_value_without_port();
    value["hosts"] = json!(["127.0.0.1"]);
    let route = route_from_json(&value).unwrap();
    let reading = read_route(&egress_for(&route, &fake), &route);
    assert_eq!(reading.results[0].outcome, Err(FetchError::NoPort));
    assert!(fake.urls().is_empty());
}

#[test]
fn a_route_without_hosts_sends_nothing() {
    let fake = Fake::default();
    let route = route(json!({"hosts": []}));
    let reading = read_route(&egress_for(&route, &fake), &route);
    assert_eq!(reading.results[0].outcome, Err(FetchError::NoHost));
    assert!(fake.urls().is_empty());
}

#[test]
fn an_error_status_is_reported_with_its_code() {
    let fake = Fake::default();
    fake.answer("/api/version", 404, &[], "{}");
    let route = route(json!({}));
    let reading = read_route(&egress_for(&route, &fake), &route);
    assert_eq!(reading.results[0].outcome, Err(FetchError::Status(404)));
}

#[test]
fn a_body_that_is_not_json_is_reported() {
    let fake = Fake::default();
    fake.answer("/api/version", 200, &[], "<html>nope</html>");
    let route = route(json!({}));
    let reading = read_route(&egress_for(&route, &fake), &route);
    assert_eq!(reading.results[0].outcome, Err(FetchError::NotJson));
}

#[test]
fn a_transport_failure_keeps_its_kind() {
    let fake = Fake::default();
    fake.fail("/api/version", TransportError::Timeout);
    let route = route(json!({}));
    let reading = read_route(&egress_for(&route, &fake), &route);
    assert_eq!(
        reading.results[0].outcome,
        Err(FetchError::Egress(EgressError::Transport(
            TransportError::Timeout
        )))
    );
}

#[test]
fn every_read_is_independent_of_the_others() {
    let fake = Fake::default();
    fake.answer("/api/other", 200, &[], "{\"version\":\"7\"}");
    let route = route(json!({
        "reads": [
            {"endpoint": "GET /api/version", "recipe": {"id": "v", "fields": [
                {"name": "version", "json": "/version", "transform": "text"}]}},
            {"endpoint": "GET /api/other", "recipe": {"id": "o", "fields": [
                {"name": "other", "json": "/version", "transform": "text"}]}}
        ]
    }));
    let reading = read_route(&egress_for(&route, &fake), &route);
    assert_eq!(reading.results.len(), 2);
    assert_eq!(reading.results[0].path, "/api/version");
    assert!(reading.results[0].outcome.is_err());
    assert_eq!(reading.results[1].path, "/api/other");
    assert!(reading.results[1].outcome.is_ok());
}

#[test]
fn a_field_missing_in_the_answer_is_reported_missing_not_invented() {
    let fake = Fake::default();
    fake.answer("/api/version", 200, &[], "{\"something\":1}");
    let route = route(json!({}));
    let reading = read_route(&egress_for(&route, &fake), &route);
    let outcome = reading.results[0].outcome.as_ref().unwrap();
    assert!(outcome.readings.is_empty());
    assert_eq!(outcome.missing, vec!["version"]);
}

#[test]
fn a_recipe_that_reads_only_headers_does_not_need_json() {
    let fake = Fake::default();
    fake.answer("/api/version", 200, &[("x-n", "3")], "plain text");
    let route = route(json!({
        "reads": [{"endpoint": "GET /api/version", "recipe": {"id": "h", "fields": [
            {"name": "n", "header": "x-n", "transform": "number"}]}}]
    }));
    let reading = read_route(&egress_for(&route, &fake), &route);
    let outcome = reading.results[0].outcome.as_ref().unwrap();
    assert_eq!(
        outcome.readings,
        vec![("n".to_string(), Reading::Number(3.0))]
    );
}

#[test]
fn the_policy_allows_exactly_the_hosts_of_the_route() {
    let route = route(json!({"hosts": ["127.0.0.1", "localhost"]}));
    let policy = route_policy(&route, "agent/9");
    assert_eq!(policy.allowed_hosts, vec!["127.0.0.1", "localhost"]);
    assert_eq!(policy.user_agent, "agent/9");
    assert!(policy.max_body > 0);
    assert!(policy.timeout.as_millis() > 0);
}

// ---------------------------------------------------------------- what a reading is worth

/// Two reads: one asks for `used` and `limit`, the other for `version`.
fn two_reads() -> RouteSpec {
    route(json!({"reads": [
        {"endpoint": "GET /api/version", "recipe": {"id": "v", "fields": [
            {"name": "version", "json": "/version", "transform": "text"}]}},
        {"endpoint": "GET /api/other", "recipe": {"id": "o", "fields": [
            {"name": "used", "json": "/used", "transform": "number"},
            {"name": "limit", "json": "/limit", "transform": "number"}]}}
    ]}))
}

#[test]
fn a_reading_is_worth_the_values_it_holds_not_the_status_of_the_answer() {
    let route = two_reads();
    // Status and body of the two reads, and what the whole reading is worth.
    let cases = [
        (
            200,
            r#"{"version":"1"}"#,
            200,
            r#"{"used":0,"limit":0}"#,
            DataState::Complete,
        ),
        (
            200,
            r#"{"version":"1"}"#,
            200,
            r#"{"used":0}"#,
            DataState::Partial,
        ),
        (
            200,
            "{}",
            200,
            r#"{"used":0,"limit":0}"#,
            DataState::Partial,
        ),
        (200, r#"{"version":"1"}"#, 503, "{}", DataState::Partial),
        (200, "{}", 200, "{}", DataState::Empty),
        (
            200,
            r#"{"version":" "}"#,
            200,
            r#"{"used":null}"#,
            DataState::Empty,
        ),
        (200, "{}", 503, "{}", DataState::Empty),
        (500, "{}", 200, "not json", DataState::Failed),
    ];
    for (first, first_body, second, second_body, expected) in cases {
        let fake = Fake::default();
        fake.answer("/api/version", first, &[], first_body);
        fake.answer("/api/other", second, &[], second_body);
        let state = read_route(&egress_for(&route, &fake), &route).data_state();
        assert_eq!(state, expected, "{first_body} {second} {second_body}");
        let has_data = matches!(expected, DataState::Complete | DataState::Partial);
        assert_eq!(state.usable(), has_data);
    }
}

#[test]
fn a_dead_server_is_a_failure_and_a_route_without_reads_was_not_read() {
    let route = two_reads();
    let silent = read_route(&egress_for(&route, &Fake::default()), &route);
    assert_eq!(silent.data_state(), DataState::Failed);
    let mut nothing = two_reads();
    nothing.reads.clear();
    let state = read_route(&egress_for(&nothing, &Fake::default()), &nothing).data_state();
    assert_eq!(state, DataState::NotRead);
    assert!(!state.usable());
}

#[test]
fn a_read_that_asks_for_no_field_gives_no_data() {
    let route = route(json!({"reads": [
        {"endpoint": "GET /api/version", "recipe": {"id": "v", "fields": []}}]}));
    let fake = Fake::default();
    fake.answer("/api/version", 200, &[], "{}");
    let state = read_route(&egress_for(&route, &fake), &route).data_state();
    assert_eq!(state, DataState::Empty);
}

// ---------------------------------------------------------------- nothing secret in diagnostics

#[test]
fn the_debug_form_of_a_reading_never_holds_text_from_the_answer() {
    let route = two_reads();
    let fake = Fake::default();
    let secret_header = [("Set-Cookie", "SENTINEL-7f3a")];
    let bodies = [
        (
            200,
            r#"{"version":"SENTINEL-7f3a","other":"SENTINEL-7f3a"}"#,
        ),
        (200, "SENTINEL-7f3a"),
        (401, "SENTINEL-7f3a"),
    ];
    for (status, body) in bodies {
        fake.answer("/api/version", status, &secret_header, body);
        let reading = read_route(&egress_for(&route, &fake), &route);
        let text = format!("{reading:?}\n{reading:#?}");
        assert!(!text.contains("SENTINEL-7f3a"), "{text}");
        assert!(text.contains("/api/version"), "{text}");
    }
}
