//! What a front end receives: data, not lines.

use monitor_core::egress::{Egress, Limits, Request, Response, Transport, TransportError};
use monitor_core::fetch::{route_policy, DataState, FetchError};
use monitor_core::plan::{Choice, State};
use monitor_reader::entries::Unusable;
use monitor_reader::files::DEFAULT_LIMITS;
use monitor_reader::locallog::LogAccess;
use monitor_reader::logcache::LogCache;
use monitor_reader::probe::SystemProbe;
use monitor_reader::reading::{read_catalog, AiReading, Attempt, Preferences};
use serde_json::{json, Value};
use std::fs;
use std::path::PathBuf;

/// Port 1 fails, port 2 answers without the field, any other gives it.
struct ByPort;

impl Transport for ByPort {
    fn send(&self, request: &Request, _: &Limits) -> Result<Response, TransportError> {
        if request.url.contains(":1/") {
            return Err(TransportError::Connection);
        }
        let body = if request.url.contains(":2/") {
            "{}"
        } else {
            "{\"n\": 7}"
        };
        Ok(Response {
            status: 200,
            headers: Vec::new(),
            body: body.into(),
        })
    }
}

fn route(id: &str, port: u16) -> Value {
    let fields = json!([{"name": "n", "json": "/n", "transform": "number"}]);
    json!({
        "id": id, "effort": "A", "auth": "none", "consent_required": false,
        "hosts": ["127.0.0.1"], "port": port, "endpoints": ["GET /x"],
        "reads": [{"endpoint": "GET /x", "recipe": {"id": "r", "fields": fields}}],
        "source_level": "L2", "terms_risk": "none", "official": true,
        "provenance": "measured", "confidence": "high", "status": "first_round"
    })
}

fn read(
    name: &str,
    routes: Vec<Value>,
    preferences: &Preferences,
) -> Vec<Result<AiReading, Unusable>> {
    let dir: PathBuf =
        std::env::temp_dir().join(format!("monitor-reading-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let detect = json!({"executables": [], "paths": [], "env_names": [], "local_ports": [], "processes": ["x"]});
    let entry = json!({"id": "demo", "detect": detect, "routes": routes});
    fs::write(dir.join("demo.json"), entry.to_string()).unwrap();
    fs::write(dir.join("zz.json"), "{").unwrap();
    let probe = SystemProbe::with_inputs(dir.clone(), Vec::new(), vec!["x".into()]);
    let access = LogAccess {
        home: dir.clone(),
        now_unix: 0,
        limits: DEFAULT_LIMITS,
        days: Vec::new(),
        answers: Default::default(),
    };
    let send = |route: &_| Egress::new(ByPort, route_policy(route, "test"));
    let found = read_catalog(
        &dir,
        &probe,
        preferences,
        &access,
        &mut LogCache::default(),
        send,
    )
    .unwrap();
    fs::remove_dir_all(&dir).unwrap();
    found
}

#[test]
fn routes_are_tried_in_order_until_one_gives_a_value() {
    let routes = vec![route("a", 1), route("b", 2), route("c", 3), route("d", 4)];
    let found = read("order", routes, &Preferences::default());
    let demo = found[0].as_ref().unwrap();
    let tried: Vec<_> = demo
        .attempts
        .iter()
        .map(|attempt| match attempt {
            Attempt::Read { reading, .. } => (reading.route_id.as_str(), reading.data_state()),
            Attempt::Skipped { route } => (route.as_str(), DataState::NotRead),
        })
        .collect();
    assert_eq!(
        tried,
        vec![
            ("a", DataState::Failed),
            ("b", DataState::Empty),
            ("c", DataState::Complete)
        ]
    );
    let Attempt::Read { reading, .. } = &demo.attempts[0] else {
        panic!("the first route was read");
    };
    assert!(matches!(
        reading.results[0].outcome,
        Err(FetchError::Egress(_))
    ));
    assert_eq!(
        found[1],
        Err(Unusable {
            name: "zz".into(),
            reason: "unreadable_entry"
        })
    );
}

#[test]
fn an_ai_that_is_off_has_its_state_and_nothing_is_tried() {
    let mut preferences = Preferences::default();
    preferences.choices.insert("demo".into(), Choice::Disable);
    let found = read("off", vec![route("a", 3)], &preferences);
    let demo = found[0].as_ref().unwrap();
    assert_eq!((demo.plan.state, demo.attempts.len()), (State::Disabled, 0));
}
