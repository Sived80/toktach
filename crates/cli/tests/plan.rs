use monitor_cli::args::ArgsError;
use monitor_cli::planning::{parse_plan_args, plan_lines, PlanArgs};
use monitor_core::consent::ConsentSet;
use monitor_core::detect::Probe;
use monitor_core::plan::Choice;
use serde_json::{json, Value};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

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

fn catalog_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("monitor-plan-test-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn write(dir: &Path, name: &str, value: &Value) {
    fs::write(dir.join(name), value.to_string()).unwrap();
}

fn route(id: &str, effort: &str, extra: Value) -> Value {
    let mut value = json!({
        "id": id, "effort": effort, "auth": "none", "consent_required": false,
        "hosts": ["127.0.0.1"], "port": 1, "endpoints": ["GET /x"],
        "reads": [{"endpoint": "GET /x", "recipe": {"id": "r", "fields": [
            {"name": "n", "json": "/n", "transform": "number"}]}}],
        "source_level": "L2", "terms_risk": "none", "official": true,
        "provenance": "measured", "confidence": "high", "status": "first_round"
    });
    for (key, item) in extra.as_object().unwrap() {
        value[key] = item.clone();
    }
    value
}

fn session(id: &str) -> Value {
    route(
        id,
        "B",
        json!({"auth": "session", "consent_required": true, "source_level": "L3",
               "terms_risk": "high"}),
    )
}

fn entry(id: &str, routes: Vec<Value>) -> Value {
    json!({
        "id": id,
        "detect": {"executables": [], "paths": [], "env_names": [], "local_ports": [],
                   "processes": [format!("{id}-app")]},
        "routes": routes
    })
}

fn args(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| s.to_string()).collect()
}

fn lines(dir: &Path, running: &[&'static str], plan_args: &PlanArgs) -> Vec<String> {
    let probe = Processes(running.iter().copied().collect());
    plan_lines(dir, &probe, plan_args).unwrap()
}

fn with_demo(name: &str) -> PathBuf {
    let dir = catalog_dir(name);
    let routes = vec![
        route("a", "A", json!({})),
        route("b", "C", json!({})),
        session("s"),
    ];
    write(&dir, "demo.json", &entry("demo", routes));
    dir
}

fn plain() -> PlanArgs {
    parse_plan_args(&args(&["--catalog", "x"])).unwrap()
}

#[test]
fn the_chosen_route_its_followers_and_what_is_missing_are_printed() {
    let dir = with_demo("chosen");
    assert_eq!(
        lines(&dir, &["demo-app"], &plain()),
        vec!["demo state=chosen route=a fallbacks=b notes=s:needs_consent"]
    );
}

#[test]
fn a_consent_given_on_the_command_line_brings_the_route_in() {
    let dir = with_demo("consent");
    let granted = parse_plan_args(&args(&["--catalog", "x", "--consent", "s"])).unwrap();
    assert_eq!(
        lines(&dir, &["demo-app"], &granted),
        vec!["demo state=chosen route=a fallbacks=s,b notes=none"]
    );
}

#[test]
fn an_ai_waiting_for_consent_says_so() {
    let dir = catalog_dir("waiting");
    write(&dir, "demo.json", &entry("demo", vec![session("s")]));
    assert_eq!(
        lines(&dir, &["demo-app"], &plain()),
        vec!["demo state=needs_consent route=none fallbacks=none notes=s:needs_consent"]
    );
}

#[test]
fn an_ai_that_is_not_here_is_not_present() {
    let dir = with_demo("absent");
    assert_eq!(
        lines(&dir, &[], &plain()),
        vec!["demo state=not_present route=none fallbacks=none notes=none"]
    );
}

#[test]
fn the_user_can_switch_an_ai_off_or_pin_a_route() {
    let dir = with_demo("choices");
    let off = parse_plan_args(&args(&["--catalog", "x", "--disable", "demo"])).unwrap();
    assert_eq!(
        lines(&dir, &["demo-app"], &off),
        vec!["demo state=disabled route=none fallbacks=none notes=none"]
    );
    let pin = parse_plan_args(&args(&["--catalog", "x", "--pin", "demo=b"])).unwrap();
    assert_eq!(
        lines(&dir, &["demo-app"], &pin),
        vec!["demo state=chosen route=b fallbacks=none notes=s:needs_consent,b:pinned_by_user"]
    );
}

#[test]
fn an_unknown_pin_reports_no_route_and_no_fallback_candidates() {
    let dir = with_demo("unknown-pin");
    let pin = parse_plan_args(&args(&["--catalog", "x", "--pin", "demo=zz"])).unwrap();
    assert_eq!(
        lines(&dir, &["demo-app"], &pin),
        vec!["demo state=no_route route=none fallbacks=none notes=zz:unknown_pin"]
    );
}

#[test]
fn a_pin_requiring_consent_does_not_choose_a_ready_alternative() {
    let dir = with_demo("pinned-consent");
    let pin = parse_plan_args(&args(&["--catalog", "x", "--pin", "demo=s"])).unwrap();
    assert_eq!(
        lines(&dir, &["demo-app"], &pin),
        vec!["demo state=needs_consent route=none fallbacks=none notes=s:needs_consent"]
    );
}

#[test]
fn unusable_entries_are_reported_and_the_template_is_skipped() {
    let dir = catalog_dir("broken");
    write(
        &dir,
        "_template.json",
        &entry("my-ai", vec![route("t", "A", json!({}))]),
    );
    fs::write(dir.join("a.json"), "{ not json").unwrap();
    write(
        &dir,
        "b.json",
        &entry("b", vec![route("b-a", "A", json!({}))]),
    );
    assert_eq!(
        lines(&dir, &["b-app"], &plain()),
        vec![
            "a error=unreadable_entry",
            "b state=chosen route=b-a fallbacks=none notes=none",
        ]
    );
}

#[test]
fn a_missing_catalog_folder_is_an_error() {
    let probe = Processes::default();
    let missing = catalog_dir("gone").join("nope");
    assert!(plan_lines(&missing, &probe, &plain()).is_err());
}

#[test]
fn the_arguments_are_read_into_catalog_consents_and_choices() {
    let parsed = parse_plan_args(&args(&[
        "--catalog",
        "cat",
        "--consent",
        "a",
        "--consent",
        "b",
        "--pin",
        "x=y",
        "--disable",
        "z",
    ]))
    .unwrap();
    assert_eq!(parsed.catalog, "cat");
    assert_eq!(
        parsed.preferences.consents,
        ConsentSet::from_routes(["a", "b"])
    );
    assert_eq!(
        parsed.preferences.choices.get("x"),
        Some(&Choice::Pin("y".into()))
    );
    assert_eq!(parsed.preferences.choices.get("z"), Some(&Choice::Disable));
}

#[test]
fn bad_arguments_are_named() {
    let err = |items: &[&str]| parse_plan_args(&args(items)).err();
    assert_eq!(err(&[]), Some(ArgsError::MissingFlag("--catalog".into())));
    assert_eq!(
        err(&["--catalog"]),
        Some(ArgsError::MissingValue("--catalog".into()))
    );
    assert_eq!(
        err(&["--catalog", "x", "--consent"]),
        Some(ArgsError::MissingValue("--consent".into()))
    );
    assert_eq!(
        err(&["--catalog", "x", "--shell", "y"]),
        Some(ArgsError::UnknownFlag("--shell".into()))
    );
    for bad in ["nothing", "=route", "ai=", "a=b=c"] {
        assert_eq!(
            err(&["--catalog", "x", "--pin", bad]),
            Some(ArgsError::BadValue("--pin".into())),
            "{bad}"
        );
    }
    assert_eq!(
        err(&["--catalog", "x", "--pin", "a=b", "--disable", "a"]),
        Some(ArgsError::Conflict("a".into()))
    );
}
