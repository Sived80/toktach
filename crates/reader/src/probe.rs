//! The real probe for this machine: answers yes or no, never returns a value.
//!
//! Environment variables are only checked for existence; a process list is read once and only
//! the names that match the catalog are ever looked at.

use crate::ask::{is_leftover, program_in};
use crate::quiet::quiet;
use monitor_core::detect::Probe;
use std::ffi::OsString;
use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Variables that may appear in a catalog path as `%NAME%`. Anything else is left as it is.
pub const PATH_VARIABLES: [&str; 4] = ["LOCALAPPDATA", "APPDATA", "USERPROFILE", "PROGRAMFILES"];
const PROGRAM_ENDINGS: [&str; 4] = ["", ".exe", ".cmd", ".bat"];
const PORT_TIMEOUT: Duration = Duration::from_millis(300);

/// Lower case, without the `.exe` ending.
fn normalize(name: &str) -> String {
    let lower = name.trim().to_lowercase();
    lower.strip_suffix(".exe").unwrap_or(&lower).to_string()
}

/// The name on one line: the first field of a `tasklist` row, or the last part of a path.
fn name_on_line(line: &str) -> Option<&str> {
    let line = line.trim();
    if line.is_empty() {
        return None;
    }
    match line.strip_prefix('"') {
        Some(quoted) => quoted.split('"').next(),
        None => line.rsplit(['/', '\\']).next(),
    }
}

/// Process names from the output of `tasklist /fo csv /nh` or of `ps -A -o comm=`, in lower
/// case, without folder and without the `.exe` ending.
pub fn parse_process_list(text: &str) -> Vec<String> {
    text.lines()
        .filter_map(name_on_line)
        .map(normalize)
        .collect()
}

/// True when a running process has exactly this name (case and `.exe` ignored).
pub fn process_matches(running: &[String], wanted: &str) -> bool {
    let wanted = normalize(wanted);
    running.contains(&wanted)
}

/// `~/x` and `%VARIABLE%/x` (allowed variables only) turned into a real path.
pub fn expand_path(path: &str, home: &Path, variable: &dyn Fn(&str) -> Option<String>) -> PathBuf {
    if path == "~" {
        return home.to_path_buf();
    }
    if let Some(rest) = path.strip_prefix("~/") {
        return home.join(rest);
    }
    let expanded = path.strip_prefix('%').and_then(|after| {
        let (name, rest) = after.split_once('%')?;
        let value = PATH_VARIABLES.contains(&name).then(|| variable(name))??;
        Some(PathBuf::from(value).join(rest.trim_start_matches(['/', '\\'])))
    });
    expanded.unwrap_or_else(|| PathBuf::from(path))
}

/// True when the program is a file in one of the folders (also with `.exe`, `.cmd`, `.bat`).
pub fn on_path_in(dirs: &[PathBuf], program: &str) -> bool {
    dirs.iter().any(|dir| {
        PROGRAM_ENDINGS
            .iter()
            .any(|ending| dir.join(format!("{program}{ending}")).is_file())
    })
}

/// The names of the running processes, or `None` when the system command could not be run.
fn running_process_names() -> Option<Vec<String>> {
    let output = if cfg!(windows) {
        quiet("tasklist").args(["/fo", "csv", "/nh"]).output()
    } else {
        quiet("ps").args(["-A", "-o", "comm="]).output()
    }
    .ok()?;
    output
        .status
        .success()
        .then(|| parse_process_list(&String::from_utf8_lossy(&output.stdout)))
}

pub fn home_folder() -> PathBuf {
    let home: Option<OsString> =
        std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"));
    home.map(PathBuf::from).unwrap_or_default()
}

pub struct SystemProbe {
    home: PathBuf,
    path_dirs: Vec<PathBuf>,
    processes: Vec<String>,
    process_list_available: bool,
}

/// The folders where the system looks for programs.
pub fn program_folders() -> Vec<PathBuf> {
    std::env::var_os("PATH")
        .map(|paths| std::env::split_paths(&paths).collect())
        .unwrap_or_default()
}

/// The folders inside this one, the last changed first.
pub fn newest_folders(dir: &Path) -> Vec<PathBuf> {
    let entries = std::fs::read_dir(dir).into_iter().flatten().flatten();
    let mut found: Vec<_> = entries
        .filter_map(|entry| Some((entry.metadata().ok()?, entry.path())))
        .filter(|(about, _)| about.is_dir())
        .map(|(about, path)| (about.modified().ok(), path))
        .collect();
    found.sort_by(|a, b| b.cmp(a));
    found.into_iter().map(|(_, path)| path).collect()
}

/// Where the desktop app of Codex keeps its own copy of the program, one folder for each version.
pub fn app_folders() -> Vec<PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
    base.map(|base| newest_folders(&base.join("OpenAI/Codex/bin")))
        .unwrap_or_default()
}

impl SystemProbe {
    /// A probe for this machine: reads the process list once.
    pub fn new() -> Self {
        let processes = running_process_names();
        Self {
            home: home_folder(),
            path_dirs: program_folders(),
            process_list_available: processes.is_some(),
            processes: processes.unwrap_or_default(),
        }
    }

    /// A probe with its inputs given (for tests).
    pub fn with_inputs(home: PathBuf, path_dirs: Vec<PathBuf>, processes: Vec<String>) -> Self {
        Self {
            home,
            path_dirs,
            processes,
            process_list_available: true,
        }
    }

    /// False when the list of processes could not be read: then no process can be reported.
    pub fn process_list_available(&self) -> bool {
        self.process_list_available
    }
}

impl Default for SystemProbe {
    fn default() -> Self {
        Self::new()
    }
}

impl Probe for SystemProbe {
    fn path_exists(&self, path: &str) -> bool {
        expand_path(path, &self.home, &|name| std::env::var(name).ok()).exists()
    }

    fn env_is_set(&self, name: &str) -> bool {
        std::env::var_os(name).is_some_and(|value| !value.is_empty())
    }

    fn on_path(&self, program: &str) -> bool {
        on_path_in(&self.path_dirs, program)
    }

    fn can_start(&self, program: &str) -> bool {
        let script = format!("{program}.cmd");
        let mut scripts = self.path_dirs.iter().map(|dir| dir.join(&script));
        program_in(&self.path_dirs, program).is_some() || !scripts.any(|path| is_leftover(&path))
    }

    fn port_open(&self, port: u16) -> bool {
        let address = SocketAddr::from(([127, 0, 0, 1], port));
        TcpStream::connect_timeout(&address, PORT_TIMEOUT).is_ok()
    }

    fn process_running(&self, name: &str) -> bool {
        process_matches(&self.processes, name)
    }
}
