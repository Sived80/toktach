//! The last resort: a program made to tell its limits by itself, and all of it taken back.

use monitor_core::question::Question;
use monitor_reader::link::{by_hand, told_by_app, way_of, Links, Offers, Way, Wish};
use monitor_reader::session::now_unix;
use serde_json::{json, Value};
use std::fs;
use std::path::PathBuf;

const SETTINGS: &str = ".gemini/antigravity-cli/settings.json";
const PLUGIN: &str = ".claude/skills/toktach-limits";

struct Home {
    root: PathBuf,
    links: Links,
}

impl Home {
    fn new(name: &str) -> Self {
        let root = std::env::temp_dir().join(format!("monitor-link-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let links = Links::new(root.clone(), PathBuf::from("D:/a b/toktach.exe"));
        Self { root, links }
    }

    fn write(&self, path: &str, text: &str) {
        let path = self.root.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn read(&self, path: &str) -> String {
        fs::read_to_string(self.root.join(path)).unwrap()
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

#[test]
fn only_a_program_that_does_not_write_its_limits_has_a_way() {
    assert_eq!(way_of(Question::ClaudeUsage), Some(Way::Extension));
    assert_eq!(way_of(Question::AntigravityUsage), Some(Way::Setting));
    assert_eq!(way_of(Question::CodexLimits), None);
}

#[test]
fn an_extension_is_put_beside_the_others_and_taken_back() {
    let home = Home::new("extension");
    home.write(".claude/skills/mine/SKILL.md", "mine");
    home.write(".toktach/claude-limits.json", "{}");
    home.write(".toktach/claude-app-limits.json", "{}");
    let way = Way::Extension;
    assert!(!home.links.is_linked(way));
    home.links.refresh(way).unwrap();
    assert!(!home.links.is_linked(way), "nothing without the user");
    home.links.connect(way).unwrap();
    // The old numbers are gone: the next ones come from the extension.
    assert!(home.links.is_linked(way) && !home.links.has_told(way, None));
    let module = format!("{PLUGIN}/hooks/register.js");
    let written = home.read(&module);
    home.write(&module, "of another version");
    home.links.refresh(way).unwrap();
    assert_eq!(home.read(&module), written);
    home.write(".toktach/claude-app-limits.json", "{}");
    assert!(home.links.has_told(way, None), "the app is enough");
    home.links.disconnect(way).unwrap();
    assert!(!home.root.join(".toktach/claude-app-limits.json").exists());
    assert!(!home.root.join(PLUGIN).exists());
    assert_eq!(home.read(".claude/skills/mine/SKILL.md"), "mine");
    home.links.disconnect(way).unwrap();
}

#[test]
fn the_settings_of_the_user_come_back_as_they_were() {
    let way = Way::Setting;
    for (index, text) in [
        "{\n  \"z\": {\"statusLine\": [1, \"},{\"]},\n  \"a\": \"\\\"\\\\\"\n}\n",
        "{}",
        "{ \"only\": 1 }",
    ]
    .iter()
    .enumerate()
    {
        let home = Home::new(&format!("settings-{index}"));
        home.write(SETTINGS, text);
        home.links.connect(way).unwrap();
        home.links.connect(way).unwrap();
        assert!(home.links.is_linked(way));
        assert!(home.links.is_free(way));
        let changed: Value = serde_json::from_str(&home.read(SETTINGS)).unwrap();
        let line = &changed["statusLine"];
        assert_eq!(
            line["command"], "\"D:/a b/toktach.exe\" tell antigravity",
            "{text}"
        );
        home.links.disconnect(way).unwrap();
        assert!(!home.links.is_linked(way));
        assert_eq!(home.read(SETTINGS), *text);
    }
}

#[test]
fn an_entry_moved_to_the_end_by_the_program_is_taken_back_too() {
    let home = Home::new("moved");
    home.links.connect(Way::Setting).unwrap();
    let ours: Value = serde_json::from_str(&home.read(SETTINGS)).unwrap();
    let text = format!(
        "{{\n  \"a\": 1,\n  \"statusLine\": {}\n}}\n",
        ours["statusLine"]
    );
    home.write(SETTINGS, &text);
    home.links.disconnect(Way::Setting).unwrap();
    assert_eq!(home.read(SETTINGS), "{\n  \"a\": 1\n}\n");
}

#[test]
fn a_line_of_the_user_and_settings_that_cannot_be_read_are_not_touched() {
    for (index, text) in [
        r#"{"statusLine": {"type": "command", "command": "mine.sh"}}"#,
        "{ broken",
        "[]",
    ]
    .iter()
    .enumerate()
    {
        let home = Home::new(&format!("other-{index}"));
        home.write(SETTINGS, text);
        assert!(!home.links.is_free(Way::Setting));
        assert!(home.links.connect(Way::Setting).is_err());
        assert!(home.links.disconnect(Way::Setting).is_err());
        assert!(!home.links.is_linked(Way::Setting));
        assert_eq!(home.read(SETTINGS), *text);
    }
}

#[test]
fn of_the_state_of_the_program_only_the_limits_are_kept() {
    let home = Home::new("tell");
    let reset = "2026-12-28T13:24:36Z";
    let state = json!({"cwd": "private", "quota": {
        "gemini-5h": {"remaining_fraction": 0.25, "reset_time": reset, "reset_in_seconds": 9},
        "other": {"remaining_amount": 5}}});
    home.links.tell(state.to_string().as_bytes(), 7).unwrap();
    let file = ".toktach/antigravity-limits.json";
    let told = json!({"at": 7_000, "quota": {"gemini-5h": {"remaining_fraction": 0.25, "reset_time": reset}}});
    let read = || serde_json::from_str::<Value>(&home.read(file)).unwrap();
    assert_eq!(read(), told);
    // A state without limits does not take the place of one that had them.
    home.links.tell(&b"{\"quota\": {}}"[..], 9).unwrap();
    assert!(home.links.tell(&b"not json"[..], 9).is_err());
    assert_eq!(read(), told);
}

#[test]
fn an_entry_in_the_settings_is_offered_only_to_who_needs_it_and_never_twice_for_the_same_trouble() {
    let home = Home::new("offers");
    let mut offers = Offers::new(home.links.clone());
    let state = |offers: &Offers, question, need| {
        let link = offers.link_of(question, need, None, true)?;
        link["state"].as_str().map(String::from)
    };
    let said = |name: &str| Some(name.to_string());
    let agy = Question::AntigravityUsage;
    assert_eq!(state(&offers, agy, None), None);
    assert_eq!(state(&offers, agy, Some(1)), said("off"));
    assert_eq!(state(&offers, Question::CodexLimits, Some(9)), None);
    offers.follow(agy, Wish::Later, Some(1));
    assert_eq!(state(&offers, agy, Some(1)), None);
    assert_eq!(state(&offers, agy, Some(2)), said("off"));
    offers.follow(agy, Wish::Connect, Some(2));
    assert_eq!(state(&offers, agy, Some(2)), said("waiting"));
    assert!(offers.leaves_asking(agy, None), "its line is only a remedy");
    home.write(".toktach/antigravity-limits.json", "{}");
    // Linked stays in sight also when all is well: it is how the user takes it back.
    assert_eq!(state(&offers, agy, None), said("on"));
    offers.follow(agy, Wish::Disconnect, None);
    assert_eq!(state(&offers, agy, None), None);
}

#[test]
fn between_the_questions_and_the_extension_the_user_chooses_at_any_time() {
    let home = Home::new("choice");
    let mut offers = Offers::new(home.links.clone());
    let claude = Question::ClaudeUsage;
    let link = |offers: &Offers, asks| offers.link_of(claude, None, None, asks).unwrap();
    assert_eq!(link(&offers, true), json!({"state": "on", "way": "choice"}));
    assert_eq!(
        link(&offers, false),
        json!({"state": "off", "way": "choice"})
    );
    assert!(offers.leaves_asking(claude, None));
    for wish in [Wish::Ask, Wish::Stop] {
        offers.follow(claude, wish, None);
        assert!(!home.root.join(PLUGIN).exists());
    }
    offers.follow(claude, Wish::Connect, None);
    // Linked, it is asked nothing, whatever was chosen before.
    assert!(!offers.leaves_asking(claude, None));
    let waiting = json!({"state": "waiting", "way": "extension"});
    assert_eq!(
        [link(&offers, true), link(&offers, false)],
        [waiting.clone(), waiting]
    );
    offers.follow(claude, Wish::Disconnect, None);
    assert!(offers.leaves_asking(claude, None));
    // A file in the place of the folder: it cannot be put.
    home.write(PLUGIN, "");
    offers.follow(claude, Wish::Connect, None);
    assert_eq!(
        link(&offers, true),
        json!({"state": "failed", "way": "choice"})
    );
}

#[test]
fn a_link_that_cannot_be_made_is_said_and_can_be_tried_again() {
    let home = Home::new("failed");
    let mut offers = Offers::new(home.links.clone());
    let agy = Question::AntigravityUsage;
    let state = |offers: &Offers| Some(offers.link_of(agy, Some(3), None, true)?["state"].clone());
    // The user has a line of their own: nothing is offered.
    home.write(SETTINGS, r#"{"statusLine": {"command": "mine.sh"}}"#);
    assert_eq!(state(&offers), None);
    offers.follow(agy, Wish::Connect, Some(3));
    assert_eq!(state(&offers), Some(json!("failed")));
    home.write(SETTINGS, "{}");
    offers.follow(agy, Wish::Connect, Some(3));
    assert_eq!(state(&offers), Some(json!("waiting")));
}

#[test]
fn a_session_opened_before_the_link_is_told_from_one_that_tells() {
    let home = Home::new("before");
    let offers = Offers::new(home.links.clone());
    home.links.connect(Way::Extension).unwrap();
    home.write(".toktach/claude-limits.json", "{}");
    let now = now_unix();
    let state = |used| {
        offers
            .link_of(Question::ClaudeUsage, None, used, true)
            .unwrap()["state"]
            .clone()
    };
    assert_eq!([state(None), state(Some(now - 60))], ["on", "on"]);
    assert_eq!(state(Some(now + 60)), "on", "the answer is not over yet");
    assert_eq!(state(Some(now + 900)), "waiting");
}

#[test]
fn a_program_that_goes_away_takes_back_its_links_and_only_those() {
    let home = Home::new("leave");
    home.links.leave().unwrap();
    assert!(!home.root.join(SETTINGS).exists(), "nothing was linked");
    let text = "{\n  \"a\": 1\n}\n";
    home.write(SETTINGS, text);
    for way in [Way::Extension, Way::Setting] {
        home.links.connect(way).unwrap();
    }
    home.links.leave().unwrap();
    assert!(!home.root.join(PLUGIN).exists());
    assert_eq!(home.read(SETTINGS), text);
}

#[test]
fn the_line_of_another_copy_or_of_the_user_stays() {
    let home = Home::new("other-copy");
    let other = Links::new(home.root.clone(), PathBuf::from("D:/other/toktach.exe"));
    other.connect(Way::Setting).unwrap();
    let mine = r#"{"statusLine": {"type": "command", "command": "mine.sh"}}"#;
    for text in [home.read(SETTINGS), mine.to_string()] {
        home.write(SETTINGS, &text);
        home.links.connect(Way::Extension).unwrap();
        home.links.leave().unwrap();
        assert_eq!(home.read(SETTINGS), text);
        assert!(!home.root.join(PLUGIN).exists());
    }
}

#[test]
fn who_prefers_to_link_by_hand_is_given_the_line_for_their_folder() {
    let home = Home::new("by-hand");
    let folder = home.root.join("AppData/Local/TokTach/claude-extension");
    assert_eq!(by_hand(&home.root, &folder), None, "nothing is there");
    home.write(
        "AppData/Local/TokTach/claude-extension/.claude-plugin/plugin.json",
        "{}",
    );
    let line =
        r#""env": { "CLAUDE_CODE_PLUGIN_DIRS": "~/AppData/Local/TokTach/claude-extension" }"#;
    assert_eq!(by_hand(&home.root, &folder).as_deref(), Some(line));
    let whole: Value = serde_json::from_str(&format!("{{{line}}}")).unwrap();
    assert!(whole["env"].is_object());
    let elsewhere = home.root.join("other");
    assert_eq!(
        by_hand(&elsewhere, &folder),
        None,
        "a place that can go away"
    );
}

/// Who wrote the line by hand has no folder of ours, but the extension writes all the same.
#[test]
fn while_the_extension_tells_by_itself_nothing_is_asked_however_it_was_linked() {
    let home = Home::new("told-by-hand");
    let offers = Offers::new(home.links.clone());
    let claude = Question::ClaudeUsage;
    let now = now_unix();
    assert!(offers.leaves_asking(claude, Some(now)));
    home.write(".toktach/claude-limits.json", "{}");
    assert!(!offers.leaves_asking(claude, Some(now)));
    // Used again and nothing told: the line was taken away.
    assert!(offers.leaves_asking(claude, Some(now + 3_600)));
    // That of Antigravity is only a remedy, and it is asked all the same.
    home.write(".toktach/antigravity-limits.json", "{}");
    assert!(offers.leaves_asking(Question::AntigravityUsage, Some(now)));
}

#[test]
fn who_has_only_the_app_is_told_where_its_limits_come_from() {
    let link = |state: &str, way: &str| json!({"state": state, "way": way});
    for state in ["on", "off"] {
        assert_eq!(told_by_app(link(state, "choice")), link("on", "app"));
    }
    for other in [link("failed", "choice"), link("waiting", "extension")] {
        assert_eq!(told_by_app(other.clone()), other);
    }
}
