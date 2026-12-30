//! What `scan`, `plan` and `status` say about the same catalog file.

use monitor_cli::planning::{parse_plan_args, plan_lines};
use monitor_cli::scan::scan;
use monitor_cli::status::status;
use monitor_core::egress::{Egress, Limits, Request, Response, Transport, TransportError};
use monitor_core::fetch::route_policy;
use monitor_reader::files::DEFAULT_LIMITS;
use monitor_reader::locallog::LogAccess;
use monitor_reader::logcache::LogCache;
use monitor_reader::probe::SystemProbe;
use std::fs;
use std::path::{Path, PathBuf};

/// No test here has a route to read, so nothing may be sent.
struct NoNetwork;

impl Transport for NoNetwork {
    fn send(&self, _request: &Request, _limits: &Limits) -> Result<Response, TransportError> {
        panic!("nothing may be sent");
    }
}

fn catalog_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("monitor-loading-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

/// The lines of scan, plan and status. The program `x` is running and nothing else is found.
fn three_commands(dir: &Path) -> [Vec<String>; 3] {
    let probe = SystemProbe::with_inputs(dir.join("no-home"), vec![], vec!["x".into()]);
    let args = parse_plan_args(&["--catalog".into(), "unused".into()]).unwrap();
    let send = |route: &_| Egress::new(NoNetwork, route_policy(route, "monitor-test/1"));
    let logs = LogAccess {
        home: dir.join("no-home"),
        now_unix: 0,
        limits: DEFAULT_LIMITS,
        days: Vec::new(),
        answers: Default::default(),
    };
    [
        scan(dir, &probe).unwrap(),
        plan_lines(dir, &probe, &args).unwrap(),
        status(dir, &probe, &args, &logs, &mut LogCache::default(), send).unwrap(),
    ]
}

const DETECT: &str =
    r#"{"executables":[],"paths":[],"env_names":[],"local_ports":[],"processes":["x"]}"#;
const SCANNED: &str = "ai installed=false running=true configured=false evidence=process:x";

/// The file is always `file.json` and the id, when there is one, is `ai`.
fn entry(rest: &str) -> String {
    format!(r#"{{"id":"ai","detect":{DETECT}{rest}}}"#)
}

#[test]
fn a_file_that_cannot_be_used_gets_the_same_line_from_every_command() {
    let too_large = format!("{}{}", entry(r#","routes":[]"#), " ".repeat(256 * 1024));
    let cases = [
        ("{ not json", "file error=unreadable_entry"),
        ("", "file error=unreadable_entry"),
        ("[]", "file error=unreadable_entry"),
        (r#"{"id":"ai","routes":[]}"#, "file error=unreadable_entry"),
        (
            r#"{"id":"ai","detect":5,"routes":[]}"#,
            "file error=unreadable_entry",
        ),
        (too_large.as_str(), "file error=entry_too_large"),
    ];
    let dir = catalog_dir("same");
    let no_id = format!(r#"{{"detect":{DETECT},"routes":[]}}"#);
    let number_id = format!(r#"{{"id":7,"detect":{DETECT},"routes":[]}}"#);
    let ids = [&no_id, &number_id].map(|text| (text.as_str(), "file error=unreadable_entry"));
    for (text, line) in cases.into_iter().chain(ids) {
        fs::write(dir.join("file.json"), text).unwrap();
        for lines in three_commands(&dir) {
            assert_eq!(lines, vec![line], "{:.60}", text);
        }
    }
    fs::write(dir.join("file.json"), [0xff, 0xfe, 0x00]).unwrap();
    for lines in three_commands(&dir) {
        assert_eq!(lines, vec!["file error=unreadable_entry"]);
    }
}

#[test]
fn an_entry_with_unusable_routes_is_still_described_by_scan_with_the_same_reason() {
    let dir = catalog_dir("routes");
    for (rest, name, reason) in [
        ("", "file", "unreadable_entry"),
        (r#","routes":5"#, "file", "unreadable_entry"),
        (r#","routes":[5]"#, "ai", "bad_route"),
        (r#","routes":[{"id":"r"}]"#, "ai", "bad_route"),
    ] {
        let line = format!("{name} error={reason}");
        fs::write(dir.join("file.json"), entry(rest)).unwrap();
        let [scanned, planned, read] = three_commands(&dir);
        assert_eq!(scanned, vec![format!("{SCANNED} error={reason}")], "{rest}");
        assert_eq!(planned, vec![line.clone()], "{rest}");
        assert_eq!(read, vec![line], "{rest}");
    }
    fs::write(dir.join("file.json"), entry(r#","routes":[]"#)).unwrap();
    assert_eq!(three_commands(&dir)[0], vec![SCANNED]);
}

#[test]
fn every_command_takes_the_same_files_in_the_same_order() {
    let dir = catalog_dir("order");
    for name in ["b.json", "a.json", "_template.json", "notes.txt", "C.JSON"] {
        fs::write(dir.join(name), "{ not json").unwrap();
    }
    fs::create_dir(dir.join("folder.json")).unwrap();
    for lines in three_commands(&dir) {
        assert_eq!(
            lines,
            vec!["a error=unreadable_entry", "b error=unreadable_entry"]
        );
    }
}
