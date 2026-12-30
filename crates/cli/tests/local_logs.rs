//! From a catalog file to the lines of `status`, with a local log and nothing sent.

use monitor_cli::planning::{parse_plan_args, plan_lines};
use monitor_cli::scan::scan;
use monitor_cli::status::status;
use monitor_core::egress::{Egress, Limits, Request, Response, Transport, TransportError};
use monitor_core::fetch::route_policy;
use monitor_reader::files::{ReadLimits, DEFAULT_LIMITS};
use monitor_reader::locallog::LogAccess;
use monitor_reader::logcache::LogCache;
use monitor_reader::probe::SystemProbe;
use serde_json::{json, Value};
use std::fs::{self, File};
use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

struct NoNetwork;

impl Transport for NoNetwork {
    fn send(&self, _request: &Request, _limits: &Limits) -> Result<Response, TransportError> {
        panic!("nothing may be sent");
    }
}

const SECRET: &str = "SENTINEL-private-text";

/// A home folder with logs in it, and the catalog that says how to read them.
struct World {
    root: PathBuf,
    now: i64,
    limits: ReadLimits,
}

impl World {
    fn new(name: &str) -> Self {
        let root = std::env::temp_dir().join(format!("monitor-logs-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("catalog")).unwrap();
        fs::create_dir_all(root.join("home/.demo")).unwrap();
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs() as i64;
        Self {
            root,
            now,
            limits: DEFAULT_LIMITS,
        }
    }

    fn log(&self, path: &str, rows: &[String]) {
        let path = self.root.join("home/.demo").join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, rows.concat()).unwrap();
    }

    /// Make a log look as if it was last written `days` ago.
    fn age(&self, path: &str, days: u64) {
        let file = File::options()
            .write(true)
            .open(self.root.join("home/.demo").join(path))
            .unwrap();
        file.set_modified(SystemTime::now() - Duration::from_secs(days * 86400))
            .unwrap();
    }

    fn row(&self, age: i64, id: Value, input: u64, output: u64) -> String {
        let row = json!({"at": self.now - age, "id": id, "text": SECRET, "u": {"in": input, "out": output}});
        format!("{row}\n")
    }

    fn catalog(&self, routes: Vec<Value>) {
        let entry = json!({
            "id": "demo",
            "detect": {"executables": [], "paths": ["~/.demo"], "env_names": [], "local_ports": [], "processes": []},
            "routes": routes
        });
        fs::write(self.root.join("catalog/demo.json"), entry.to_string()).unwrap();
    }

    /// The lines of scan, plan and status.
    fn commands(&self, extra: &[&str]) -> [Vec<String>; 3] {
        let probe = SystemProbe::with_inputs(self.root.join("home"), vec![], vec![]);
        let words = ["--catalog", "unused"].iter().chain(extra);
        let args =
            parse_plan_args(&words.map(|word| word.to_string()).collect::<Vec<_>>()).unwrap();
        let logs = LogAccess {
            home: self.root.join("home"),
            now_unix: self.now,
            limits: self.limits.clone(),
            days: Vec::new(),
            answers: Default::default(),
        };
        let dir = self.root.join("catalog");
        let send = |route: &_| Egress::new(NoNetwork, route_policy(route, "monitor-test/1"));
        [
            scan(&dir, &probe).unwrap(),
            plan_lines(&dir, &probe, &args).unwrap(),
            status(&dir, &probe, &args, &logs, &mut LogCache::default(), send).unwrap(),
        ]
    }

    fn status(&self) -> Vec<String> {
        let [_, _, lines] = self.commands(&[]);
        let text = lines.join("\n");
        assert!(
            !text.contains(SECRET) && !text.contains("jsonl") && !text.contains(".demo"),
            "{text}"
        );
        lines
    }
}

fn log_read(dir: &str, file: &str, scope: &str) -> Value {
    json!({
        "jsonl": {"id": "usage", "dir": dir, "file": file, "time": "/at", "identity": ["/id"], "identity_scope": scope},
        "sums": {"windows": [18000, 604800], "fields": [{"name": "input", "json": "/u/in"}, {"name": "output", "json": "/u/out"}]}
    })
}

fn route(id: &str, reads: Vec<Value>) -> Value {
    json!({
        "id": id, "effort": "A", "auth": "none", "consent_required": false, "hosts": [], "endpoints": [],
        "reads": reads, "source_level": "L2", "terms_risk": "none", "official": false,
        "provenance": "estimated", "confidence": "medium", "status": "first_round"
    })
}

fn sums(head: &str, values: [u64; 4]) -> Vec<String> {
    [
        "input_18000s",
        "output_18000s",
        "input_604800s",
        "output_604800s",
    ]
    .iter()
    .zip(values)
    .map(|(name, value)| format!("{head} {name}={value} estimated"))
    .collect()
}

#[test]
fn a_catalog_file_alone_turns_a_local_log_into_estimated_sums() {
    let world = World::new("sums");
    world.catalog(vec![route(
        "demo-logs",
        vec![log_read("~/.demo/logs", "*.jsonl", "all")],
    )]);
    let same = world.row(60, json!("a"), 10, 1);
    world.log(
        "logs/one.jsonl",
        &[
            same.clone(),
            same.clone(),
            world.row(86400, json!("b"), 100, 20),
        ],
    );
    world.log(
        "logs/deep/two.jsonl",
        &[same, world.row(8 * 86400, json!("c"), 5000, 5000)],
    );
    assert_eq!(
        world.status(),
        sums("demo demo-logs usage", [10, 1, 110, 21])
    );
    let [scanned, planned, _] = world.commands(&[]);
    assert_eq!(
        scanned,
        vec!["demo installed=true running=false configured=false evidence=path:~/.demo"]
    );
    assert_eq!(
        planned,
        vec!["demo state=chosen route=demo-logs fallbacks=none notes=none"]
    );
}

#[test]
fn a_step_number_is_unique_only_in_its_own_file() {
    let world = World::new("scope");
    for path in [
        "logs/a/main.jsonl",
        "logs/b/main.jsonl",
        "logs/b/copy.jsonl",
    ] {
        world.log(
            path,
            &[
                world.row(60, json!(1), 10, 1),
                world.row(60, json!(1), 10, 1),
            ],
        );
    }
    world.catalog(vec![route(
        "demo-logs",
        vec![log_read("~/.demo/logs", "main.jsonl", "file")],
    )]);
    assert_eq!(world.status(), sums("demo demo-logs usage", [20, 2, 20, 2]));
    world.catalog(vec![route(
        "demo-logs",
        vec![log_read("~/.demo/logs", "main.jsonl", "all")],
    )]);
    assert_eq!(world.status(), sums("demo demo-logs usage", [10, 1, 10, 1]));
}

#[test]
fn a_changed_format_is_absent_and_an_idle_period_is_zero() {
    let world = World::new("absent");
    world.catalog(vec![route(
        "demo-logs",
        vec![log_read("~/.demo/logs", "*.jsonl", "all")],
    )]);
    world.log(
        "logs/one.jsonl",
        &["{\"at\":1,\"renamed\":{\"in\":5}}\n".into()],
    );
    let absent: Vec<String> = [
        "input_18000s",
        "output_18000s",
        "input_604800s",
        "output_604800s",
    ]
    .map(|name| format!("demo demo-logs usage {name}=absent"))
    .to_vec();
    assert_eq!(world.status(), absent);
    world.age("logs/one.jsonl", 30);
    assert_eq!(world.status(), sums("demo demo-logs usage", [0, 0, 0, 0]));
    fs::remove_file(world.root.join("home/.demo/logs/one.jsonl")).unwrap();
    assert_eq!(world.status(), absent);
}

#[test]
fn a_missing_folder_is_an_error_and_the_next_route_is_tried() {
    let world = World::new("next");
    world.log("logs/one.jsonl", &[world.row(60, json!("a"), 10, 1)]);
    world.catalog(vec![
        route("demo-a", vec![log_read("~/.demo/gone", "*.jsonl", "all")]),
        route("demo-b", vec![log_read("~/.demo/logs", "*.jsonl", "all")]),
    ]);
    let mut expected = vec![
        "demo demo-a usage error=log_unreadable".to_string(),
        "demo demo-a failed_trying_next".to_string(),
    ];
    expected.extend(sums("demo demo-b usage", [10, 1, 10, 1]));
    assert_eq!(world.status(), expected);
}

#[test]
fn what_is_left_out_is_said() {
    let mut world = World::new("incomplete");
    world.catalog(vec![route(
        "demo-logs",
        vec![log_read("~/.demo/logs", "*.jsonl", "all")],
    )]);
    world.log(
        "logs/one.jsonl",
        &[world.row(60, Value::Null, 10, 1), "not json\n".into()],
    );
    world.log("logs/two.jsonl", &[world.row(60, json!("b"), 10, 1)]);
    world.age("logs/two.jsonl", 1);
    world.limits.max_files = 2;
    // Not a compressed file, whatever its name says.
    world.log("logs/three.jsonl.zst", &["packed".into()]);
    world.log("logs/other.zst", &["packed".into()]);
    let mut expected = sums("demo demo-logs usage", [10, 1, 10, 1]);
    expected.push(
        "demo demo-logs usage notes=files_unreadable:1,files_over_limit:1,rows_unreadable:1,rows_unidentified:1"
            .into(),
    );
    assert_eq!(world.status(), expected);
}

#[test]
fn a_row_without_one_of_the_numbers_is_said() {
    let world = World::new("numbers");
    world.catalog(vec![route(
        "demo-logs",
        vec![log_read("~/.demo/logs", "*.jsonl", "all")],
    )]);
    let row = |id: &str, usage: Value| {
        format!("{}\n", json!({"at": world.now - 60, "id": id, "u": usage}))
    };
    world.log(
        "logs/one.jsonl",
        &[
            row("a", json!({"in": 10, "out": 1})),
            row("b", json!({"in": 5})),
            row("c", json!({"in": 5, "out": -7})),
        ],
    );
    let mut expected = sums("demo demo-logs usage", [20, 1, 20, 1]);
    expected.push("demo demo-logs usage notes=rows_missing_number:1,rows_invalid_number:1".into());
    assert_eq!(world.status(), expected);
}

#[test]
fn a_folder_the_entry_does_not_detect_is_refused_by_every_command() {
    let world = World::new("outside");
    world.log("../.other/one.jsonl", &[world.row(60, json!("a"), 10, 1)]);
    world.catalog(vec![route(
        "demo-logs",
        vec![log_read("~/.other", "*.jsonl", "all")],
    )]);
    let [scanned, planned, read] = world.commands(&[]);
    assert!(scanned[0].ends_with(" error=bad_route"), "{scanned:?}");
    assert_eq!(
        (planned, read),
        (
            vec!["demo error=bad_route".to_string()],
            vec!["demo error=bad_route".to_string()]
        )
    );
}

#[test]
fn a_disabled_entry_reads_nothing() {
    let world = World::new("disabled");
    world.log("logs/one.jsonl", &[world.row(60, json!("a"), 10, 1)]);
    world.catalog(vec![route(
        "demo-logs",
        vec![log_read("~/.demo/logs", "*.jsonl", "all")],
    )]);
    let [_, _, read] = world.commands(&["--disable", "demo"]);
    assert!(read.is_empty(), "{read:?}");
}

// ---------------------------------------------------------------- limits

fn limit(id: &str) -> Value {
    json!({"id": id, "used_percent": format!("/limits/{id}/used"),
        "window_minutes": format!("/limits/{id}/minutes"), "resets_at": format!("/limits/{id}/reset")})
}

fn limits_read(limits: Vec<Value>) -> Value {
    let mut read = log_read("~/.demo/logs", "*.jsonl", "all");
    read.as_object_mut().unwrap().remove("sums");
    read["limits"] = json!(limits);
    read
}

/// The line of a limit read `age` seconds ago that resets in `reset_in` seconds.
fn limit_line(now: i64, id: &str, used: &str, age: i64, reset_in: i64) -> String {
    format!(
        "demo demo-logs usage {id}={used}% window_minutes=300 resets_at={} read_at={}",
        now + reset_in,
        now - age
    )
}

/// A row with the used percent and the reset time, relative to now, of the short window.
fn limit_row(now: i64, age: i64, used: u64, reset_in: i64) -> String {
    let limits =
        json!({"short": {"used": used, "minutes": 300, "reset": now + reset_in}, "long": null});
    format!(
        "{}\n",
        json!({"at": now - age, "id": age, "text": SECRET, "limits": limits})
    )
}

#[test]
fn the_newest_row_wins_whatever_the_order_of_files_and_rows() {
    let world = World::new("latest");
    world.catalog(vec![route(
        "demo-logs",
        vec![limits_read(vec![limit("short")])],
    )]);
    let now = world.now;
    let empty = format!("{}\n", json!({"at": now - 1, "id": 0, "limits": null}));
    let future = limit_row(now, -60, 99, 900);
    world.log(
        "logs/new.jsonl",
        &[limit_row(now, 300, 30, 900), limit_row(now, 600, 60, 900)],
    );
    world.log(
        "logs/old.jsonl",
        &[limit_row(now, 60, 42, 900), empty, future],
    );
    world.age("logs/old.jsonl", 1);
    assert_eq!(
        world.status(),
        vec![
            limit_line(now, "short", "42", 60, 900),
            "demo demo-logs usage notes=rows_in_future:1".to_string(),
        ]
    );
}

#[test]
fn a_value_is_absent_once_its_window_has_reset() {
    let world = World::new("expired");
    world.catalog(vec![route(
        "demo-logs",
        vec![limits_read(vec![limit("short")])],
    )]);
    let absent = vec!["demo demo-logs usage short=absent"];
    // The older row is not used in place of the newest one, even if its own reset is later.
    let older = limit_row(world.now, 120, 10, 900);
    world.log(
        "logs/one.jsonl",
        &[older.clone(), limit_row(world.now, 60, 80, 0)],
    );
    assert_eq!(world.status(), absent);
    let no_reset = json!({"at": world.now - 60, "limits": {"short": {"used": 80}}});
    world.log("logs/one.jsonl", &[older, format!("{no_reset}\n")]);
    assert_eq!(world.status(), absent);
}

#[test]
fn limits_expire_on_their_own_and_stay_apart_from_sums() {
    let world = World::new("groups");
    let mut read = limits_read(vec![limit("short"), limit("long")]);
    read["sums"] = json!({"windows": [18000], "fields": [{"name": "input", "json": "/u/in"}]});
    world.catalog(vec![route("demo-logs", vec![read])]);
    let row = json!({"at": world.now - 60, "id": "a", "u": {"in": 7}, "limits": {
        "short": {"used": 80, "reset": world.now - 1}, "long": {"used": 12.5, "minutes": 300, "reset": world.now + 5}}});
    world.log("logs/one.jsonl", &[format!("{row}\n")]);
    assert_eq!(
        world.status(),
        vec![
            "demo demo-logs usage input_18000s=7 estimated".to_string(),
            limit_line(world.now, "long", "12.5", 60, 5),
            "demo demo-logs usage short=absent".to_string(),
        ]
    );
}

#[test]
fn a_limit_can_be_limited_to_the_rows_of_one_kind() {
    let world = World::new("only");
    let mut limit = limit("short");
    limit["only"] = json!({"json": "/kind", "equals": "main"});
    world.catalog(vec![route("demo-logs", vec![limits_read(vec![limit])])]);
    let row = |age: i64, kind: Value, used: u64| {
        let limits = json!({"short": {"used": used, "minutes": 300, "reset": world.now + 900}});
        format!(
            "{}\n",
            json!({"at": world.now - age, "id": age, "kind": kind, "limits": limits})
        )
    };
    let others = [
        row(40, json!("other"), 1),
        row(30, json!(null), 2),
        row(20, json!(["main"]), 3),
        row(10, json!("main "), 4),
    ];
    world.log(
        "logs/one.jsonl",
        &[row(50, json!("main"), 42), others.concat()],
    );
    assert_eq!(
        world.status(),
        vec![limit_line(world.now, "short", "42", 50, 900)]
    );
    world.log("logs/one.jsonl", &others);
    assert_eq!(world.status(), vec!["demo demo-logs usage short=absent"]);
}

// ---------------------------------------------------------------- snapshots

fn snapshot_read() -> Value {
    json!({
        "snapshot": {"id": "state", "dir": "~/.other", "file": "state.json", "written_by": "other-app",
            "time": "/checked", "items": "/list"},
        "limits": [
            {"id": "short", "only": {"json": "/id", "equals": "s"}, "used_percent": "/used",
                "window_minutes": "/minutes", "resets_at": "/reset"},
            {"id": "long", "only": {"json": "/id", "equals": "l"}, "used_percent": "/used",
                "window_minutes": "/minutes", "resets_at": "/reset"}]
    })
}

#[test]
fn a_snapshot_gives_the_limits_next_to_the_sums_of_the_same_route() {
    let world = World::new("snapshot");
    let log = log_read("~/.demo/logs", "*.jsonl", "all");
    world.catalog(vec![route("demo-logs", vec![log, snapshot_read()])]);
    world.log("logs/one.jsonl", &[world.row(60, json!("a"), 10, 1)]);
    let expect = |state: &[&str]| {
        let mut lines = sums("demo demo-logs usage", [10, 1, 10, 1]);
        lines.extend(
            state
                .iter()
                .map(|line| format!("demo demo-logs state {line}")),
        );
        assert_eq!(world.status(), lines);
    };
    expect(&["short=absent", "long=absent"]);
    let now = world.now;
    let file = |checked: Value| {
        let item = |id: &str, used: u64, reset: i64| json!({"id": id, "used": used, "minutes": 300, "reset": now + reset});
        let list = [item("l", 7, 900), item("s", 35, 0), item("x", 99, 900)];
        json!({"account": SECRET, "checked": checked, "list": list}).to_string()
    };
    // The short window has reset; the other is still true, however old the file is.
    world.log("../.other/state.json", &[file(json!(now - 500))]);
    let long = format!(
        "long=7% window_minutes=300 resets_at={} read_at={}",
        now + 900,
        now - 500
    );
    expect(&[&long, "short=absent"]);
    world.log("../.other/state.json", &[file(json!(now + 5))]);
    expect(&["short=absent", "long=absent", "notes=limits_in_future:2"]);
    world.log("../.other/state.json", &[file(Value::Null)]);
    expect(&["short=absent", "long=absent", "notes=limits_without_time:2"]);
    world.log("../.other/state.json", &["{broken".into(), SECRET.into()]);
    expect(&["error=not_json"]);
    world.log("../.other/state.json", &["x".repeat(4 * 1024 * 1024 + 1)]);
    expect(&["error=file_unreadable"]);
}

#[test]
fn the_folder_of_the_other_program_does_not_make_the_ai_present() {
    let world = World::new("other-only");
    fs::remove_dir_all(world.root.join("home/.demo")).unwrap();
    fs::create_dir_all(world.root.join("home/.other")).unwrap();
    world.catalog(vec![route("demo-logs", vec![snapshot_read()])]);
    let [scanned, _, read] = world.commands(&[]);
    assert!(scanned[0].contains("installed=false"), "{scanned:?}");
    assert!(read.is_empty(), "{read:?}");
}
