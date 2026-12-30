use monitor_core::detect::Probe;
use monitor_reader::probe::{
    expand_path, newest_folders, on_path_in, parse_process_list, process_matches, SystemProbe,
};
use std::fs;
use std::net::TcpListener;
use std::path::{Path, PathBuf};

fn scratch(name: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("monitor-probe-test-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn strings(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| s.to_string()).collect()
}

#[test]
fn a_windows_process_list_is_read_into_plain_names() {
    let text = "\"System Idle Process\",\"0\",\"Services\",\"0\",\"8 K\"\r\n\"Claude.exe\",\"4812\",\"Console\",\"1\",\"250,000 K\"\r\n\"ollama app.exe\",\"77\",\"Console\",\"1\",\"9 K\"\r\n";
    assert_eq!(
        parse_process_list(text),
        vec!["system idle process", "claude", "ollama app"]
    );
}

#[test]
fn a_unix_process_list_is_read_into_plain_names() {
    let text = "/usr/bin/ollama\nbash\n/Applications/Claude.app/Contents/MacOS/Claude\n\n";
    assert_eq!(parse_process_list(text), vec!["ollama", "bash", "claude"]);
}

#[test]
fn an_empty_process_list_gives_no_names() {
    assert!(parse_process_list("").is_empty());
}

#[test]
fn a_process_matches_by_exact_name_only() {
    let running = strings(&["claude", "claudeusagemonitor", "ollama app"]);
    assert!(process_matches(&running, "claude"));
    assert!(process_matches(&running, "Claude"));
    assert!(process_matches(&running, "claude.exe"));
    assert!(process_matches(&running, "ollama app"));
    assert!(!process_matches(&running, "ollama"));
    assert!(!process_matches(&running, "usage"));
    assert!(!process_matches(&[], "claude"));
}

fn variable(name: &str) -> Option<String> {
    match name {
        "LOCALAPPDATA" => Some("C:/Users/x/AppData/Local".into()),
        "SECRET_TOKEN" => Some("must-never-be-used".into()),
        _ => None,
    }
}

#[test]
fn a_tilde_is_the_home_folder() {
    let home = Path::new("/home/x");
    assert_eq!(
        expand_path("~/.ollama", home, &variable),
        home.join(".ollama")
    );
}

#[test]
fn only_the_allowed_variables_are_expanded() {
    let home = Path::new("/home/x");
    assert_eq!(
        expand_path("%LOCALAPPDATA%/Programs/Ollama", home, &variable),
        PathBuf::from("C:/Users/x/AppData/Local/Programs/Ollama")
    );
    let other = expand_path("%SECRET_TOKEN%/x", home, &variable);
    assert!(!other.to_string_lossy().contains("must-never-be-used"));
}

#[test]
fn a_path_without_markers_is_left_alone() {
    assert_eq!(
        expand_path("/opt/tool", Path::new("/home/x"), &variable),
        PathBuf::from("/opt/tool")
    );
}

#[test]
fn a_program_is_found_in_the_listed_folders() {
    let dir = scratch("path");
    fs::write(dir.join("tool.exe"), b"").unwrap();
    fs::write(dir.join("plain"), b"").unwrap();
    let dirs = vec![scratch("empty"), dir];
    assert!(on_path_in(&dirs, "tool"));
    assert!(on_path_in(&dirs, "plain"));
    assert!(!on_path_in(&dirs, "missing"));
    assert!(!on_path_in(&[], "tool"));
}

#[test]
fn the_system_probe_answers_from_its_inputs() {
    let home = scratch("home");
    fs::create_dir_all(home.join(".claude")).unwrap();
    let probe = SystemProbe::with_inputs(home, vec![], strings(&["claude", "ollama app"]));
    assert!(probe.path_exists("~/.claude"));
    assert!(!probe.path_exists("~/.nothing"));
    assert!(probe.process_running("claude"));
    assert!(!probe.process_running("gemini"));
    assert!(!probe.on_path("definitely-not-a-program"));
}

#[test]
fn a_variable_counts_as_set_only_when_it_exists_and_is_not_empty() {
    let probe = SystemProbe::with_inputs(PathBuf::new(), vec![], vec![]);
    assert!(probe.env_is_set("PATH"));
    assert!(!probe.env_is_set("MONITOR_TEST_SURELY_NOT_SET_12345"));
}

#[test]
fn a_local_port_is_open_only_while_something_listens() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let probe = SystemProbe::with_inputs(PathBuf::new(), vec![], vec![]);
    assert!(probe.port_open(port));
    drop(listener);
    assert!(!probe.port_open(port));
}

#[test]
fn the_folder_changed_last_comes_first_and_files_are_not_folders() {
    let dir = scratch("newest");
    for name in ["old", "new"] {
        fs::create_dir_all(dir.join(name)).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(30));
    }
    fs::write(dir.join("file"), "").unwrap();
    assert_eq!(newest_folders(&dir), vec![dir.join("new"), dir.join("old")]);
    assert!(newest_folders(&dir.join("none")).is_empty());
    fs::remove_dir_all(&dir).unwrap();
}
