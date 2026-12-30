//! Between two full readings, only what changes by the second on this machine is asked again.

use monitor_core::egress::{Egress, Limits, Request, Response, Transport, TransportError};
use monitor_core::fetch::route_policy;
use monitor_core::route::RouteSpec;
use monitor_reader::journal::Journal;
use monitor_reader::link::{Links, Offers, Wish};
use monitor_reader::reading::Preferences;
use monitor_reader::session::{Period, Session};
use serde_json::{json, Value};
use std::cell::{Cell, RefCell};
use std::fs;
use std::path::PathBuf;
use std::rc::Rc;

/// A program that runs models: how many are in memory, whether it answers, and what it was asked.
#[derive(Default)]
struct Runner {
    loaded: Cell<usize>,
    silent: Cell<bool>,
    asked: RefCell<Vec<String>>,
}

struct Wire(Rc<Runner>);

impl Transport for Wire {
    fn send(&self, request: &Request, _: &Limits) -> Result<Response, TransportError> {
        let path = request.url.rsplit('/').next().unwrap().to_string();
        let models = if path == "ps" { self.0.loaded.get() } else { 3 };
        self.0.asked.borrow_mut().push(path);
        if self.0.silent.get() {
            return Err(TransportError::Connection);
        }
        let list: Vec<Value> = (0..models)
            .map(|index| json!({"name": format!("m{index}")}))
            .collect();
        Ok(Response {
            status: 200,
            headers: Vec::new(),
            body: json!({ "models": list }).to_string().into(),
        })
    }
}

struct World {
    dir: PathBuf,
    runner: Rc<Runner>,
    session: Session,
}

impl World {
    /// `PATH` is always there, so the entry is found on every machine.
    fn new(name: &str, kind: &str) -> Self {
        let dir =
            std::env::temp_dir().join(format!("monitor-session-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let read = |path: &str, name: &str, transform: &str, json: &str| json!({"endpoint": format!("GET /{path}"), "recipe": {"id": path, "fields": [{"name": name, "json": json, "transform": transform}]}});
        let entry = json!({"id": "demo", "category": kind,
            "detect": {"executables": [], "paths": [], "env_names": ["PATH"], "local_ports": [], "processes": []},
            "routes": [{"id": "demo-local", "effort": "A", "auth": "none", "consent_required": false,
                "hosts": ["127.0.0.1"], "port": 9, "endpoints": ["GET /tags", "GET /ps"], "source_level": "L2",
                "reads": [read("tags", "installed", "count", "/models/*"), read("ps", "model_names", "texts", "/models/*/name")]}]});
        fs::write(dir.join("demo.json"), entry.to_string()).unwrap();
        Self {
            dir,
            runner: Rc::default(),
            session: Session::default(),
        }
    }

    fn egress(&self) -> impl Fn(&RouteSpec) -> Egress<Wire> {
        let runner = self.runner.clone();
        move |route| Egress::new(Wire(runner.clone()), route_policy(route, "test"))
    }

    fn read(&mut self) -> Value {
        let period = Period {
            days: 1,
            utc_offset: 0,
            ask: false,
        };
        let egress = self.egress();
        let preferences = Preferences::default();
        let read = self.session.read(&self.dir, &preferences, &period, egress);
        self.runner.asked.borrow_mut().clear();
        read.unwrap()["snapshot"].take()
    }

    fn glance(&mut self) -> Option<Value> {
        let egress = self.egress();
        self.session.glance(egress)
    }

    fn asked(&self) -> Vec<String> {
        self.runner.asked.take()
    }
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

fn loaded(snapshot: &Value) -> usize {
    let models = &snapshot["providers"][0]["local"]["loaded"];
    models.as_array().unwrap().len()
}

#[test]
fn a_model_that_enters_or_leaves_the_memory_is_seen_at_a_glance() {
    let mut world = World::new("glance", "local");
    assert_eq!(loaded(&world.read()), 0);
    world.runner.loaded.set(1);
    let seen = world.glance().unwrap();
    assert_eq!(
        (loaded(&seen), &seen["providers"][0]["local"]["installed"]),
        (1, &json!(3))
    );
    assert_eq!(world.asked(), ["ps"], "only what is in memory is asked");
    assert_eq!(world.glance(), None, "nothing new, nothing to draw");
    world.runner.loaded.set(0);
    assert_eq!(loaded(&world.glance().unwrap()), 0);
}

#[test]
fn a_program_that_stops_answering_waits_for_the_next_full_reading() {
    let mut world = World::new("silent", "local");
    world.runner.loaded.set(1);
    world.read();
    world.runner.silent.set(true);
    assert_eq!(world.glance(), None);
    world.read();
    assert_eq!(world.glance(), None);
    assert!(world.asked().is_empty(), "closed at the last reading");
}

#[test]
fn an_ai_that_does_not_run_here_is_never_asked_at_a_glance() {
    let mut world = World::new("away", "cloud");
    assert_eq!(world.glance(), None, "before the first reading");
    world.read();
    world.runner.loaded.set(1);
    assert_eq!(world.glance(), None);
    assert!(world.asked().is_empty());
}

#[test]
fn what_happens_is_written_once_and_never_the_names_of_the_models() {
    let mut world = World::new("journal", "local");
    let journal = Journal::new(&world.dir);
    world.session = std::mem::take(&mut world.session).with_journal(journal);
    world.runner.loaded.set(1);
    world.read();
    world.read();
    world.runner.loaded.set(2);
    world.glance();
    let text = fs::read_to_string(world.dir.join(".toktach/events.log")).unwrap();
    let said: Vec<&str> = text
        .lines()
        .map(|line| line.rsplit('\t').next().unwrap())
        .collect();
    let of_demo: Vec<&&str> = said
        .iter()
        .filter(|line| line.starts_with("demo "))
        .collect();
    assert_eq!(of_demo.len(), 2, "{text}");
    assert!(of_demo[0].contains("loaded=1") && of_demo[1].contains("loaded=2"));
    assert!(!text.contains("m0"));
}

#[test]
fn an_ai_the_user_wants_asked_nothing_is_not_asked_and_says_so() {
    let world = World::new("choice", "cloud");
    let file = world.dir.join("demo.json");
    let mut entry: Value = serde_json::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
    entry["routes"] = json!([{"id": "demo-files", "effort": "A", "auth": "none", "consent_required": false,
        "hosts": [], "endpoints": [], "source_level": "L2", "reads": [{
            "answer": {"id": "present", "question": "claude-usage"},
            "limits": [{"id": "short", "used_percent": "/used", "window_minutes": 300, "resets_at": "/reset"}]}]}]);
    fs::write(&file, entry.to_string()).unwrap();
    let kept = world.dir.join("state/accounts.json");
    fs::create_dir_all(kept.parent().unwrap()).unwrap();
    fs::write(&kept, r#"{"not_asked": ["demo"]}"#).unwrap();
    let (home, state) = (world.dir.join("home"), world.dir.join("state/read.json"));
    let links = Links::new(home, PathBuf::from("toktach"));
    let mut session = Session::saved_at(state)
        .with_offers(Offers::new(links))
        .with_journal(Journal::new(&world.dir));
    let period = Period {
        days: 1,
        utc_offset: 0,
        ask: true,
    };
    let egress = world.egress();
    let read = session.read(&world.dir, &Preferences::default(), &period, egress);
    let about = |snapshot: &Value| {
        let one = &snapshot["providers"][0];
        json!([one["problem"], one["link"]["way"], one["link"]["state"]])
    };
    let choose = json!(["choose", "choice", "off"]);
    assert_eq!(about(&read.unwrap()["snapshot"]), choose);
    let text = fs::read_to_string(world.dir.join(".toktach/events.log")).unwrap();
    assert!(!text.contains("ask="), "{text}");
    let mut after = |wish| about(&session.link("demo", wish));
    assert_eq!(
        after(Wish::Connect),
        json!(["no_data", "extension", "waiting"])
    );
    // Who takes the link back is asked again, as the dialog says.
    assert_eq!(after(Wish::Disconnect), json!(["no_data", "choice", "on"]));
    assert_eq!(after(Wish::Stop), choose);
    assert!(fs::read_to_string(&kept).unwrap().contains("demo"));
    assert_eq!(after(Wish::Ask), json!(["no_data", "choice", "on"]));
    assert!(!fs::read_to_string(&kept).unwrap().contains("demo"));
}
