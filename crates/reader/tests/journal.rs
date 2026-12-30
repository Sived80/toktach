//! The journal of what happened, and the report made from it: useful, and with nothing private.

use monitor_reader::journal::{state_of, Fault, Journal, Level};
use monitor_reader::sealed::{new_pair, unseal, PublicKey};
use serde_json::json;
use std::fs;
use std::path::PathBuf;

const NOW: i64 = 1_798_463_520;

struct Home(PathBuf);

impl Home {
    fn new(name: &str) -> Self {
        let root = std::env::temp_dir().join(format!("monitor-journal-{}", std::process::id()));
        let home = root.join(name).join("Zoe.Q");
        let _ = fs::remove_dir_all(&home);
        fs::create_dir_all(&home).unwrap();
        Self(home)
    }

    fn text(&self) -> String {
        fs::read_to_string(self.0.join(".toktach/events.log")).unwrap_or_default()
    }

    /// What is kept of a text, without the time and the level.
    fn kept(&self, text: &str) -> String {
        Journal::new(&self.0).note(NOW, Level::Info, text);
        let all = self.text();
        all.lines()
            .last()
            .unwrap()
            .split('\t')
            .nth(2)
            .unwrap()
            .to_string()
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(self.0.parent().unwrap());
    }
}

#[test]
fn a_state_is_said_once_with_the_time_of_the_user() {
    let home = Home::new("once");
    let mut journal = Journal::new(&home.0);
    journal.set_offset(60);
    let say = |journal: &mut Journal, now, level, state: &str| {
        journal.change(now, "claude", (level, state.to_string()));
    };
    say(&mut journal, NOW, Level::Info, "ready");
    say(&mut journal, NOW + 60, Level::Info, "ready");
    say(&mut journal, NOW + 120, Level::Warning, "problem=refused");
    journal.set_offset(-210);
    say(&mut journal, NOW + 180, Level::Info, "ready");
    let lines = [
        "2026-12-28T14:12:00+01:00\tINFO\tclaude ready\n",
        "2026-12-28T14:14:00+01:00\tWARNING\tclaude problem=refused\n",
        "2026-12-28T09:45:00-03:30\tINFO\tclaude ready\n",
    ];
    assert_eq!(home.text(), lines.concat());
}

#[test]
fn nothing_that_says_who_or_where_is_written() {
    let home = Home::new("mask");
    let path = home.0.join(".claude").display().to_string();
    assert!(home
        .kept(&format!("cannot read {path}"))
        .starts_with("cannot read ~"));
    let upper = path.to_ascii_uppercase().replace('\\', "/");
    assert_eq!(home.kept(&upper), "~/.CLAUDE");
    assert_eq!(home.kept("of zoe.q here"), "of [me] here");
    let long = "a1".repeat(20);
    let words = format!(
        "me@example.invalid 192.0.2.7 192.0.2.7:80 token=abc {long} \"x-api_key\":\"q\" two\nlines"
    );
    let masked = "[email] [address] [address] [secret] [secret] [secret] two lines";
    assert_eq!(home.kept(&words), masked);
    let useful = "claude ask=refused 3200ms 300min=91% 127.0.0.1:11434 antigravity-local-logs five_hour=absent";
    assert_eq!(home.kept(useful), useful);
}

#[test]
fn a_full_file_makes_room_and_the_report_has_all_of_them_in_order() {
    let home = Home::new("full");
    let journal = Journal::new(&home.0);
    journal.note(NOW, Level::Info, "first");
    for index in 1..=4 {
        let file = home.0.join(".toktach/events.log");
        let mut text = fs::read_to_string(&file).unwrap_or_default();
        text.push_str(&"x y\n".repeat(250_000));
        fs::write(&file, text).unwrap();
        journal.note(NOW + index, Level::Info, &format!("turn {index}"));
    }
    let files = fs::read_dir(home.0.join(".toktach")).unwrap().count();
    assert_eq!(files, 4);
    let report = journal.report("1.2").unwrap();
    assert!(report.starts_with("TokTach 1.2, "));
    let turns: Vec<&str> = report
        .lines()
        .filter(|line| line.contains("turn"))
        .collect();
    assert_eq!(turns.len(), 4);
    assert!(turns.is_sorted(), "oldest first");
    assert!(!report.contains("first"), "the oldest file went away");
}

#[test]
fn a_line_changed_by_others_does_not_enter_the_report() {
    let home = Home::new("others");
    let journal = Journal::new(&home.0);
    journal.note(NOW, Level::Info, "claude ready");
    let file = home.0.join(".toktach/events.log");
    let added = home.text() + "written by hand for me@example.invalid\n";
    fs::write(&file, added).unwrap();
    let place = journal.export(&home.0, "1.2", NOW, None).unwrap();
    assert!(place.ends_with("toktach-log-20261228-131200.txt"));
    let report = fs::read_to_string(place).unwrap();
    assert!(
        report.ends_with("\tINFO\tclaude ready\n[line removed]\n"),
        "{report}"
    );
}

#[test]
fn a_report_for_the_developer_is_closed_and_has_the_same_text() {
    let home = Home::new("closed");
    let journal = Journal::new(&home.0);
    journal.note(NOW, Level::Info, "claude ready");
    let (private, public) = new_pair().unwrap();
    let key = PublicKey::from_text(&public);
    let place = journal.export(&home.0, "1.2", NOW, key.as_ref()).unwrap();
    assert!(place.ends_with("toktach-report-20261228-131200.txt"));
    let file = fs::read_to_string(place).unwrap();
    assert!(!file.contains("claude"));
    assert_eq!(unseal(&file, &private), journal.report("1.2").ok());
}

#[test]
fn a_report_that_cannot_be_written_leaves_nothing() {
    let home = Home::new("nowhere");
    let journal = Journal::new(&home.0);
    let taken = home.0.join("taken");
    fs::write(&taken, "a file, not a folder").unwrap();
    let made = journal.export(&taken, "1.2", NOW, None);
    assert_eq!(made, Err(Fault::Write));
    assert_eq!(Fault::Write.name(), "write");
    assert_eq!(Fault::Seal.name(), "seal");
    assert_eq!(fs::read_dir(&home.0).unwrap().count(), 1);
}

#[test]
fn a_report_can_be_made_before_anything_happened() {
    let home = Home::new("empty");
    let report = Journal::new(&home.0).report("1.2").unwrap();
    assert_eq!(report.lines().count(), 3);
}

#[test]
fn of_an_ai_only_numbers_and_names_known_here_are_said() {
    let provider = json!({"id": "x", "state": "ready", "facts": {"plan": "secret"}, "problem": "refused",
        "limits": [{"usedPercent": 44.4, "windowMinutes": 300}], "link": {"state": "waiting", "way": "setting"},
        "context": {"model": "secret"}});
    let said = "ready 300min=44% link=waiting problem=refused".to_string();
    assert_eq!(state_of(&provider), (Level::Warning, said));
    let local = json!({"state": "no_limit", "local": {"loaded": [{"name": "secret"}]}});
    let said = "no_limit loaded=1".to_string();
    assert_eq!(state_of(&local), (Level::Info, said));
}
