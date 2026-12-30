//! The models of a program that runs them on this machine, from its server to the interface.

use monitor_core::egress::{Egress, Limits, Request, Response, Transport, TransportError};
use monitor_core::fetch::route_policy;
use monitor_reader::files::DEFAULT_LIMITS;
use monitor_reader::locallog::LogAccess;
use monitor_reader::logcache::LogCache;
use monitor_reader::probe::SystemProbe;
use monitor_reader::reading::{read_catalog, Preferences};
use monitor_reader::report::snapshot_of;
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

const NOW: i64 = 1_800_000_000;

/// What the server says is in memory.
#[derive(Clone)]
struct Server(Value);

impl Transport for Server {
    fn send(&self, request: &Request, _: &Limits) -> Result<Response, TransportError> {
        if self.0.is_null() {
            return Err(TransportError::Connection);
        }
        let body = match request.url.rsplit('/').next() {
            Some("tags") => json!({"models": [{"size": 1}, {"size": 2}, {"size": 3}]}),
            Some("ps") => json!({"models": self.0}),
            _ => json!({"version": "1"}),
        };
        Ok(Response {
            status: 200,
            headers: Vec::new(),
            body: body.to_string().into_bytes(),
        })
    }
}

fn ollama(loaded: Value) -> Value {
    provider("ollama", vec![], loaded).unwrap()
}

fn provider(id: &str, folders: Vec<PathBuf>, loaded: Value) -> Option<Value> {
    let all = providers(folders, &["ollama"], loaded);
    all.into_iter().find(|one| one["id"] == id)
}

fn providers(folders: Vec<PathBuf>, running: &[&str], loaded: Value) -> Vec<Value> {
    let access = LogAccess {
        home: PathBuf::from("no-home"),
        now_unix: NOW,
        limits: DEFAULT_LIMITS,
        days: Vec::new(),
        answers: Default::default(),
    };
    let running = running.iter().map(|name| name.to_string()).collect();
    let found = read_catalog(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../catalog"),
        &SystemProbe::with_inputs(PathBuf::from("no-home"), folders, running),
        &Preferences::default(),
        &access,
        &mut LogCache::default(),
        |route| Egress::new(Server(loaded.clone()), route_policy(route, "test")),
    );
    let found: Vec<_> = found.unwrap().into_iter().map(Result::unwrap).collect();
    let snapshot = snapshot_of(&found, &[], NOW, &BTreeSet::new());
    snapshot["providers"].as_array().unwrap().clone()
}

#[test]
fn the_models_in_memory_are_given_with_their_share_of_the_graphics_card() {
    let provider = ollama(json!([
        {"name": "small:4b", "size": 4_000_000_000_u64, "size_vram": 3_000_000_000_u64, "expires_at": NOW + 240},
        // Kept in memory for ever: a date centuries away is not a time to wait for.
        {"name": "big:70b", "size": 40_000_000_000_u64, "size_vram": 0, "expires_at": "2318-04-08T00:00:00Z"},
    ]));
    assert_eq!(provider["state"], "no_limit");
    assert_eq!(
        provider["local"],
        json!({"installed": 3, "memoryGigabytes": null, "loaded": [
            {"name": "small:4b", "gigabytes": 4.0, "gpuPercent": 75.0, "unloadsAt": NOW + 240},
            {"name": "big:70b", "gigabytes": 40.0, "gpuPercent": 0.0, "unloadsAt": null},
        ]})
    );
}

#[test]
fn nothing_in_memory_is_said_and_a_strange_list_is_not_guessed() {
    let empty = json!({"installed": 3, "memoryGigabytes": null, "loaded": []});
    assert_eq!(ollama(json!([]))["local"], empty);
    let strange = ollama(json!([{"size": 4}]));
    assert_eq!(strange["local"], Value::Null);
    let partial = ollama(json!([{"name": "small:4b"}]));
    assert_eq!(
        partial["local"]["loaded"],
        json!([{"name": "small:4b", "gigabytes": null, "gpuPercent": null, "unloadsAt": null}])
    );
}

#[test]
fn a_server_that_is_off_is_not_running() {
    let off = ollama(Value::Null);
    assert_eq!(
        (&off["state"], &off["problem"]),
        (&json!("unavailable"), &json!("not_running"))
    );
    assert_eq!(ollama(json!([]))["problem"], Value::Null);
}

#[test]
fn a_program_that_cannot_start_is_told_and_one_nobody_can_read_is_not() {
    let dir = std::env::temp_dir().join(format!("monitor-local-{}", std::process::id()));
    let package = dir.join("node_modules/demo");
    std::fs::create_dir_all(&package).unwrap();
    let script =
        "@ECHO off\r\n\"%_prog%\"  \"%dp0%/node_modules/demo/run.js\" %*\r\n".replace('/', "\\");
    std::fs::write(dir.join("gemini.cmd"), script).unwrap();
    let problem = || provider("gemini", vec![dir.clone()], json!([])).unwrap()["problem"].clone();
    assert_eq!(problem(), "broken_program");
    std::fs::write(package.join("run.js"), "").unwrap();
    assert_eq!(problem(), Value::Null);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn an_ai_whose_models_run_here_says_so_even_when_it_is_off() {
    let all = providers(vec![], &["antigravity", "ollama"], Value::Null);
    let here: Vec<_> = all
        .iter()
        .map(|one| (&one["id"], &one["runsHere"]))
        .collect();
    let (online, local) = (json!("antigravity"), json!("ollama"));
    assert_eq!(here, [(&local, &json!(true)), (&online, &json!(false))]);
}
