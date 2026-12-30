//! `export`: the arguments, and one line of JSON on standard output.

use monitor_cli::args::ArgsError;
use monitor_cli::export::split_period;
use monitor_reader::session::Period;
use serde_json::Value;
use std::fs;
use std::process::Command;

fn split(line: &str) -> Result<(Vec<String>, Period), ArgsError> {
    split_period(
        &line
            .split_whitespace()
            .map(String::from)
            .collect::<Vec<_>>(),
    )
}

#[test]
fn the_period_is_taken_out_of_the_arguments() {
    let (rest, period) = split("--catalog c --days 7 --ask --utc-offset -210 --disable x").unwrap();
    assert_eq!(rest, ["--catalog", "c", "--disable", "x"]);
    assert_eq!(
        (period.days, period.utc_offset, period.ask),
        (7, -210, true)
    );
    assert_eq!(
        split("").unwrap().1,
        Period {
            days: 30,
            utc_offset: 0,
            ask: false,
        }
    );
}

#[test]
fn a_period_that_cannot_be_drawn_is_refused() {
    let bad = |flag: &str| Err(ArgsError::BadValue(flag.into()));
    for line in ["--days 0", "--days 93"] {
        assert_eq!(split(line), bad("--days"));
    }
    for line in ["--utc-offset 841", "--utc-offset -841"] {
        assert_eq!(split(line), bad("--utc-offset"));
    }
    assert_eq!(
        split("--days x"),
        Err(ArgsError::BadNumber("--days".into()))
    );
    assert_eq!(
        split("--days"),
        Err(ArgsError::MissingValue("--days".into()))
    );
}

#[test]
fn the_output_is_one_line_with_the_entries_that_cannot_be_used() {
    let dir = std::env::temp_dir().join(format!("monitor-export-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("broken.json"), "{").unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_monitor-cli"))
        .args(["export", "--catalog"])
        .arg(&dir)
        .output()
        .unwrap();
    fs::remove_dir_all(&dir).unwrap();
    let text = String::from_utf8(output.stdout).unwrap();
    assert_eq!((output.status.code(), text.lines().count()), (Some(0), 1));
    let document: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(document["snapshot"]["version"], 1);
    assert_eq!(document["snapshot"]["providers"], serde_json::json!([]));
    assert_eq!(document["usage"], Value::Null);
    assert_eq!(
        document["problems"],
        serde_json::json!(["broken error=unreadable_entry"])
    );
}
