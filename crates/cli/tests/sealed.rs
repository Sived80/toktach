//! The keys of the reports and how one is read.

use monitor_cli::args::{ArgsError, RunError};
use monitor_cli::sealed::{make_key, open_report};
use monitor_reader::sealed::{seal, PublicKey};
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let name = format!("monitor-sealed-{}-{name}", std::process::id());
        let folder = std::env::temp_dir().join(name);
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap();
        Self(folder)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn run(
    command: fn(&[String]) -> Result<Vec<String>, RunError>,
    pairs: &[(&str, &Path)],
) -> Result<Vec<String>, RunError> {
    let args = pairs.iter();
    let args = args.flat_map(|(flag, file)| [flag.to_string(), file.display().to_string()]);
    command(&args.collect::<Vec<_>>())
}

#[test]
fn a_report_is_read_with_the_key_that_was_made() {
    let folder = Folder::new("read");
    let [key, other, file] = ["key", "other", "report.txt"].map(|name| folder.0.join(name));
    let public = run(make_key, &[("--to", &key)]).unwrap();
    run(make_key, &[("--to", &other)]).unwrap();
    assert_eq!(public.len(), 1);
    assert!(!fs::read_to_string(&key).unwrap().contains(&public[0]));
    let public = PublicKey::from_text(&public[0]).unwrap();
    fs::write(&file, seal("one\ttwo\n\u{1b}[2Jthree\n", &public).unwrap()).unwrap();
    let lines = run(open_report, &[("--key", &key), ("--file", &file)]).unwrap();
    assert_eq!(lines, ["one\ttwo", "[2Jthree"], "no order for the terminal");
    let refused = run(open_report, &[("--key", &other), ("--file", &file)]);
    assert!(matches!(refused, Err(RunError::Io(ErrorKind::InvalidData))));
}

#[test]
fn a_key_is_never_written_over_nor_put_in_a_repository() {
    let folder = Folder::new("kept");
    let key = folder.0.join("key");
    fs::write(&key, "old").unwrap();
    let refused = run(make_key, &[("--to", &key)]);
    assert!(matches!(
        refused,
        Err(RunError::Io(ErrorKind::AlreadyExists))
    ));
    assert_eq!(fs::read_to_string(&key).unwrap(), "old");
    fs::create_dir_all(folder.0.join(".git")).unwrap();
    fs::create_dir_all(folder.0.join("deep")).unwrap();
    let inside = folder.0.join("deep/key");
    let refused = run(make_key, &[("--to", &inside)]);
    assert!(matches!(
        refused,
        Err(RunError::Args(ArgsError::BadValue(_)))
    ));
    assert!(!inside.exists());
}

#[test]
fn what_is_missing_or_unknown_is_said() {
    let missing = open_report(&["--key".into(), "x".into()]);
    assert!(
        matches!(missing, Err(RunError::Args(ArgsError::MissingFlag(flag))) if flag == "--file")
    );
    let unknown = make_key(&["--key".into(), "x".into()]);
    assert!(matches!(
        unknown,
        Err(RunError::Args(ArgsError::UnknownFlag(_)))
    ));
}
