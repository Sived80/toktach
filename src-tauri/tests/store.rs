//! The choices of the user, kept in a file.

use serde_json::json;
use std::fs;
use std::path::PathBuf;
use toktach::store::{checked, load, only_one, save};

fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("toktach-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    dir
}

#[test]
fn what_is_saved_is_read_again() {
    let dir = folder("saved");
    let file = dir.join("settings.json");
    assert_eq!(load(&file).unwrap(), json!({}));
    for side in ["left", "right"] {
        save(&file, &json!({ "side": side })).unwrap();
        assert_eq!(load(&file).unwrap()["side"], side);
    }
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_file_that_cannot_be_used_is_an_error_and_not_a_choice() {
    let dir = folder("broken");
    fs::create_dir_all(&dir).unwrap();
    let file = dir.join("settings.json");
    for text in ["{", "[]", r#"{"side": 3}"#] {
        fs::write(&file, text).unwrap();
        assert!(load(&file).is_err(), "{text}");
    }
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn only_short_words_are_kept() {
    assert!(checked(json!({ "side": "left", "motion": "off" })).is_ok());
    let many: serde_json::Map<_, _> = (0..65).map(|n| (n.to_string(), json!("on"))).collect();
    for bad in [
        json!(null),
        json!({ "side": ["left"] }),
        json!({ "side": "x".repeat(33) }),
        json!({ "x".repeat(33): "on" }),
        json!(many),
    ] {
        assert!(checked(bad.clone()).is_err(), "{bad}");
    }
}

#[test]
fn a_second_copy_finds_the_place_taken_until_the_first_ends() {
    let dir = folder("one");
    let file = dir.join("running.lock");
    let first = only_one(&file).unwrap();
    assert!(first.is_some());
    assert!(only_one(&file).unwrap().is_none());
    drop(first);
    assert!(only_one(&file).unwrap().is_some());
    fs::remove_dir_all(&dir).unwrap();
}
