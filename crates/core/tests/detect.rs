use monitor_core::detect::{
    detect, spec_from_json, DetectError, DetectSpec, Evidence, EvidenceKind, Probe,
};
use serde_json::json;
use std::cell::RefCell;
use std::collections::HashSet;

/// A pretend machine: what exists is listed, and every question asked is recorded.
#[derive(Default)]
struct Fake {
    paths: HashSet<String>,
    env: HashSet<String>,
    programs: HashSet<String>,
    ports: HashSet<u16>,
    processes: HashSet<String>,
    asked: RefCell<Vec<String>>,
}

impl Fake {
    fn note(&self, what: String) {
        self.asked.borrow_mut().push(what);
    }
}

impl Probe for Fake {
    fn path_exists(&self, path: &str) -> bool {
        self.note(format!("path:{path}"));
        self.paths.contains(path)
    }
    fn env_is_set(&self, name: &str) -> bool {
        self.note(format!("env:{name}"));
        self.env.contains(name)
    }
    fn on_path(&self, program: &str) -> bool {
        self.note(format!("exe:{program}"));
        self.programs.contains(program)
    }
    fn port_open(&self, port: u16) -> bool {
        self.note(format!("port:{port}"));
        self.ports.contains(&port)
    }
    fn process_running(&self, name: &str) -> bool {
        self.note(format!("proc:{name}"));
        self.processes.contains(name)
    }
}

fn spec() -> DetectSpec {
    DetectSpec {
        executables: vec!["tool".into()],
        paths: vec!["~/.tool".into()],
        env_names: vec!["TOOL_API_KEY".into()],
        local_ports: vec![9999],
        processes: vec!["tool".into(), "tool helper".into()],
    }
}

fn set(items: &[&str]) -> HashSet<String> {
    items.iter().map(|s| s.to_string()).collect()
}

#[test]
fn nothing_found_means_no_presence() {
    let presence = detect(&spec(), &Fake::default());
    assert!(!presence.any());
    assert!(!presence.installed() && !presence.running() && !presence.configured());
}

#[test]
fn each_kind_of_evidence_is_reported_with_its_label() {
    let fake = Fake {
        paths: set(&["~/.tool"]),
        env: set(&["TOOL_API_KEY"]),
        programs: set(&["tool"]),
        ports: HashSet::from([9999]),
        processes: set(&["tool helper"]),
        ..Fake::default()
    };
    let presence = detect(&spec(), &fake);
    let expected = vec![
        Evidence {
            kind: EvidenceKind::Executable,
            label: "tool".into(),
        },
        Evidence {
            kind: EvidenceKind::Path,
            label: "~/.tool".into(),
        },
        Evidence {
            kind: EvidenceKind::EnvName,
            label: "TOOL_API_KEY".into(),
        },
        Evidence {
            kind: EvidenceKind::Port,
            label: "9999".into(),
        },
        Evidence {
            kind: EvidenceKind::Process,
            label: "tool helper".into(),
        },
    ];
    assert_eq!(presence.evidence, expected);
}

#[test]
fn installed_running_and_configured_are_different_things() {
    let only_process = Fake {
        processes: set(&["tool"]),
        ..Fake::default()
    };
    let p = detect(&spec(), &only_process);
    assert!(p.running() && !p.installed() && !p.configured() && p.any());

    let only_folder = Fake {
        paths: set(&["~/.tool"]),
        ..Fake::default()
    };
    let p = detect(&spec(), &only_folder);
    assert!(p.installed() && !p.running());

    let only_port = Fake {
        ports: HashSet::from([9999]),
        ..Fake::default()
    };
    assert!(detect(&spec(), &only_port).running());

    let only_env = Fake {
        env: set(&["TOOL_API_KEY"]),
        ..Fake::default()
    };
    let p = detect(&spec(), &only_env);
    assert!(p.configured() && !p.installed() && !p.running());
}

#[test]
fn only_the_listed_items_are_ever_asked_about() {
    let fake = Fake::default();
    detect(&spec(), &fake);
    let mut asked = fake.asked.borrow().clone();
    asked.sort();
    let mut expected = vec![
        "exe:tool",
        "path:~/.tool",
        "env:TOOL_API_KEY",
        "port:9999",
        "proc:tool",
        "proc:tool helper",
    ];
    expected.sort();
    assert_eq!(asked, expected);
}

#[test]
fn an_empty_spec_asks_nothing() {
    let fake = Fake::default();
    let presence = detect(&DetectSpec::default(), &fake);
    assert!(fake.asked.borrow().is_empty());
    assert!(!presence.any());
}

#[test]
fn a_spec_is_read_from_the_catalog_detect_object() {
    let value = json!({
        "executables": ["claude"], "paths": ["~/.claude"], "env_names": ["ANTHROPIC_API_KEY"],
        "local_ports": [11434], "processes": ["claude"], "future_key": [1, 2]
    });
    let parsed = spec_from_json(&value).unwrap();
    assert_eq!(parsed.executables, vec!["claude"]);
    assert_eq!(parsed.local_ports, vec![11434]);
    assert_eq!(parsed.processes, vec!["claude"]);
}

#[test]
fn a_bad_detect_object_is_an_error() {
    assert_eq!(spec_from_json(&json!([1])), Err(DetectError::NotAnObject));
    let missing = json!({"executables": [], "paths": [], "env_names": [], "local_ports": []});
    assert_eq!(
        spec_from_json(&missing),
        Err(DetectError::MissingList("processes".into()))
    );
    let bad_port = json!({"executables": [], "paths": [], "env_names": [], "local_ports": [70000], "processes": []});
    assert_eq!(
        spec_from_json(&bad_port),
        Err(DetectError::BadItem("local_ports".into()))
    );
    let bad_text = json!({"executables": [1], "paths": [], "env_names": [], "local_ports": [], "processes": []});
    assert_eq!(
        spec_from_json(&bad_text),
        Err(DetectError::BadItem("executables".into()))
    );
}
