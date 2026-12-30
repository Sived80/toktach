//! What was read of a log, written as JSON and read again.

use monitor_core::conversation::{LogState, StateSpec};
use monitor_core::jsonl::{digest, Digest, JsonlSpec};
use monitor_core::limits::NewestLimits;
use monitor_core::locallog::LocalLog;
use monitor_core::mark::mark;
use monitor_core::route::route_from_json;
use serde_json::{json, Value};

const NOW: i64 = 1_792_663_200;

/// A log with everything that can be saved.
fn log() -> LocalLog {
    let read = json!({
        "jsonl": {"id": "usage", "dir": "~/.demo", "file": "*.jsonl", "time": "/at",
            "identity": ["/id"], "identity_scope": "all"},
        "sums": {"windows": [600], "fields": [{"name": "a", "json": "/a"}, {"name": "b", "json": "/b"}]},
        "limits": [{"id": "main", "used_percent": "/used", "window_minutes": "/minutes", "resets_at": "/reset"},
            {"id": "other", "used_percent": "/none", "window_minutes": 5, "resets_at": "/none"}],
        "context": {"used": "/a", "model": "/model"}, "plan": "/plan"
    });
    let route = json!({"id": "logs", "effort": "A", "auth": "none", "consent_required": false,
        "hosts": [], "endpoints": [], "reads": [read], "source_level": "L2"});
    route_from_json(&route).unwrap().local.logs.remove(0)
}

fn spec() -> JsonlSpec {
    JsonlSpec {
        time: "/at".into(),
        tokens: vec!["/a".into(), "/b".into()],
        dedupe: vec!["/id".into()],
        windows: vec![600],
        max_line_bytes: 1_000,
        max_dedupe: 10,
        max_dedupe_bytes: 1_000,
        cost: None,
    }
}

fn read() -> (Digest, NewestLimits, LogState) {
    let rows = [
        json!({"at": NOW - 9, "id": "first", "a": 5}),
        json!({"at": NOW - 8, "id": null, "a": 7, "b": -1}),
        json!({"at": NOW - 7, "used": 12.5, "reset": NOW + 60, "model": "m-1", "plan": "pro"}),
        json!({"a": 1}),
    ];
    let text = rows.map(|row| format!("{row}\n")).concat() + "not json\n";
    let log = log();
    let (mut limits, mut state) = (NewestLimits::new(2), LogState::default());
    let found = digest(text.as_bytes(), &spec(), &mut |row, _| {
        limits.see(&log.limits, &log.time, NOW, row);
        state.see(&log.state, &log.time, NOW, row);
    });
    assert_ne!(log.state, StateSpec::default());
    (found.finished, limits, state)
}

/// As the file gives it back.
fn written(value: &Value) -> Value {
    serde_json::from_str(&value.to_string()).unwrap()
}

#[test]
fn everything_comes_back_as_it_was() {
    let (rows, limits, state) = read();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows.newest(), Some(NOW - 8));
    assert_eq!(
        Digest::from_saved(&written(&rows.to_saved()), 2),
        Some(rows)
    );
    let again = NewestLimits::from_saved(&written(&limits.to_saved()));
    assert_eq!(again, Some(limits));
    assert_eq!(
        LogState::from_saved(&written(&state.to_saved())),
        Some(state)
    );
}

#[test]
fn rows_with_another_number_of_columns_are_refused() {
    let saved = read().0.to_saved();
    assert_eq!(Digest::from_saved(&saved, 1), None);
    assert_eq!(Digest::from_saved(&saved, 3), None);
}

#[test]
fn a_part_out_of_place_is_refused() {
    let (rows, limits, state) = read();
    let changed = |mut value: Value, at: &str, to: Value| {
        *value.pointer_mut(at).unwrap() = to;
        value
    };
    for (at, to) in [
        ("/lines", json!([1])),
        ("/rows/0/0", json!("now")),
        ("/rows/0/1", json!("short")),
        ("/rows/0/3", json!(4)),
        ("/rows/0/5", json!(-1)),
        ("/rows/0/5", json!(0.5)),
        ("/models", json!(["a text with spaces"])),
    ] {
        let value = changed(rows.to_saved(), at, to);
        assert_eq!(Digest::from_saved(&value, 2), None, "{at}");
    }
    let value = changed(limits.to_saved(), "/newest/0/1/0", json!(101));
    assert_eq!(NewestLimits::from_saved(&value), None);
    let value = changed(state.to_saved(), "/plan/1", json!("a text with spaces"));
    assert_eq!(LogState::from_saved(&value), None);
    assert_eq!(LogState::from_saved(&Value::Null), None);
}

#[test]
fn a_mark_tells_texts_apart_and_does_not_hold_them() {
    assert_eq!(mark(b"one"), mark(b"one"));
    assert_ne!(mark(b"one"), mark(b"two"));
    assert!(!read().0.to_saved().to_string().contains("first"));
}
