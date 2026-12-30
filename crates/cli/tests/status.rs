use monitor_cli::planning::{parse_plan_args, PlanArgs};
use monitor_cli::status::status;
use monitor_core::detect::Probe;
use monitor_core::egress::{Egress, Limits, Request, Response, Transport, TransportError};
use monitor_core::fetch::route_policy;
use monitor_reader::files::DEFAULT_LIMITS;
use monitor_reader::locallog::LogAccess;
use monitor_reader::logcache::LogCache;
use serde_json::{json, Value};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;

#[derive(Default)]
struct Processes(HashSet<&'static str>);

impl Probe for Processes {
    fn path_exists(&self, _path: &str) -> bool {
        false
    }
    fn env_is_set(&self, _name: &str) -> bool {
        false
    }
    fn on_path(&self, _program: &str) -> bool {
        false
    }
    fn port_open(&self, _port: u16) -> bool {
        false
    }
    fn process_running(&self, name: &str) -> bool {
        self.0.contains(name)
    }
}

/// Answers by path and remembers every request that reached it.
#[derive(Clone, Default)]
struct Fake {
    answers: Rc<RefCell<HashMap<String, Result<Response, TransportError>>>>,
    seen: Rc<RefCell<Vec<String>>>,
}

impl Fake {
    fn answer(&self, path: &str, status: u16, body: &str) {
        let response = Response {
            status,
            headers: Vec::new(),
            body: body.as_bytes().to_vec(),
        };
        self.answers.borrow_mut().insert(path.into(), Ok(response));
    }
}

impl Transport for Fake {
    fn send(&self, request: &Request, _limits: &Limits) -> Result<Response, TransportError> {
        self.seen.borrow_mut().push(request.url.clone());
        let after_scheme = request.url.split("://").nth(1).unwrap();
        let path = format!("/{}", after_scheme.split_once('/').unwrap().1);
        self.answers
            .borrow()
            .get(&path)
            .cloned()
            .unwrap_or(Err(TransportError::Connection))
    }
}

fn catalog_dir(name: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("monitor-status-test-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn write(dir: &Path, name: &str, value: &Value) {
    fs::write(dir.join(name), value.to_string()).unwrap();
}

fn version_fields() -> Value {
    json!([{"name": "version", "json": "/version", "transform": "text"}])
}

/// A route on this machine that reads `path` with the given fields; `extra` overrides keys.
fn route_at(id: &str, effort: &str, path: &str, fields: Value, extra: Value) -> Value {
    let mut value = json!({
        "id": id, "effort": effort, "auth": "none", "consent_required": false,
        "hosts": ["127.0.0.1"], "port": 5000,
        "endpoints": [format!("GET {path}")],
        "reads": [{"endpoint": format!("GET {path}"), "recipe": {"id": "r", "fields": fields}}],
        "source_level": "L2", "terms_risk": "none", "official": true,
        "provenance": "measured", "confidence": "high", "status": "first_round"
    });
    for (key, item) in extra.as_object().unwrap() {
        value[key] = item.clone();
    }
    value
}

fn local_route(fields: Value) -> Value {
    route_at("demo-local", "A", "/api/info", fields, json!({}))
}

fn entry(id: &str, process: &str, routes: Vec<Value>) -> Value {
    json!({
        "id": id,
        "detect": {"executables": [], "paths": [], "env_names": [], "local_ports": [],
                   "processes": [process]},
        "routes": routes
    })
}

fn args(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| s.to_string()).collect()
}

/// No route here declares a local log.
fn no_logs() -> LogAccess {
    LogAccess {
        home: PathBuf::from("no-home"),
        now_unix: 0,
        limits: DEFAULT_LIMITS,
        days: Vec::new(),
        answers: Default::default(),
    }
}

fn plain() -> PlanArgs {
    parse_plan_args(&args(&["--catalog", "x"])).unwrap()
}

fn run_with(
    dir: &Path,
    running: &[&'static str],
    plan_args: &PlanArgs,
    fake: &Fake,
) -> Vec<String> {
    let probe = Processes(running.iter().copied().collect());
    status(
        dir,
        &probe,
        plan_args,
        &no_logs(),
        &mut LogCache::default(),
        |route| Egress::new(fake.clone(), route_policy(route, "monitor-test/1")),
    )
    .unwrap()
}

fn run(dir: &Path, running: &[&'static str], fake: &Fake) -> Vec<String> {
    run_with(dir, running, &plain(), fake)
}

#[test]
fn a_running_ai_with_an_automatic_route_is_read_and_printed() {
    let dir = catalog_dir("read");
    write(
        &dir,
        "demo.json",
        &entry("demo", "demo-app", vec![local_route(version_fields())]),
    );
    let fake = Fake::default();
    fake.answer("/api/info", 200, "{\"version\":\"1.2.3\"}");
    assert_eq!(
        run(&dir, &["demo-app"], &fake),
        vec!["demo demo-local /api/info version=1.2.3"]
    );
    assert_eq!(*fake.seen.borrow(), vec!["http://127.0.0.1:5000/api/info"]);
}

#[test]
fn an_ai_that_is_not_on_this_machine_is_not_called_and_not_mentioned() {
    let dir = catalog_dir("idle");
    write(
        &dir,
        "demo.json",
        &entry("demo", "demo-app", vec![local_route(version_fields())]),
    );
    let fake = Fake::default();
    assert!(run(&dir, &[], &fake).is_empty());
    assert!(fake.seen.borrow().is_empty());
}

#[test]
fn an_ai_the_user_switched_off_is_not_called() {
    let dir = catalog_dir("off");
    write(
        &dir,
        "demo.json",
        &entry("demo", "demo-app", vec![local_route(version_fields())]),
    );
    let off = parse_plan_args(&args(&["--catalog", "x", "--disable", "demo"])).unwrap();
    let fake = Fake::default();
    assert!(run_with(&dir, &["demo-app"], &off, &fake).is_empty());
    assert!(fake.seen.borrow().is_empty());
}

#[test]
fn what_the_program_cannot_use_yet_is_said_and_nothing_is_sent() {
    let dir = catalog_dir("none");
    let keyed = route_at(
        "k",
        "C",
        "/api/info",
        version_fields(),
        json!({"auth": "api_key"}),
    );
    write(
        &dir,
        "keyed.json",
        &entry("keyed", "keyed-app", vec![keyed]),
    );
    let mut no_reads = local_route(version_fields());
    no_reads.as_object_mut().unwrap().remove("reads");
    write(
        &dir,
        "plain.json",
        &entry("plain", "plain-app", vec![no_reads]),
    );
    let session = route_at(
        "s",
        "B",
        "/api/info",
        version_fields(),
        json!({"auth": "session", "consent_required": true, "source_level": "L3"}),
    );
    write(
        &dir,
        "waits.json",
        &entry("waits", "waits-app", vec![session]),
    );
    let fake = Fake::default();
    assert_eq!(
        run(&dir, &["keyed-app", "plain-app", "waits-app"], &fake),
        vec![
            "keyed skipped=needs_key",
            "plain skipped=no_route",
            "waits skipped=needs_consent",
        ]
    );
    assert!(fake.seen.borrow().is_empty());
}

#[test]
fn errors_and_missing_fields_are_printed_plainly() {
    let dir = catalog_dir("errors");
    write(
        &dir,
        "a.json",
        &entry("a", "a-app", vec![local_route(version_fields())]),
    );
    let fake = Fake::default();
    fake.answer("/api/info", 503, "{}");
    assert_eq!(
        run(&dir, &["a-app"], &fake),
        vec!["a demo-local /api/info error=status_503"]
    );
    fake.answer("/api/info", 200, "{\"other\":1}");
    assert_eq!(
        run(&dir, &["a-app"], &fake),
        vec!["a demo-local /api/info version=absent"]
    );
    fake.answer("/api/info", 200, "not json");
    assert_eq!(
        run(&dir, &["a-app"], &fake),
        vec!["a demo-local /api/info error=not_json"]
    );
    let silent = Fake::default();
    assert_eq!(
        run(&dir, &["a-app"], &silent),
        vec!["a demo-local /api/info error=connection"]
    );
}

#[test]
fn numbers_percentages_and_instants_have_a_plain_form() {
    let dir = catalog_dir("forms");
    let fields = json!([
        {"name": "count", "json": "/count", "transform": "number"},
        {"name": "used", "json": "/used", "transform": "percent_used"},
        {"name": "reset", "json": "/reset", "transform": "instant_unix"},
        {"name": "span", "json": "/span", "transform": "window_from_seconds"}
    ]);
    write(
        &dir,
        "f.json",
        &entry("f", "f-app", vec![local_route(fields)]),
    );
    let fake = Fake::default();
    fake.answer(
        "/api/info",
        200,
        "{\"count\": 7, \"used\": 25, \"reset\": 1700000000, \"span\": 18000}",
    );
    assert_eq!(
        run(&dir, &["f-app"], &fake),
        vec![
            "f demo-local /api/info count=7",
            "f demo-local /api/info used=25%",
            "f demo-local /api/info reset=1700000000",
            "f demo-local /api/info span=short",
        ]
    );
}

#[test]
fn entries_come_in_file_order_and_broken_ones_do_not_stop_the_others() {
    let dir = catalog_dir("order");
    write(
        &dir,
        "_template.json",
        &entry("my-ai", "x", vec![local_route(version_fields())]),
    );
    write(
        &dir,
        "b.json",
        &entry("b", "b-app", vec![local_route(version_fields())]),
    );
    fs::write(dir.join("a.json"), "{ not json").unwrap();
    let mut bad_route = local_route(version_fields());
    bad_route["reads"][0]["recipe"]["fields"][0]["transform"] = json!("magic");
    write(&dir, "c.json", &entry("c", "c-app", vec![bad_route]));
    let fake = Fake::default();
    fake.answer("/api/info", 200, "{\"version\":\"9\"}");
    assert_eq!(
        run(&dir, &["b-app", "c-app"], &fake),
        vec![
            "a error=unreadable_entry",
            "b demo-local /api/info version=9",
            "c error=bad_route",
        ]
    );
}

#[test]
fn a_missing_catalog_folder_is_an_error() {
    let probe = Processes::default();
    let fake = Fake::default();
    let result = status(
        &catalog_dir("gone").join("nope"),
        &probe,
        &plain(),
        &no_logs(),
        &mut LogCache::default(),
        |route| Egress::new(fake.clone(), route_policy(route, "monitor-test/1")),
    );
    assert!(result.is_err());
}

// ---------------------------------------------------------------- the next route when one fails

fn two_routes(dir: &Path) {
    let routes = vec![
        route_at("a", "A", "/api/a", version_fields(), json!({})),
        route_at(
            "b",
            "A",
            "/api/b",
            version_fields(),
            json!({"confidence": "medium"}),
        ),
    ];
    write(dir, "demo.json", &entry("demo", "demo-app", routes));
}

#[test]
fn when_the_first_route_fails_the_next_one_is_tried_and_the_change_is_said() {
    let dir = catalog_dir("fallback");
    two_routes(&dir);
    let fake = Fake::default();
    fake.answer("/api/a", 503, "{}");
    fake.answer("/api/b", 200, "{\"version\":\"2\"}");
    assert_eq!(
        run(&dir, &["demo-app"], &fake),
        vec![
            "demo a /api/a error=status_503",
            "demo a failed_trying_next",
            "demo b /api/b version=2",
        ]
    );
    assert_eq!(
        *fake.seen.borrow(),
        vec!["http://127.0.0.1:5000/api/a", "http://127.0.0.1:5000/api/b"]
    );
}

#[test]
fn a_route_that_works_stops_the_search() {
    let dir = catalog_dir("first");
    two_routes(&dir);
    let fake = Fake::default();
    fake.answer("/api/a", 200, "{\"version\":\"1\"}");
    fake.answer("/api/b", 200, "{\"version\":\"2\"}");
    assert_eq!(
        run(&dir, &["demo-app"], &fake),
        vec!["demo a /api/a version=1"]
    );
    assert_eq!(fake.seen.borrow().len(), 1);
}

#[test]
fn when_every_route_fails_each_error_is_shown_and_nothing_follows_the_last() {
    let dir = catalog_dir("allfail");
    two_routes(&dir);
    let fake = Fake::default();
    fake.answer("/api/a", 503, "{}");
    fake.answer("/api/b", 500, "{}");
    assert_eq!(
        run(&dir, &["demo-app"], &fake),
        vec![
            "demo a /api/a error=status_503",
            "demo a failed_trying_next",
            "demo b /api/b error=status_500",
        ]
    );
}

#[test]
fn a_route_with_one_good_read_counts_as_working() {
    let dir = catalog_dir("partial");
    let mut mixed = route_at("a", "A", "/api/a", version_fields(), json!({}));
    mixed["endpoints"] = json!(["GET /api/a", "GET /api/z"]);
    mixed["reads"].as_array_mut().unwrap().push(json!({
        "endpoint": "GET /api/z", "recipe": {"id": "z", "fields": version_fields()}
    }));
    let second = route_at(
        "b",
        "A",
        "/api/b",
        version_fields(),
        json!({"confidence": "medium"}),
    );
    let routes = vec![mixed, second];
    write(&dir, "demo.json", &entry("demo", "demo-app", routes));
    let fake = Fake::default();
    fake.answer("/api/a", 200, "{\"version\":\"1\"}");
    let lines = run(&dir, &["demo-app"], &fake);
    assert_eq!(
        lines,
        vec!["demo a /api/a version=1", "demo a /api/z error=connection"]
    );
    assert!(!fake.seen.borrow().iter().any(|url| url.ends_with("/api/b")));
}

#[test]
fn an_empty_answer_moves_to_the_next_route_and_is_not_called_a_failure() {
    let dir = catalog_dir("empty-first");
    two_routes(&dir);
    // An empty object, other fields only, a null and an unusable type all give no value.
    for body in ["{}", "{\"other\":1}", "{\"version\":null}", "[]"] {
        let fake = Fake::default();
        fake.answer("/api/a", 200, body);
        fake.answer("/api/b", 200, "{\"version\":\"2\"}");
        assert_eq!(
            run(&dir, &["demo-app"], &fake),
            vec![
                "demo a /api/a version=absent",
                "demo a empty_trying_next",
                "demo b /api/b version=2",
            ],
            "{body}"
        );
        assert_eq!(fake.seen.borrow().len(), 2);
    }
}

#[test]
fn when_every_route_is_empty_nothing_is_invented_and_nothing_follows_the_last() {
    let dir = catalog_dir("all-empty");
    two_routes(&dir);
    let fake = Fake::default();
    fake.answer("/api/a", 200, "{}");
    fake.answer("/api/b", 200, "{}");
    assert_eq!(
        run(&dir, &["demo-app"], &fake),
        vec![
            "demo a /api/a version=absent",
            "demo a empty_trying_next",
            "demo b /api/b version=absent",
        ]
    );
}

/// Two routes, the first one reading `fields`.
fn first_reads(dir: &Path, fields: Value) {
    let first = route_at("a", "A", "/api/a", fields, json!({}));
    let second = route_at(
        "b",
        "A",
        "/api/b",
        version_fields(),
        json!({"confidence": "medium"}),
    );
    write(
        dir,
        "demo.json",
        &entry("demo", "demo-app", vec![first, second]),
    );
}

#[test]
fn a_partial_answer_is_kept_and_stops_the_search() {
    let dir = catalog_dir("partial-fields");
    first_reads(
        &dir,
        json!([
            {"name": "used", "json": "/used", "transform": "number"},
            {"name": "limit", "json": "/limit", "transform": "number"}
        ]),
    );
    let fake = Fake::default();
    fake.answer("/api/a", 200, "{\"used\":5}");
    fake.answer("/api/b", 200, "{\"version\":\"2\"}");
    assert_eq!(
        run(&dir, &["demo-app"], &fake),
        vec!["demo a /api/a used=5", "demo a /api/a limit=absent"]
    );
    assert_eq!(*fake.seen.borrow(), vec!["http://127.0.0.1:5000/api/a"]);
}

#[test]
fn a_real_zero_is_data_and_stops_the_search() {
    let dir = catalog_dir("zero");
    first_reads(
        &dir,
        json!([
            {"name": "used", "json": "/used", "transform": "number"},
            {"name": "loaded", "json": "/models/*", "transform": "count"}
        ]),
    );
    for (body, lines) in [
        (
            "{\"used\":0}",
            vec!["demo a /api/a used=0", "demo a /api/a loaded=absent"],
        ),
        (
            "{\"models\":[]}",
            vec!["demo a /api/a loaded=0", "demo a /api/a used=absent"],
        ),
    ] {
        let fake = Fake::default();
        fake.answer("/api/a", 200, body);
        fake.answer("/api/b", 200, "{\"version\":\"2\"}");
        assert_eq!(run(&dir, &["demo-app"], &fake), lines);
        assert_eq!(fake.seen.borrow().len(), 1);
    }
}

#[test]
fn an_empty_answer_from_a_pinned_route_never_sends_an_alternative() {
    let dir = catalog_dir("pinned-empty");
    two_routes(&dir);
    let fake = Fake::default();
    fake.answer("/api/a", 200, "{}");
    fake.answer("/api/b", 200, "{\"version\":\"2\"}");
    let pin = parse_plan_args(&args(&["--catalog", "x", "--pin", "demo=a"])).unwrap();
    assert_eq!(
        run_with(&dir, &["demo-app"], &pin, &fake),
        vec!["demo a /api/a version=absent"]
    );
    assert_eq!(*fake.seen.borrow(), vec!["http://127.0.0.1:5000/api/a"]);
}

#[test]
fn a_failed_pinned_route_never_sends_a_healthy_alternative() {
    let dir = catalog_dir("pinned-http-error");
    two_routes(&dir);
    let fake = Fake::default();
    fake.answer("/api/a", 503, "{}");
    fake.answer("/api/b", 200, "{\"version\":\"2\"}");
    let pin = parse_plan_args(&args(&["--catalog", "x", "--pin", "demo=a"])).unwrap();
    assert_eq!(
        run_with(&dir, &["demo-app"], &pin, &fake),
        vec!["demo a /api/a error=status_503"]
    );
    assert_eq!(*fake.seen.borrow(), vec!["http://127.0.0.1:5000/api/a"]);
}

#[test]
fn a_pinned_transport_failure_never_sends_a_healthy_alternative() {
    let dir = catalog_dir("pinned-transport-error");
    two_routes(&dir);
    let pin = parse_plan_args(&args(&["--catalog", "x", "--pin", "demo=a"])).unwrap();
    for (error, reason) in [
        (TransportError::Timeout, "timeout"),
        (TransportError::Connection, "connection"),
    ] {
        let fake = Fake::default();
        fake.answers
            .borrow_mut()
            .insert("/api/a".into(), Err(error));
        fake.answer("/api/b", 200, "{\"version\":\"2\"}");
        assert_eq!(
            run_with(&dir, &["demo-app"], &pin, &fake),
            vec![format!("demo a /api/a error={reason}")]
        );
        assert_eq!(*fake.seen.borrow(), vec!["http://127.0.0.1:5000/api/a"]);
    }
}

#[test]
fn an_unknown_pin_sends_no_http_requests() {
    let dir = catalog_dir("unknown-pin");
    two_routes(&dir);
    let fake = Fake::default();
    fake.answer("/api/a", 200, "{\"version\":\"1\"}");
    let pin = parse_plan_args(&args(&["--catalog", "x", "--pin", "demo=zz"])).unwrap();
    assert_eq!(
        run_with(&dir, &["demo-app"], &pin, &fake),
        vec!["demo skipped=no_route"]
    );
    assert!(fake.seen.borrow().is_empty());
}

#[test]
fn a_pinned_nonautomatic_route_does_not_send_an_automatic_alternative() {
    let dir = catalog_dir("pinned-not-automatic");
    let routes = vec![
        route_at("manual", "E", "/api/manual", version_fields(), json!({})),
        route_at(
            "automatic",
            "A",
            "/api/automatic",
            version_fields(),
            json!({}),
        ),
    ];
    write(&dir, "demo.json", &entry("demo", "demo-app", routes));
    let fake = Fake::default();
    fake.answer("/api/automatic", 200, "{\"version\":\"2\"}");
    let pin = parse_plan_args(&args(&["--catalog", "x", "--pin", "demo=manual"])).unwrap();
    assert_eq!(
        run_with(&dir, &["demo-app"], &pin, &fake),
        vec!["demo manual skipped=not_automatic"]
    );
    assert!(fake.seen.borrow().is_empty());
}

#[test]
fn a_healthy_pinned_route_is_the_only_one_sent() {
    let dir = catalog_dir("pinned-healthy");
    two_routes(&dir);
    let fake = Fake::default();
    fake.answer("/api/a", 200, "{\"version\":\"1\"}");
    fake.answer("/api/b", 200, "{\"version\":\"2\"}");
    let pin = parse_plan_args(&args(&["--catalog", "x", "--pin", "demo=b"])).unwrap();
    assert_eq!(
        run_with(&dir, &["demo-app"], &pin, &fake),
        vec!["demo b /api/b version=2"]
    );
    assert_eq!(*fake.seen.borrow(), vec!["http://127.0.0.1:5000/api/b"]);
}

#[test]
fn a_route_the_program_cannot_run_alone_is_skipped_never_sent() {
    let dir = catalog_dir("notauto");
    // Same effort and facts as the next route, so it ranks first by the better confidence.
    let mut session = route_at(
        "s",
        "A",
        "/api/s",
        version_fields(),
        json!({"auth": "session", "consent_required": true, "source_level": "L3",
               "hosts": ["api.example.com"]}),
    );
    session.as_object_mut().unwrap().remove("port");
    let second = route_at(
        "b",
        "A",
        "/api/b",
        version_fields(),
        json!({"confidence": "medium"}),
    );
    let routes = vec![session, second];
    write(&dir, "demo.json", &entry("demo", "demo-app", routes));
    let granted = parse_plan_args(&args(&["--catalog", "x", "--consent", "s"])).unwrap();
    let fake = Fake::default();
    fake.answer("/api/b", 200, "{\"version\":\"2\"}");
    assert_eq!(
        run_with(&dir, &["demo-app"], &granted, &fake),
        vec!["demo s skipped=not_automatic", "demo b /api/b version=2"]
    );
    assert_eq!(*fake.seen.borrow(), vec!["http://127.0.0.1:5000/api/b"]);
}

#[test]
fn what_a_recipe_did_not_ask_for_is_never_printed() {
    let dir = catalog_dir("sentinel");
    two_routes(&dir);
    let secret = "SENTINEL-7f3a";
    for (code, body) in [
        (
            200,
            format!("{{\"version\":\"1\",\"account\":\"{secret}\"}}"),
        ),
        (200, format!("{{\"account\":\"{secret}\"}}")),
        (200, secret.to_string()),
        (401, secret.to_string()),
    ] {
        let fake = Fake::default();
        let response = Response {
            status: code,
            headers: vec![("Set-Cookie".into(), secret.into())],
            body: body.into_bytes(),
        };
        fake.answers
            .borrow_mut()
            .insert("/api/a".into(), Ok(response));
        let lines = run(&dir, &["demo-app"], &fake);
        assert!(!lines.is_empty());
        assert!(!lines.join("\n").contains(secret), "{lines:?}");
    }
}
