use monitor_core::jsonl::{aggregate, JsonlSpec, JsonlTotals};
use monitor_core::limits::NewestLimits;
use monitor_core::locallog::{sums_outcome, FileName, Scope, SumField};
use monitor_core::quota::Limit;
use monitor_core::recipe::{Outcome, Reading};
use monitor_core::route::{route_from_json, RouteSpec};
use serde_json::{json, Value};

fn log() -> Value {
    json!({
        "jsonl": {"id": "demo-log", "dir": "~/.demo/logs", "file": "*.jsonl", "time": "/at",
                  "identity": ["/id"], "identity_scope": "all"},
        "sums": {"windows": [18000, 604800],
                 "fields": [{"name": "input", "json": "/u/in"}, {"name": "output", "json": "/u/out"}]}
    })
}

/// The log with the value at `pointer` replaced, or removed when it is null.
fn changed(pointer: &str, value: Value) -> Value {
    let mut log = log();
    let (parent, key) = pointer.rsplit_once('/').unwrap();
    let object = log.pointer_mut(parent).unwrap().as_object_mut().unwrap();
    if value.is_null() {
        object.remove(key);
    } else {
        object.insert(key.into(), value);
    }
    log
}

fn route(reads: Vec<Value>, extra: Value) -> Result<RouteSpec, String> {
    let mut value = json!({
        "id": "demo-logs", "effort": "A", "auth": "none", "consent_required": false,
        "hosts": [], "endpoints": [], "source_level": "L2", "reads": reads
    });
    for (key, item) in extra.as_object().unwrap() {
        value[key] = item.clone();
    }
    route_from_json(&value).map_err(|error| format!("{error:?}"))
}

fn accepted(log: Value) -> bool {
    route(vec![log], json!({})).is_ok()
}

#[test]
fn a_local_log_is_read_from_the_catalog_and_runs_without_help() {
    let route = route(vec![log()], json!({})).unwrap();
    assert!(route.automatic() && route.has_reads());
    assert!(route.reads.is_empty());
    let log = &route.local.logs[0];
    assert_eq!(
        (log.id.as_str(), log.dir.as_str()),
        ("demo-log", "~/.demo/logs")
    );
    assert_eq!((&log.file, log.scope), (&FileName::AnyJsonl, Scope::All));
    assert_eq!(
        (log.time.as_str(), &log.identity),
        ("/at", &vec!["/id".to_string()])
    );
    assert_eq!(log.sums.as_ref().unwrap().windows, vec![18000, 604800]);
    assert_eq!(
        log.sums.as_ref().unwrap().fields[1],
        SumField {
            name: "output".into(),
            json: "/u/out".into(),
            inside: None,
            counts_as: None,
        }
    );
}

#[test]
fn only_a_plain_folder_below_home_is_accepted() {
    for dir in [
        "~",
        "~/",
        "/etc",
        "C:/x",
        "logs",
        "~/..",
        "~/a/../b",
        "~/./a",
        "~/a//b",
        "~/a/",
        "~/*",
        "~/a?",
        "~/%APPDATA%",
        "~/a\\b",
        "~/a:b",
        "~/$HOME",
        "%APPDATA%/x",
        "~other/x",
        "~/a\nb",
    ] {
        assert!(!accepted(changed("/jsonl/dir", json!(dir))), "{dir:?}");
    }
    assert!(accepted(changed("/jsonl/dir", json!("~/.a-b_c/d 1"))));
}

#[test]
fn a_file_is_every_jsonl_or_one_exact_name() {
    for name in [
        "*",
        "*.json",
        "a*.jsonl",
        "a/b.jsonl",
        "a\\b.jsonl",
        ".jsonl",
        "a.json",
        "",
        "..jsonl/x",
    ] {
        assert!(!accepted(changed("/jsonl/file", json!(name))), "{name:?}");
    }
    let route = route(vec![changed("/jsonl/file", json!("main.jsonl"))], json!({})).unwrap();
    let file = &route.local.logs[0].file;
    assert_eq!(file, &FileName::Exact("main.jsonl".into()));
    assert!(file.matches("main.jsonl") && !file.matches("main_full.jsonl"));
    assert!(FileName::AnyJsonl.matches("x.JSONL") && !FileName::AnyJsonl.matches("x.json"));
}

#[test]
fn missing_unknown_and_out_of_range_parts_are_refused() {
    for pointer in [
        "/jsonl/id",
        "/jsonl/dir",
        "/jsonl/file",
        "/jsonl/time",
        "/jsonl/identity",
        "/jsonl/identity_scope",
        "/sums",
        "/sums/windows",
        "/sums/fields",
    ] {
        assert!(
            !accepted(changed(pointer, Value::Null)),
            "without {pointer}"
        );
    }
    for pointer in ["/extra", "/endpoint", "/jsonl/extra", "/sums/extra"] {
        assert!(
            !accepted(changed(pointer, json!("GET /x"))),
            "with {pointer}"
        );
    }
    let field = |name: &str, json: &str| json!({"name": name, "json": json});
    for (pointer, value) in [
        ("/jsonl/id", json!("Not Plain")),
        ("/jsonl/time", json!("at")),
        ("/jsonl/identity", json!([])),
        ("/jsonl/identity", json!(["id"])),
        ("/jsonl/identity", json!(["/a", "/b", "/c", "/d", "/e"])),
        ("/jsonl/identity_scope", json!("folder")),
        ("/sums/windows", json!([])),
        ("/sums/windows", json!([0])),
        ("/sums/windows", json!([31 * 86400 + 1])),
        ("/sums/windows", json!([1, 2, 3, 4, 5])),
        ("/sums/windows", json!([60, 60])),
        ("/sums/fields", json!([])),
        ("/sums/fields", json!([field("a", "/x"), field("a", "/y")])),
        ("/sums/fields", json!([field("a b", "/x")])),
        ("/sums/fields", json!([field("a", "x")])),
        ("/sums/fields", json!([field("a", "/x/*")])),
        (
            "/sums/fields",
            json!([{"name": "a", "json": "/x", "transform": "number"}]),
        ),
    ] {
        assert!(
            !accepted(changed(pointer, value.clone())),
            "{pointer} {value}"
        );
    }
}

#[test]
fn a_log_route_talks_to_nobody_and_needs_nothing() {
    for extra in [
        json!({"hosts": ["127.0.0.1"]}),
        json!({"port": 80}),
        json!({"endpoints": ["GET /x"]}),
        json!({"auth": "api_key"}),
        json!({"consent_required": true}),
        json!({"source_level": "L3"}),
        json!({"source_level": "L1"}),
    ] {
        assert!(route(vec![log()], extra.clone()).is_err(), "{extra}");
    }
    let request = json!({"endpoint": "GET /x", "recipe": {"id": "r", "fields": []}});
    assert!(route(vec![log(), request], json!({"endpoints": ["GET /x"]})).is_err());
    assert!(
        route(vec![log(), log()], json!({})).is_err(),
        "same id twice"
    );
    assert!(route(vec![], json!({})).is_ok_and(|route| !route.automatic() && !route.has_reads()));
}

#[test]
fn a_log_must_be_inside_a_path_the_entry_detects() {
    let route = route(vec![log()], json!({})).unwrap();
    let inside = |paths: &[&str]| {
        let paths: Vec<String> = paths.iter().map(|path| path.to_string()).collect();
        route.stays_inside(&paths)
    };
    assert!(inside(&["~/.demo"]) && inside(&["~/.other", "~/.demo/logs"]));
    for paths in [
        &[][..],
        &["~"],
        &["~/"],
        &["~/.dem"],
        &["~/.demo/logs/deep"],
        &["~/.demo/log"],
    ] {
        assert!(!inside(paths), "{paths:?}");
    }
}

fn totals(counted: u64, seen: [u64; 2]) -> JsonlTotals {
    JsonlTotals {
        counted,
        tokens_in_window: vec![3.0, 9.0],
        per_token: vec![vec![1.0, 2.0], vec![4.0, 5.0]],
        seen_per_token: seen.to_vec(),
        ..JsonlTotals::default()
    }
}

#[test]
fn sums_are_estimates_and_a_category_never_seen_is_absent_not_zero() {
    let route = route(vec![log()], json!({})).unwrap();
    let sums = route.local.logs[0].sums.as_ref().unwrap();
    let all = sums_outcome(sums, &totals(3, [3, 1]), false);
    let expected = [
        ("input_18000s", 1.0),
        ("output_18000s", 2.0),
        ("input_604800s", 4.0),
        ("output_604800s", 5.0),
    ]
    .map(|(name, value)| (name.to_string(), Reading::Estimate(value)));
    assert_eq!((all.readings, all.missing.len()), (expected.to_vec(), 0));
    let one = sums_outcome(sums, &totals(3, [3, 0]), false);
    assert_eq!(one.missing, vec!["output_18000s", "output_604800s"]);
    let none = sums_outcome(sums, &totals(0, [0, 0]), false);
    assert_eq!((none.readings.len(), none.missing.len()), (0, 4));
    // Only when the logs are there and none changed in the period is the answer a true zero.
    let idle = sums_outcome(sums, &totals(0, [0, 0]), true);
    assert!(idle.missing.is_empty());
    assert!(idle
        .readings
        .iter()
        .all(|(_, value)| *value == Reading::Estimate(0.0)));
}

fn limit(id: &str) -> Value {
    json!({"id": id, "used_percent": "/used", "window_minutes": "/minutes", "resets_at": "/reset"})
}

/// The log without sums and with these limits.
fn with_limits(limits: Value) -> Value {
    let mut log = changed("/sums", Value::Null);
    log["limits"] = limits;
    log
}

#[test]
fn a_limit_is_declared_by_its_three_pointers_and_its_own_name() {
    assert!(accepted(with_limits(json!([limit("a"), limit("b")]))));
    let mut both = log();
    both["limits"] = json!([limit("a")]);
    assert!(accepted(both.clone()));
    // A name printed twice would hide which value is which.
    both["limits"] = json!([limit("input_18000s")]);
    assert!(!accepted(both));
    let edited = |key: &str, value: Value| {
        let mut limit = limit("a");
        if value.is_null() {
            limit.as_object_mut().unwrap().remove(key);
        } else {
            limit[key] = value;
        }
        json!([limit])
    };
    for limits in [
        json!([]),
        json!({}),
        json!([limit("a"), limit("a")]),
        json!([limit("a"), limit("b"), limit("c"), limit("d"), limit("e")]),
        edited("id", Value::Null),
        edited("used_percent", Value::Null),
        edited("window_minutes", Value::Null),
        edited("resets_at", Value::Null),
        edited("id", json!("Not Plain")),
        edited("used_percent", json!("used")),
        edited("resets_at", json!("/x/*")),
        edited("extra", json!(1)),
    ] {
        assert!(!accepted(with_limits(limits.clone())), "{limits}");
    }
}

#[test]
fn the_filter_of_a_limit_is_one_pointer_and_one_exact_text() {
    let with = |only: Value| {
        let mut limit = limit("a");
        limit["only"] = only;
        with_limits(json!([limit]))
    };
    assert!(accepted(with(json!({"json": "/kind", "equals": "main"}))));
    for only in [
        json!(null),
        json!("main"),
        json!({"json": "/kind"}),
        json!({"equals": "main"}),
        json!({"json": "kind", "equals": "main"}),
        json!({"json": "/kind/*", "equals": "main"}),
        json!({"json": "/kind", "equals": ""}),
        json!({"json": "/kind", "equals": 5}),
        json!({"json": "/kind", "equals": "x".repeat(65)}),
        json!({"json": "/kind", "equals": "main", "not": true}),
    ] {
        assert!(!accepted(with(only.clone())), "{only}");
    }
}

/// The only limit after these rows, and how many rows could not be used.
fn picked(rows: &[Value]) -> (Option<Limit>, u64, u64) {
    let route = route(vec![with_limits(json!([limit("a")]))], json!({})).unwrap();
    let log = &route.local.logs[0];
    let mut newest = NewestLimits::new(1);
    for row in rows {
        newest.see(&log.limits, &log.time, 1_000, row);
    }
    let counts = (newest.future, newest.no_time);
    let mut outcome = Outcome::default();
    newest.finish_into(&log.limits, 1_000, &mut outcome);
    let limit = match outcome.readings.first() {
        Some((name, Reading::Limit(limit))) if name == "a" => Some(*limit),
        None => {
            assert_eq!(outcome.missing, vec!["a"]);
            None
        }
        other => panic!("{other:?}"),
    };
    (limit, counts.0, counts.1)
}

#[test]
fn a_limit_is_one_value_with_its_window_its_reset_and_the_time_it_was_read() {
    let row = json!({"at": 900, "used": 12.5, "minutes": 300, "reset": 2_000});
    let limit = Limit {
        used_percent: 12.5,
        window_minutes: Some(300),
        resets_at: Some(2_000),
        read_at: 900,
    };
    assert_eq!(picked(std::slice::from_ref(&row)), (Some(limit), 0, 0));
    let late = json!({"at": 1_001, "used": 50, "minutes": 300, "reset": 2_000});
    let undated = json!({"used": 50, "minutes": 300, "reset": 2_000});
    let unrelated = json!({"text": "x"});
    assert_eq!(
        picked(&[row, late, undated, unrelated]),
        (Some(limit), 1, 1)
    );
}

#[test]
fn what_cannot_be_a_limit_is_absent_and_never_brings_back_an_older_one() {
    let good = json!({"at": 900, "used": 10, "minutes": 300, "reset": 2_000});
    for (used, reset) in [
        (json!(null), json!(2_000)),
        (json!(-1), json!(2_000)),
        (json!("NaN"), json!(2_000)),
        (json!([]), json!(2_000)),
        (json!(10), json!(null)),
        (json!(10), json!("soon")),
        (json!(10), json!(1_000)),
    ] {
        let bad = json!({"at": 950, "used": used, "minutes": 300, "reset": reset});
        assert_eq!(picked(&[good.clone(), bad.clone()]).0, None, "{bad}");
    }
}

#[test]
fn a_window_that_cannot_be_read_is_unknown_and_an_exceeded_limit_is_full() {
    for minutes in [json!(null), json!(0), json!(-5), json!(1.5), json!("x")] {
        let row = json!({"at": 900, "used": 130, "minutes": minutes, "reset": 2_000});
        let limit = picked(&[row]).0.unwrap();
        assert_eq!((limit.used_percent, limit.window_minutes), (100.0, None));
    }
}

fn snapshot() -> Value {
    json!({
        "snapshot": {"id": "state", "dir": "~/.other/caches", "file": "demo.json",
            "written_by": "other-app", "time": "/checked", "items": "/list"},
        "limits": [{"id": "short", "only": {"json": "/id", "equals": "short"}, "used_percent": "/used",
            "window_minutes": "/minutes", "resets_at": "/reset"}]
    })
}

#[test]
fn a_snapshot_is_one_plain_file_that_cannot_look_like_credentials() {
    let with = |key: &str, value: Value| {
        let mut read = snapshot();
        if value.is_null() {
            read["snapshot"].as_object_mut().unwrap().remove(key);
        } else {
            read["snapshot"][key] = value;
        }
        read
    };
    assert!(accepted(snapshot()));
    assert!(accepted(with("items", Value::Null)));
    assert!(accepted(with("other_account", json!(true))));
    assert!(accepted(with(
        "context",
        json!({"model": "/model", "size": "/size"})
    )));
    for file in [
        "*.json",
        "demo.jsonl",
        "demo",
        ".json",
        ".demo.json",
        "a/b.json",
        "auth.json",
        "my-Credentials.json",
        "access_token.json",
        "keys.json",
    ] {
        assert!(!accepted(with("file", json!(file))), "{file}");
    }
    for (key, value) in [
        ("id", Value::Null),
        ("dir", Value::Null),
        ("dir", json!("~/../x")),
        ("time", Value::Null),
        ("time", json!("checked")),
        ("items", json!("/list/*")),
        ("written_by", json!("Not Plain")),
        ("other_account", json!(false)),
        ("context", json!({"model": "/model"})),
        ("extra", json!(1)),
    ] {
        assert!(!accepted(with(key, value.clone())), "{key} {value}");
    }
    let mut without_limits = snapshot();
    without_limits.as_object_mut().unwrap().remove("limits");
    assert!(!accepted(without_limits));
    let mut same_id = snapshot();
    same_id["snapshot"]["id"] = json!("demo-log");
    assert!(route(vec![log(), snapshot()], json!({})).is_ok());
    assert!(route(vec![log(), same_id], json!({})).is_err());
}

#[test]
fn a_snapshot_outside_the_detected_paths_must_say_who_writes_it() {
    let paths = ["~/.demo".to_string()];
    let mut read = snapshot();
    let inside = |read: &Value| {
        let route = route(vec![read.clone()], json!({})).unwrap();
        assert!(route.automatic());
        route.stays_inside(&paths)
    };
    assert!(inside(&read));
    read["snapshot"]
        .as_object_mut()
        .unwrap()
        .remove("written_by");
    assert!(!inside(&read));
    read["snapshot"]["dir"] = json!("~/.demo/state");
    assert!(inside(&read));
}

#[test]
fn a_hidden_file_of_the_home_folder_is_read_only_when_it_is_the_detected_one() {
    let mut read = snapshot();
    read["snapshot"] = json!({"id": "state", "dir": "~", "file": ".demo.json", "time": "/checked"});
    let inside = |read: &Value, path: &str| {
        let route = route(vec![read.clone()], json!({})).unwrap();
        route.stays_inside(&[path.to_string()])
    };
    assert!(inside(&read, "~/.demo.json"));
    for path in ["~/.demo", "~/.demo.json.d", "~", "~/.other.json"] {
        assert!(!inside(&read, path), "{path}");
    }
    read["snapshot"]["written_by"] = json!("other-app");
    assert!(!accepted(read.clone()));
    read["snapshot"]["file"] = json!(".credentials.json");
    assert!(!accepted(read));
}

#[test]
fn a_snapshot_can_give_milliseconds_and_a_window_of_known_length() {
    let mut read = snapshot();
    read["snapshot"]["time_in"] = json!("milliseconds");
    read["snapshot"].as_object_mut().unwrap().remove("items");
    read["limits"] = json!([{"id": "short", "used_percent": "/used", "window_minutes": 300, "resets_at": "/reset"}]);
    let route = route(vec![read.clone()], json!({})).unwrap();
    let snapshot = &route.local.snapshots[0];
    let mut outcome = Default::default();
    let document = json!({"checked": 900_999, "used": 42, "reset": 2_000});
    let found = snapshot.read(&document, 1_000);
    found.finish_into(&snapshot.limits, 1_000, &mut outcome);
    let limit = Limit {
        used_percent: 42.0,
        window_minutes: Some(300),
        resets_at: Some(2_000),
        read_at: 900,
    };
    assert_eq!(
        outcome.readings,
        [("short".to_string(), Reading::Limit(limit))]
    );
    // A window alone says nothing: the row has no limit.
    assert_eq!(snapshot.read(&json!({}), 1_000).no_time, 0);
    for minutes in [json!(0), json!(-1), json!(1.5), json!("300")] {
        read["limits"][0]["window_minutes"] = minutes;
        assert!(!accepted(read.clone()));
    }
    read["limits"][0]["window_minutes"] = json!(300);
    read["snapshot"]["time_in"] = json!("hours");
    assert!(!accepted(read));
}

fn answer() -> Value {
    json!({
        "answer": {"id": "present", "question": "codex-limits", "items": "/list", "plan": "/plan"},
        "limits": [{"id": "short", "left_fraction": "/left", "window_minutes": 300, "resets_at": "/reset"}]
    })
}

#[test]
fn a_window_nobody_has_begun_is_zero_and_has_no_reset() {
    let read = |row: Value| picked(&[row]).0;
    let row =
        |used: f64, reset: Value| json!({"at": 900, "used": used, "minutes": 300, "reset": reset});
    let begun_by_nobody = Limit {
        used_percent: 0.0,
        window_minutes: Some(300),
        resets_at: None,
        read_at: 900,
    };
    assert_eq!(read(row(0.0, Value::Null)), Some(begun_by_nobody));
    // Good for as long as its window: one begun just after would have reset by then.
    assert_eq!(begun_by_nobody.good_until(), 900 + 300 * 60);
    // Something used and no reset, or a reset that cannot be read: not a limit.
    assert_eq!(read(row(1.0, Value::Null)), None);
    assert_eq!(read(row(0.0, json!("soon"))), None);
    assert_eq!(read(json!({"at": 900, "used": 0, "minutes": 300})), None);
    assert_eq!(read(json!({"at": 900, "used": 0, "reset": null})), None);
}

#[test]
fn the_answer_of_a_program_gives_limits_and_plan_as_of_now() {
    let route = route(vec![log(), answer()], json!({})).unwrap();
    let asked = &route.local.answers[0];
    let document = json!({"plan": "plus", "list": [{"left": 0.75, "reset": 2_000}]});
    let mut outcome = Default::default();
    let found = asked.read(&document, 900, 1_000);
    found.finish_into(&asked.limits, 1_000, &mut outcome);
    let limit = Limit {
        used_percent: 25.0,
        window_minutes: Some(300),
        resets_at: Some(2_000),
        read_at: 900,
    };
    assert_eq!(
        outcome.readings,
        [("short".to_string(), Reading::Limit(limit))]
    );
    assert_eq!(asked.latest(&document, 900).plan(), Some("plus"));
    assert_eq!(asked.latest(&json!({"plan": "a b"}), 900).plan(), None);
}

#[test]
fn the_catalog_can_only_name_a_known_question() {
    assert!(accepted(answer()));
    for (key, value) in [
        ("question", json!("any-program --flag")),
        ("question", json!(null)),
        ("program", json!("x")),
        ("items", json!("list")),
        ("plan", json!("plan")),
        ("context", json!({"size": "/s"})),
        ("context", json!({"model": "/m", "size": []})),
    ] {
        let mut read = answer();
        read["answer"][key] = value;
        assert!(!accepted(read), "{key}");
    }
    let mut same_id = answer();
    same_id["answer"]["id"] = json!("demo-log");
    assert!(route(vec![log(), same_id], json!({})).is_err());
    // One way to say how much is used, and only one.
    let mut both = answer();
    both["limits"][0]["used_percent"] = json!("/used");
    assert!(!accepted(both));
    let mut none = answer();
    none["limits"][0]
        .as_object_mut()
        .unwrap()
        .remove("left_fraction");
    assert!(!accepted(none));
}

fn priced_log() -> Value {
    json!({
        "jsonl": log()["jsonl"],
        "sums": {"windows": [100], "cost": {"model": "/m", "prompt": ["input"],
                "only": {"json": "/speed", "equals": "standard"}},
            "fields": [{"name": "input", "json": "/in"},
                {"name": "cached", "json": "/cached", "inside": "input"},
                {"name": "output", "json": "/out"},
                {"name": "thinking", "json": "/thinking", "inside": "output"}]}
    })
}

fn prices() -> Value {
    json!({"currency": "USD", "verified_at": "2026-12-27", "models": {
        "small-1": {"rates": {"input": 2, "cached": 0.5, "output": 10},
            "long": {"above": 1_000_000, "rates": {"input": 4, "cached": 1, "output": 20}}}}})
}

fn priced_route(log: Value, prices: Value) -> Result<RouteSpec, String> {
    route(vec![log], json!({"prices": prices}))
}

/// The cost lines of these rows: name, dollars, priced and unpriced responses; and what is absent.
type CostLines = (Vec<(String, f64, u64, u64)>, Vec<String>);

fn costs(rows: &[Value]) -> CostLines {
    let route = priced_route(priced_log(), prices()).unwrap();
    let sums = route.local.logs[0].sums.as_ref().unwrap();
    let spec = JsonlSpec {
        time: "/at".into(),
        tokens: sums.fields.iter().map(|field| field.json.clone()).collect(),
        dedupe: vec![],
        windows: vec![100],
        max_line_bytes: 10_000,
        max_dedupe: 10,
        max_dedupe_bytes: 1_000,
        cost: sums.pricing(route.local.prices.as_ref()).unwrap(),
    };
    let text: String = rows.iter().map(|row| format!("{row}\n")).collect();
    let outcome = sums_outcome(sums, &aggregate(text.as_bytes(), &spec, 1_000), false);
    let cost = |(name, reading): &(String, Reading)| match reading {
        Reading::Cost(cost) => Some((name.clone(), cost.dollars, cost.priced, cost.unpriced)),
        _ => None,
    };
    let absent = outcome
        .missing
        .into_iter()
        .filter(|name| name.starts_with("cost"));
    (
        outcome.readings.iter().filter_map(cost).collect(),
        absent.collect(),
    )
}

fn used(input: u64, cached: u64, output: u64) -> Value {
    json!({"at": 950, "m": "small-1", "speed": "standard", "in": input, "cached": cached,
        "out": output, "thinking": output / 2})
}

#[test]
fn a_part_is_priced_once_at_its_own_rate() {
    // 600,000 at 2, 400,000 at 0.5, 100,000 at 10; the thinking is a detail of the output.
    let (lines, absent) = costs(&[used(1_000_000, 400_000, 100_000)]);
    assert_eq!(absent, Vec::<String>::new());
    assert_eq!(lines.len(), 2);
    for (line, name) in lines.iter().zip(["cost_100s", "cost_100s.small-1"]) {
        assert_eq!((line.0.as_str(), line.2, line.3), (name, 1, 0));
        assert!((line.1 - 2.4).abs() < 1e-9, "{line:?}");
    }
}

#[test]
fn a_long_prompt_changes_the_price_of_its_own_request_only() {
    let (lines, _) = costs(&[
        used(1_000_001, 0, 0),
        used(500_000, 0, 0),
        used(1_000_000, 0, 0),
    ]);
    assert!(
        (lines[0].1 - (4.000_004 + 1.0 + 2.0)).abs() < 1e-9,
        "{lines:?}"
    );
}

#[test]
fn what_has_no_price_is_counted_and_never_free() {
    let changed = |key: &str, value: Value| {
        let mut row = used(10, 0, 1);
        row[key] = value;
        row
    };
    for row in [
        changed("m", json!("small-2")),
        changed("m", json!(null)),
        changed("m", json!("<x y>")),
        changed("speed", json!("fast")),
        changed("cached", json!(11)),
        changed("cached", json!(null)),
        changed("out", json!(-1)),
    ] {
        let (lines, absent) = costs(std::slice::from_ref(&row));
        assert_eq!((lines.len(), absent.len()), (0, 2), "{row}");
        let (lines, _) = costs(&[row.clone(), used(1_000_000, 0, 0)]);
        assert_eq!((lines[0].1, lines[0].2, lines[0].3), (2.0, 1, 1), "{row}");
    }
    // A row without tokens and a row before the window have nothing to price.
    let mut old = changed("m", json!("small-2"));
    old["at"] = json!(1);
    let mut empty = used(0, 0, 0);
    empty["m"] = json!("<none>");
    assert_eq!(
        costs(&[old, empty]).0,
        vec![("cost_100s".to_string(), 0.0, 0, 0)]
    );
}

#[test]
fn many_models_are_told_apart_up_to_a_limit() {
    let rows: Vec<Value> = (0..30)
        .map(|index| {
            let mut row = used(1, 0, 0);
            row["m"] = json!(format!("m{index:02}"));
            row
        })
        .collect();
    let (_, absent) = costs(&rows);
    assert_eq!(absent.len(), 1 + 16 + 1);
    assert_eq!(absent.last().unwrap(), "cost_100s.other");
}

#[test]
fn prices_must_fit_the_fields_of_the_log() {
    assert!(priced_route(priced_log(), prices()).is_ok());
    assert!(route(vec![priced_log()], json!({})).is_err(), "no prices");
    let edited = |mut root: Value, pointer: &str, value: Value| {
        let (parent, key) = pointer.rsplit_once('/').unwrap();
        let parent = root.pointer_mut(parent).unwrap().as_object_mut().unwrap();
        if value.is_null() {
            parent.remove(key);
        } else {
            parent.insert(key.into(), value);
        }
        root
    };
    let model = "/models/small-1";
    for (pointer, value) in [
        ("/currency", json!("EUR")),
        ("/verified_at", Value::Null),
        ("/models", json!({})),
        ("/models/a b", json!({"rates": {"input": 1, "output": 1}})),
        ("/extra", json!(1)),
        (&format!("{model}/rates/output"), Value::Null),
        (&format!("{model}/rates/unknown"), json!(1)),
        (&format!("{model}/rates/input"), json!(-1)),
        (&format!("{model}/rates/input"), json!("2")),
        (&format!("{model}/long/above"), Value::Null),
        (&format!("{model}/long/rates/input"), Value::Null),
    ] {
        let prices = edited(prices(), pointer, value.clone());
        assert!(
            priced_route(priced_log(), prices).is_err(),
            "{pointer} {value}"
        );
    }
    for (pointer, value) in [
        ("/sums/cost/model", Value::Null),
        ("/sums/cost/prompt", json!([])),
        ("/sums/cost/prompt", json!(["unknown"])),
        ("/sums/cost/extra", json!(1)),
        ("/sums/fields/1/inside", json!("unknown")),
        ("/sums/fields/1/inside", json!("thinking")),
        ("/sums/fields/0/name", json!("cost")),
    ] {
        let mut log = priced_log();
        if let Some(rest) = pointer.strip_prefix("/sums/fields/") {
            let (index, key) = rest.split_once('/').unwrap();
            log["sums"]["fields"][index.parse::<usize>().unwrap()][key] = value.clone();
        } else {
            log = edited(log, pointer, value.clone());
        }
        assert!(priced_route(log, prices()).is_err(), "{pointer} {value}");
    }
}

/// A program that keeps a history of its limits and never says when they reset.
fn history() -> Value {
    json!({
        "snapshot": {"id": "history", "dir": "~/.demo/state", "file": "history.json",
            "newest_of": "/samples", "time": "/t", "time_in": "milliseconds"},
        "limits": [{"id": "short", "used_percent": "/u/a", "window_minutes": 300, "resets_at": null}],
    })
}

#[test]
fn of_a_history_only_the_newest_item_counts_whatever_the_order() {
    let route = route(vec![history()], json!({})).unwrap();
    let snapshot = &route.local.snapshots[0];
    let read = |samples: Value, now: i64| {
        let mut outcome = Outcome::default();
        let found = snapshot.read(&json!({ "samples": samples }), now);
        found.finish_into(&snapshot.limits, now, &mut outcome);
        outcome
    };
    let limit = |used_percent: f64, read_at: i64| Limit {
        used_percent,
        window_minutes: Some(300),
        resets_at: None,
        read_at,
    };
    let samples = json!([{"t": 5_000, "u": {"a": 10}}, {"t": 9_500, "u": {"a": 44}}, {"t": 7_000, "u": {"a": 80}}, {"u": {"a": 99}}, 3]);
    let found = read(samples.clone(), 100);
    assert_eq!(
        found.readings,
        [("short".to_string(), Reading::Limit(limit(44.0, 9)))]
    );
    // Nobody says when it resets: after its own length it cannot be true any more.
    let late = read(samples, 9 + 300 * 60);
    assert_eq!(
        (late.readings.len(), late.expired),
        (0, vec![limit(44.0, 9)])
    );
    // The newest one says less: an older one does not take its place.
    let less = read(
        json!([{"t": 5_000, "u": {"a": 10}}, {"t": 6_000, "u": {}}]),
        100,
    );
    assert_eq!((less.readings.len(), less.missing.len()), (0, 1));
    for nothing in [json!([]), json!(null), json!([1, {}])] {
        assert_eq!(read(nothing, 100).missing.len(), 1);
    }
}

#[test]
fn a_history_has_no_other_list_and_a_reset_never_told_is_said_in_words() {
    let accepted = |read: Value| route(vec![read], json!({})).is_ok();
    assert!(accepted(history()));
    let mut two = history();
    two["snapshot"]["items"] = json!("/other");
    assert!(!accepted(two));
    let mut wrong = history();
    wrong["snapshot"]["newest_of"] = json!("samples");
    assert!(!accepted(wrong));
    let mut silent = history();
    silent["limits"][0]
        .as_object_mut()
        .unwrap()
        .remove("resets_at");
    assert!(!accepted(silent), "forgotten is not the same as never told");
    let mut endless = history();
    endless["limits"][0]["window_minutes"] = json!("/w");
    assert!(
        !accepted(endless),
        "without a length it would be good for ever"
    );
}
