//! Reading a log again only reads what was added, and gives what a full reading would give.

use monitor_cli::planning::parse_plan_args;
use monitor_cli::status::status;
use monitor_core::egress::{Egress, Limits, Request, Response, Transport, TransportError};
use monitor_core::fetch::route_policy;
use monitor_reader::files::{ReadLimits, DEFAULT_LIMITS};
use monitor_reader::locallog::LogAccess;
use monitor_reader::logcache::LogCache;
use monitor_reader::probe::SystemProbe;
use monitor_reader::saved::{load, save, Saved};
use serde_json::{json, Value};
use std::fs::{self, File};
use std::io::Write;
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

struct NoNetwork;

impl Transport for NoNetwork {
    fn send(&self, _request: &Request, _limits: &Limits) -> Result<Response, TransportError> {
        panic!("nothing may be sent");
    }
}

struct World {
    root: PathBuf,
    now: i64,
    limits: ReadLimits,
    cache: LogCache,
}

impl World {
    fn new(name: &str) -> Self {
        let root = std::env::temp_dir().join(format!("monitor-inc-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("catalog")).unwrap();
        fs::create_dir_all(root.join("home/.demo")).unwrap();
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
        let world = Self {
            root,
            now: now.as_secs() as i64,
            limits: DEFAULT_LIMITS,
            cache: LogCache::default(),
        };
        world.catalog("/u/in");
        world
    }

    fn catalog(&self, input: &str) {
        let read = json!({
            "jsonl": {"id": "usage", "dir": "~/.demo", "file": "*.jsonl", "time": "/at",
                "identity": ["/id"], "identity_scope": "all"},
            "sums": {"windows": [600, 604800], "fields": [{"name": "input", "json": input}]},
            "limits": [{"id": "main", "used_percent": "/used", "window_minutes": "/minutes", "resets_at": "/reset"}]
        });
        let entry = json!({"id": "demo",
            "detect": {"executables": [], "paths": ["~/.demo"], "env_names": [], "local_ports": [], "processes": []},
            "routes": [{"id": "demo-logs", "effort": "A", "auth": "none", "consent_required": false,
                "hosts": [], "endpoints": [], "reads": [read], "source_level": "L2"}]});
        fs::write(self.root.join("catalog/demo.json"), entry.to_string()).unwrap();
    }

    fn path(&self, name: &str) -> PathBuf {
        self.root.join("home/.demo").join(name)
    }

    fn write(&self, name: &str, text: &str) {
        fs::write(self.path(name), text).unwrap();
    }

    fn append(&self, name: &str, text: &str) {
        let mut file = File::options().append(true).open(self.path(name)).unwrap();
        file.write_all(text.as_bytes()).unwrap();
    }

    fn row(&self, age: i64, id: &str, input: u64) -> String {
        format!(
            "{}\n",
            json!({"at": self.now - age, "id": id, "u": {"in": input}})
        )
    }

    fn limit(&self, age: i64, used: u64) -> String {
        let row =
            json!({"at": self.now - age, "used": used, "minutes": 300, "reset": self.now + 5_000});
        format!("{row}\n")
    }

    fn lines(&self, cache: &mut LogCache) -> Vec<String> {
        let home = self.root.join("home");
        let probe = SystemProbe::with_inputs(home.clone(), vec![], vec![]);
        let args = parse_plan_args(&["--catalog".into(), "unused".into()]).unwrap();
        let access = LogAccess {
            home,
            now_unix: self.now,
            limits: self.limits.clone(),
            days: Vec::new(),
            answers: Default::default(),
        };
        let send = |route: &_| Egress::new(NoNetwork, route_policy(route, "monitor-test/1"));
        status(
            &self.root.join("catalog"),
            &probe,
            &args,
            &access,
            cache,
            send,
        )
        .unwrap()
    }

    /// The lines with the cache, which must be the ones of a full reading, and the bytes read.
    fn check(&mut self) -> (Vec<String>, u64) {
        let mut cache = std::mem::take(&mut self.cache);
        let before = cache.bytes_read;
        let again = self.lines(&mut cache);
        assert_eq!(again, self.lines(&mut LogCache::default()));
        let read = cache.bytes_read - before;
        self.cache = cache;
        (again, read)
    }

    fn input(&mut self) -> (String, u64) {
        let (lines, read) = self.check();
        let line = lines.iter().find(|line| line.contains("input_604800s"));
        let value = line.unwrap().rsplit_once('=').unwrap().1;
        (value.replace(" estimated", ""), read)
    }
}

#[test]
fn only_what_was_added_is_read() {
    let mut world = World::new("added");
    let (first, second) = (world.row(60, "a", 10), world.row(50, "b", 5));
    world.write("one.jsonl", &first);
    world.write("two.jsonl", &world.row(40, "a", 10));
    let all = (first.len() + world.row(40, "a", 10).len()) as u64;
    assert_eq!(world.input(), ("10".into(), all));
    assert_eq!(world.input(), ("10".into(), 0));
    world.append("one.jsonl", &second);
    assert_eq!(world.input(), ("15".into(), second.len() as u64));
}

#[test]
fn a_line_still_being_written_is_read_again_until_it_ends() {
    let mut world = World::new("half");
    let line = world.row(60, "a", 10);
    let (start, end) = line.split_at(20);
    world.write("one.jsonl", start);
    let (lines, _) = world.check();
    assert!(lines.last().unwrap().ends_with("notes=rows_unreadable:1"));
    world.append("one.jsonl", end.trim_end());
    assert_eq!(world.input(), ("10".into(), line.len() as u64 - 1));
    // Complete but without its line end: it counts, and it is not yet kept.
    world.append("one.jsonl", "\n");
    assert_eq!(world.input(), ("10".into(), line.len() as u64));
    assert_eq!(world.input(), ("10".into(), 0));
}

#[test]
fn a_shorter_or_different_file_is_read_from_the_start() {
    let mut world = World::new("changed");
    let long = [world.row(60, "a", 10), world.row(50, "b", 20)].concat();
    world.write("one.jsonl", &long);
    assert_eq!(world.input().0, "30");
    world.write("one.jsonl", &world.row(60, "a", 10));
    assert_eq!(world.input().0, "10");
    // As long as before, and longer than before, with another content.
    world.write("one.jsonl", &world.row(60, "a", 40));
    assert_eq!(world.input().0, "40");
    world.write("one.jsonl", &[world.row(60, "x", 1), long].concat());
    assert_eq!(world.input().0, "31");
    fs::remove_file(world.path("one.jsonl")).unwrap();
    let (lines, _) = world.check();
    assert!(
        lines.iter().all(|line| line.ends_with("=absent")),
        "{lines:?}"
    );
}

#[test]
fn time_alone_moves_the_windows_the_limits_and_the_future_rows() {
    let mut world = World::new("time");
    let text = [
        world.row(550, "a", 10),
        world.limit(30, 42),
        world.row(-100, "late", 7),
    ];
    world.write("one.jsonl", &text[..2].concat());
    world.write("two.jsonl", &text[2]);
    let start = world.now;
    for seconds in [0, 60, 100, 200, 5_000, 604_300, 40, 0] {
        world.now = start + seconds;
        world.check();
    }
}

#[test]
fn the_newest_limit_survives_what_is_added_after_it() {
    let mut world = World::new("limit");
    world.write("one.jsonl", &world.limit(100, 42));
    world.write("two.jsonl", &world.limit(200, 10));
    assert!(world.check().0.iter().any(|line| line.contains("main=42%")));
    world.append("one.jsonl", &world.row(50, "a", 1));
    world.append("two.jsonl", &world.limit(90, 43));
    assert!(world.check().0.iter().any(|line| line.contains("main=43%")));
    // The unfinished line counts for the limits too.
    world.append("two.jsonl", world.limit(80, 44).trim_end());
    assert!(world.check().0.iter().any(|line| line.contains("main=44%")));
    world.append("two.jsonl", "\n");
    assert!(world.check().0.iter().any(|line| line.contains("main=44%")));
}

#[test]
fn a_changed_declaration_forgets_what_was_read() {
    let mut world = World::new("declaration");
    let row: Value = json!({"at": world.now - 5, "id": "a", "u": {"in": 3, "other": 8}});
    world.write("one.jsonl", &format!("{row}\n"));
    assert_eq!(world.input().0, "3");
    world.catalog("/u/other");
    assert_eq!(world.input().0, "8");
}

#[test]
fn files_that_do_not_fit_in_memory_are_read_every_time() {
    let mut world = World::new("room");
    world.cache = LogCache::with_max_rows(1);
    let row = world.row(60, "a", 10);
    world.write("one.jsonl", &[row.clone(), world.row(50, "b", 5)].concat());
    let (value, read) = world.input();
    assert_eq!(world.input(), (value, read));
    world.write("one.jsonl", &row);
    world.input();
    assert_eq!(world.input(), ("10".into(), 0));
}

#[test]
fn copies_keep_their_rules_when_the_order_of_the_files_changes() {
    let mut world = World::new("order");
    world.write("one.jsonl", &world.row(60, "a", 10));
    world.write("two.jsonl", &world.row(60, "a", 99));
    for (name, days) in [("one.jsonl", 1), ("two.jsonl", 2), ("one.jsonl", 3)] {
        let file = File::options().write(true).open(world.path(name)).unwrap();
        file.set_modified(SystemTime::now() - Duration::from_secs(days * 86_400))
            .unwrap();
        world.check();
    }
}

impl World {
    fn saved(&self) -> PathBuf {
        self.root.join("saved/read.json")
    }

    /// The program ends and starts again, with at most this many rows in the file.
    fn restart(&mut self, max_rows: usize) {
        save(&self.saved(), &self.cache, max_rows).unwrap();
        self.cache = load(&self.saved(), self.now);
    }

    fn change_saved(&self, at: &str, to: Value) {
        let mut saved: Value = serde_json::from_slice(&fs::read(self.saved()).unwrap()).unwrap();
        *saved.pointer_mut(at).unwrap() = to;
        fs::write(self.saved(), saved.to_string()).unwrap();
    }
}

#[test]
fn after_a_restart_only_what_was_added_is_read() {
    let mut world = World::new("restart");
    world.write("a.jsonl", &(world.row(50, "one", 5) + &world.limit(40, 30)));
    world.write("b.jsonl", &world.row(45, "two", 7));
    assert_eq!(world.input().0, "12");
    world.restart(100);
    assert_eq!(world.input(), ("12".into(), 0));
    // The identities are still known: a copy of a row in another file is not counted again.
    let copy = world.row(30, "one", 5);
    let added = copy.clone() + &world.row(20, "three", 1);
    world.append("b.jsonl", &added);
    world.restart(100);
    assert_eq!(world.input(), ("13".into(), added.len() as u64));
}

#[test]
fn the_file_holds_no_text_no_path_and_no_identity() {
    let mut world = World::new("private");
    let secret = json!({"at": world.now - 9, "id": "identity-of-a-row", "u": {"in": 3}, "said": "words of the user"});
    world.write("name-of-a-project.jsonl", &format!("{secret}\n"));
    world.check();
    world.restart(100);
    let saved = fs::read_to_string(world.saved()).unwrap();
    for hidden in ["identity-of", "words", "name-of", ".demo", "monitor-inc"] {
        assert!(!saved.contains(hidden), "{hidden}");
    }
    assert_eq!(world.input(), ("3".into(), 0));
}

#[test]
fn a_file_that_cannot_be_trusted_is_not_used() {
    let mut world = World::new("untrusted");
    let row = world.row(50, "one", 5);
    world.write("a.jsonl", &row);
    let all = row.len() as u64;
    world.check();
    let day = 86_400;
    for (at, to) in [
        ("/format", json!(0)),
        ("/version", json!("0")),
        ("/mark", json!("0".repeat(32))),
        ("/at", json!(world.now - 31 * day)),
        ("/at", json!(world.now + 5)),
        ("/logs/0/declared", json!("0".repeat(32))),
        ("/logs/0/columns", json!(2)),
        ("/logs/0/files/0/head", json!("0".repeat(32))),
        ("/logs/0/files/0/content", Value::Null),
    ] {
        world.restart(100);
        assert_eq!(world.input(), ("5".into(), 0));
        world.change_saved(at, to);
        world.cache = load(&world.saved(), world.now);
        assert_eq!(world.input(), ("5".into(), all), "{at}");
    }
    fs::write(world.saved(), "{\"cut").unwrap();
    world.cache = load(&world.saved(), world.now);
    assert_eq!(world.input(), ("5".into(), all));
}

#[test]
fn the_newest_files_are_kept_when_there_is_no_room_for_all() {
    let mut world = World::new("room-saved");
    let old = world.row(90, "one", 5) + &world.row(80, "two", 5);
    world.write("old.jsonl", &old);
    world.write("new.jsonl", &world.row(10, "three", 1));
    world.check();
    world.restart(2);
    assert_eq!(world.input(), ("11".into(), old.len() as u64));
}

#[test]
fn the_file_is_written_now_and_then_and_only_when_something_was_read() {
    let mut world = World::new("pace");
    world.write("a.jsonl", &world.row(50, "one", 5));
    world.check();
    let mut saved = Saved::at(world.saved());
    let start = Instant::now();
    let after = |seconds| start + Duration::from_secs(seconds);
    let mut writes = |world: &World, now| {
        let _ = fs::remove_file(world.saved());
        saved.follow(&world.cache, now).unwrap();
        world.saved().exists()
    };
    assert!(writes(&world, after(0)));
    assert!(!writes(&world, after(700)));
    world.append("a.jsonl", &world.row(20, "two", 5));
    world.check();
    assert!(!writes(&world, after(599)));
    assert!(writes(&world, after(701)));
}
