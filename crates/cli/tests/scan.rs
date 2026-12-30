use monitor_cli::args::ArgsError;
use monitor_cli::scan::{parse_scan_args, scan};
use monitor_core::detect::Probe;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Default)]
struct Fake {
    paths: HashSet<&'static str>,
    env: HashSet<&'static str>,
    ports: HashSet<u16>,
    processes: HashSet<&'static str>,
}

impl Probe for Fake {
    fn path_exists(&self, path: &str) -> bool {
        self.paths.contains(path)
    }
    fn env_is_set(&self, name: &str) -> bool {
        self.env.contains(name)
    }
    fn on_path(&self, _program: &str) -> bool {
        false
    }
    fn port_open(&self, port: u16) -> bool {
        self.ports.contains(&port)
    }
    fn process_running(&self, name: &str) -> bool {
        self.processes.contains(name)
    }
}

fn catalog_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("monitor-scan-test-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn entry(id: &str, paths: &str, env: &str, ports: &str, processes: &str) -> String {
    format!(
        "{{\"id\": \"{id}\", \"detect\": {{\"executables\": [], \"paths\": [{paths}], \"env_names\": [{env}], \"local_ports\": [{ports}], \"processes\": [{processes}]}}, \"routes\": []}}"
    )
}

fn write(dir: &Path, name: &str, text: &str) {
    fs::write(dir.join(name), text).unwrap();
}

#[test]
fn every_entry_gets_one_line_with_what_was_found() {
    let dir = catalog_dir("lines");
    write(
        &dir,
        "claude.json",
        &entry("claude", "\"~/.claude\"", "", "", "\"claude\""),
    );
    write(
        &dir,
        "ollama.json",
        &entry("ollama", "\"~/.ollama\"", "", "11434", "\"ollama\""),
    );
    let fake = Fake {
        paths: HashSet::from(["~/.ollama"]),
        ports: HashSet::from([11434]),
        processes: HashSet::from(["claude", "ollama"]),
        ..Fake::default()
    };
    assert_eq!(
        scan(&dir, &fake).unwrap(),
        vec![
            "claude installed=false running=true configured=false evidence=process:claude",
            "ollama installed=true running=true configured=false evidence=path:~/.ollama,port:11434,process:ollama",
        ]
    );
}

#[test]
fn nothing_found_is_said_plainly() {
    let dir = catalog_dir("none");
    write(
        &dir,
        "groq.json",
        &entry("groq", "", "\"GROQ_API_KEY\"", "", ""),
    );
    assert_eq!(
        scan(&dir, &Fake::default()).unwrap(),
        vec!["groq installed=false running=false configured=false evidence=none"]
    );
}

#[test]
fn a_variable_is_reported_by_name_only() {
    let dir = catalog_dir("env");
    write(
        &dir,
        "groq.json",
        &entry("groq", "", "\"GROQ_API_KEY\"", "", ""),
    );
    let fake = Fake {
        env: HashSet::from(["GROQ_API_KEY"]),
        ..Fake::default()
    };
    assert_eq!(
        scan(&dir, &fake).unwrap(),
        vec!["groq installed=false running=false configured=true evidence=env:GROQ_API_KEY"]
    );
}

#[test]
fn the_template_is_skipped_and_a_broken_entry_does_not_stop_the_others() {
    let dir = catalog_dir("broken");
    write(&dir, "_template.json", &entry("my-ai", "", "", "", ""));
    write(&dir, "broken.json", "{ not json");
    write(&dir, "wrongshape.json", "{\"id\": \"x\", \"detect\": 5}");
    write(&dir, "ok.json", &entry("ok", "", "", "", ""));
    write(&dir, "notes.txt", "ignored");
    let lines = scan(&dir, &Fake::default()).unwrap();
    assert_eq!(
        lines,
        vec![
            "broken error=unreadable_entry",
            "ok installed=false running=false configured=false evidence=none",
            "wrongshape error=unreadable_entry",
        ]
    );
}

#[test]
fn a_missing_catalog_folder_is_an_error() {
    assert!(scan(&catalog_dir("gone").join("nope"), &Fake::default()).is_err());
}

#[test]
fn the_scan_arguments_name_the_catalog_folder() {
    let args = |items: &[&str]| items.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    assert_eq!(
        parse_scan_args(&args(&["--catalog", "catalog"])).unwrap(),
        "catalog"
    );
    assert_eq!(
        parse_scan_args(&args(&[])),
        Err(ArgsError::MissingFlag("--catalog".into()))
    );
    assert_eq!(
        parse_scan_args(&args(&["--catalog"])),
        Err(ArgsError::MissingValue("--catalog".into()))
    );
    assert_eq!(
        parse_scan_args(&args(&["--shell", "x"])),
        Err(ArgsError::UnknownFlag("--shell".into()))
    );
}

#[test]
fn an_entry_over_the_size_limit_is_refused_by_name() {
    let dir = std::env::temp_dir().join(format!("monitor-scan-large-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("big.json"), " ".repeat(256 * 1024 + 1)).unwrap();
    let probe = monitor_reader::probe::SystemProbe::with_inputs(dir.clone(), vec![], vec![]);
    assert_eq!(
        scan(&dir, &probe).unwrap(),
        vec!["big error=entry_too_large"]
    );
}
