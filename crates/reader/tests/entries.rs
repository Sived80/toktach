use monitor_reader::entries::{load_entries, Loaded};
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};

fn catalog_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "monitor-entries-test-{}-{name}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn write(dir: &Path, name: &str, value: &Value) {
    fs::write(dir.join(name), value.to_string()).unwrap();
}

fn route(id: &str) -> Value {
    json!({
        "id": id, "effort": "A", "auth": "none", "consent_required": false,
        "hosts": ["127.0.0.1"], "port": 1, "endpoints": ["GET /x"]
    })
}

fn entry(id: &str, routes: Vec<Value>) -> Value {
    json!({
        "id": id,
        "detect": {"executables": [], "paths": [], "env_names": [], "local_ports": [],
                   "processes": ["x"]},
        "routes": routes
    })
}

#[test]
fn an_entry_is_read_with_its_detection_spec_and_typed_routes() {
    let dir = catalog_dir("typed");
    write(
        &dir,
        "demo.json",
        &entry("demo", vec![route("demo-a"), route("demo-b")]),
    );
    let loaded = load_entries(&dir).unwrap();
    assert_eq!(loaded.len(), 1);
    let Loaded::Entry(found) = &loaded[0] else {
        panic!("expected a usable entry");
    };
    assert_eq!(found.id, "demo");
    assert_eq!(found.detect.processes, vec!["x"]);
    let ids: Vec<&str> = found.routes.iter().map(|r| r.id.as_str()).collect();
    assert_eq!(ids, vec!["demo-a", "demo-b"]);
}

#[test]
fn entries_come_in_file_order_and_the_template_and_other_files_are_skipped() {
    let dir = catalog_dir("order");
    write(
        &dir,
        "_template.json",
        &entry("my-ai", vec![route("my-ai-a")]),
    );
    write(&dir, "b.json", &entry("b", vec![route("b-a")]));
    write(&dir, "a.json", &entry("a", vec![route("a-a")]));
    fs::write(dir.join("notes.txt"), "ignored").unwrap();
    let ids: Vec<String> = load_entries(&dir)
        .unwrap()
        .into_iter()
        .map(|loaded| match loaded {
            Loaded::Entry(found) => found.id,
            Loaded::Unusable(why) => why.to_string(),
        })
        .collect();
    assert_eq!(ids, vec!["a", "b"]);
}

#[test]
fn an_entry_that_cannot_be_read_becomes_a_line_and_does_not_stop_the_others() {
    let dir = catalog_dir("broken");
    fs::write(dir.join("a.json"), "{ not json").unwrap();
    write(
        &dir,
        "b.json",
        &json!({"id": "b", "detect": 5, "routes": []}),
    );
    let mut bad = route("c-a");
    bad["effort"] = json!("Z");
    write(&dir, "c.json", &entry("c", vec![bad]));
    write(&dir, "d.json", &entry("d", vec![route("d-a")]));
    let lines: Vec<String> = load_entries(&dir)
        .unwrap()
        .into_iter()
        .map(|loaded| match loaded {
            Loaded::Entry(found) => format!("entry {}", found.id),
            Loaded::Unusable(why) => why.to_string(),
        })
        .collect();
    assert_eq!(
        lines,
        vec![
            "a error=unreadable_entry",
            "b error=unreadable_entry",
            "c error=bad_route",
            "entry d",
        ]
    );
}

#[test]
fn a_missing_catalog_folder_is_an_error() {
    assert!(load_entries(&catalog_dir("gone").join("nope")).is_err());
}

// ---------------------------------------------------------------- limits

fn lines_of(dir: &Path) -> Vec<String> {
    load_entries(dir)
        .unwrap()
        .into_iter()
        .map(|loaded| match loaded {
            Loaded::Entry(found) => format!("entry {}", found.id),
            Loaded::Unusable(why) => why.to_string(),
        })
        .collect()
}

/// A valid entry padded with spaces to exactly `bytes`.
fn padded(id: &str, bytes: usize) -> String {
    let text = entry(id, vec![route("r")]).to_string();
    format!("{text}{}", " ".repeat(bytes - text.len()))
}

#[test]
fn an_entry_over_the_size_limit_is_refused_by_name_and_the_others_are_read() {
    let dir = catalog_dir("large");
    let limit = 256 * 1024;
    fs::write(dir.join("a.json"), padded("a", limit)).unwrap();
    fs::write(dir.join("b.json"), padded("b", limit + 1)).unwrap();
    write(&dir, "c.json", &entry("c", vec![route("r")]));
    assert_eq!(
        lines_of(&dir),
        vec!["entry a", "b error=entry_too_large", "entry c"]
    );
}

#[test]
fn a_catalog_with_too_many_entries_is_an_error_not_a_silent_selection() {
    let dir = catalog_dir("many");
    for index in 0..256 {
        fs::write(dir.join(format!("{index:03}.json")), "{}").unwrap();
    }
    assert_eq!(load_entries(&dir).unwrap().len(), 256);
    fs::write(dir.join("one-more.json"), "{}").unwrap();
    assert_eq!(
        load_entries(&dir).unwrap_err().kind(),
        std::io::ErrorKind::QuotaExceeded
    );
}
