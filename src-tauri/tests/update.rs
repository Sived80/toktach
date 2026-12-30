//! What the program accepts as an update, and what it tells of it.

use serde_json::{json, Value};
use std::fs;
use toktach::update::{notes, remove_left, rules, Fault, Progress, Rules, Stage, MOST_BYTES};

const KEY: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IDhDMzE5OEZGRkE0OTYwQUYKUldTdllFbjYvNWd4akptbVV6czY3TlhCVG1vdElMTkI0djV4SmR6ajk0b0N4Qi9vZm9BYnVvV3kK";

fn with(change: impl Fn(&mut Value)) -> Option<Rules> {
    let mut plugins = json!({ "updater": {
        "pubkey": KEY,
        "address": "https://example.invalid/latest.json",
        "hosts": ["example.invalid"],
    } });
    change(&mut plugins["updater"]);
    rules(&plugins)
}

/// The project carries the key of its versions and no address: who builds it has no updates.
#[test]
fn the_settings_of_the_project_have_a_key_and_no_updates() {
    let settings: Value = serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
    let ours = settings["plugins"]["updater"]["pubkey"].as_str().unwrap();
    assert!(toktach::release::key(ours).is_some());
    assert!(rules(&settings["plugins"]).is_none());
}

/// Tauri puts the second file over the first, entry by entry.
#[test]
fn a_public_version_looks_for_updates_only_in_its_place() {
    let read = |text| serde_json::from_str::<Value>(text).unwrap();
    let mut settings = read(include_str!("../tauri.conf.json"));
    let public = read(include_str!("../public.conf.json"));
    assert_eq!(public["bundle"], json!({ "createUpdaterArtifacts": true }));
    let updater = public["plugins"]["updater"].as_object().unwrap();
    assert!(!updater.contains_key("pubkey"), "the key is written once");
    for (name, value) in updater {
        settings["plugins"]["updater"][name] = value.clone();
    }
    let rules = rules(&settings["plugins"]).unwrap();
    let place = "https://github.com/Sived80/toktach/releases/";
    assert!(rules.address.starts_with(place));
    assert!(rules.hosts.contains(&"github.com".to_owned()));
    let known = |host: &String| host == "github.com" || host.ends_with(".githubusercontent.com");
    assert!(rules.hosts.iter().all(known));
}

#[test]
fn a_build_has_updates_only_with_key_address_and_hosts() {
    assert!(rules(&json!({})).is_none());
    let whole = with(|_| {}).unwrap();
    assert_eq!(whole.address, "https://example.invalid/latest.json");
    assert_eq!(whole.hosts, ["example.invalid"]);
    for name in ["pubkey", "address", "hosts"] {
        for bad in [json!(null), json!(""), json!([]), json!([1]), json!("key")] {
            assert!(
                with(|updater| updater[name] = bad.clone()).is_none(),
                "{name} {bad}"
            );
        }
    }
}

#[test]
fn an_option_not_known_turns_the_updates_off() {
    for name in [
        "allowDowngrades",
        "dangerousAcceptInvalidCerts",
        "endpoints",
    ] {
        assert!(
            with(|updater| updater[name] = json!(true)).is_none(),
            "{name}"
        );
    }
}

#[test]
fn only_this_machine_may_answer_without_encryption() {
    let from = |address: &str| with(|updater| updater["address"] = json!(address)).is_some();
    assert!(from("http://127.0.0.1:8080/latest.json"));
    for address in [
        "http://example.invalid/latest.json",
        "http://127.0.0.1.example.invalid/latest.json",
        "http://127.0.0.1@example.invalid/latest.json",
        "http://127.0.0.1:80@example.invalid/latest.json",
        "ftp://127.0.0.1:80/latest.json",
    ] {
        assert!(!from(address), "{address}");
    }
}

#[test]
fn the_news_are_few_short_lines_of_text() {
    assert_eq!(notes("- One\r\n\n * Two \n"), ["One", "Two"]);
    assert_eq!(notes("a\u{1b}[31mb\u{202e}c"), ["a[31mbc"]);
    let long = notes(&format!("{}\n", "è".repeat(500)).repeat(50));
    assert_eq!((long.len(), long[0].chars().count()), (6, 120));
}

#[test]
fn a_version_is_offered_downloaded_and_installed() {
    let progress = Progress::default();
    assert_eq!(progress.told()["state"], "idle");
    let look = progress.begin(Stage::Checking).unwrap();
    assert!(progress.offer(look, Some(("2.0.0".into(), vec!["One".into()]))));
    let offered = json!({ "state": "available", "version": "2.0.0", "notes": ["One"] });
    assert_eq!(progress.told(), offered);

    let load = progress.begin(Stage::Downloading(0, None)).unwrap();
    assert!(progress.step(load, Stage::Downloading(5, Some(10))));
    let told = progress.told();
    assert_eq!((&told["got"], &told["total"]), (&json!(5), &json!(10)));
    assert_eq!(told["version"], "2.0.0");
    assert!(progress.step(load, Stage::Installing));
    assert!(!progress.cancel(), "it is too late");
}

#[test]
fn work_is_done_once_at_a_time_and_what_was_cancelled_says_nothing_more() {
    let progress = Progress::default();
    let look = progress.begin(Stage::Checking).unwrap();
    assert!(progress.begin(Stage::Checking).is_none());
    progress.offer(look, Some(("2.0.0".into(), vec![])));
    let load = progress.begin(Stage::Downloading(0, None)).unwrap();
    assert!(progress.cancel());
    assert_eq!(progress.told()["state"], "available");
    assert!(!progress.step(load, Stage::Installing), "never installed");
    assert_eq!(progress.told()["state"], "available");
}

#[test]
fn a_failure_keeps_the_offer_and_can_be_tried_again() {
    let progress = Progress::default();
    let look = progress.begin(Stage::Checking).unwrap();
    progress.offer(look, Some(("2.0.0".into(), vec![])));
    let load = progress.begin(Stage::Downloading(0, None)).unwrap();
    progress.step(load, Stage::Failed(Fault::Signature));
    let told = progress.told();
    assert_eq!(
        (&told["fault"], &told["version"]),
        (&json!("signature"), &json!("2.0.0"))
    );
    assert!(progress.begin(Stage::Downloading(0, None)).is_some());
}

#[test]
fn nothing_newer_forgets_the_old_offer_and_leaves_nothing_to_download() {
    let progress = Progress::default();
    assert!(progress.begin(Stage::Downloading(0, None)).is_none());
    for found in [Some(("2.0.0".to_string(), vec![])), None] {
        let look = progress.begin(Stage::Checking).unwrap();
        progress.offer(look, found);
    }
    assert_eq!(progress.told(), json!({ "state": "current" }));
    assert!(progress.begin(Stage::Downloading(0, None)).is_none());
}

#[test]
fn a_file_too_large_is_not_an_update() {
    assert!(Stage::Downloading(MOST_BYTES, None).fits());
    assert!(!Stage::Downloading(MOST_BYTES + 1, None).fits());
    assert!(!Stage::Downloading(1, Some(MOST_BYTES + 1)).fits());
}

#[test]
fn only_what_an_update_left_is_removed() {
    let temp = std::env::temp_dir().join(format!("toktach-left-{}", std::process::id()));
    let _ = fs::remove_dir_all(&temp);
    let write = |path: &str| {
        let path = temp.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, "x").unwrap();
    };
    let left = ["TokTach-0.0.2-updater-Ab1/TokTach-0.0.2-installer.exe"];
    let kept = [
        "TokTach-0.0.2-updater-Ab2/other.txt",
        "TokTach-0.0.2-updater-Ab3/TokTach-0.0.2-installer.exe/deep.txt",
        "Other-0.0.2-updater-Ab4/TokTach-0.0.2-installer.exe",
        "TokTach-notes/TokTach-0.0.2-installer.exe",
        "TokTach-0.0.2-updater-file",
    ];
    left.iter().chain(&kept).for_each(|path| write(path));
    remove_left(&temp);
    remove_left(&temp.join("missing"));
    assert!(!temp.join(left[0]).parent().unwrap().exists());
    for path in kept {
        assert!(temp.join(path).exists(), "{path}");
    }
    fs::remove_dir_all(&temp).unwrap();
}
