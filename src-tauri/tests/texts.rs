//! The texts of the licenses that the information dialog opens.

use std::fs;
use std::io::ErrorKind;
use std::path::Path;
use toktach::texts::Text;

/// A page can ask for these two by name and for nothing else: a path is never taken from it.
#[test]
fn a_page_can_name_only_two_texts() {
    assert_eq!(Text::from_name("license"), Some(Text::License));
    assert_eq!(Text::from_name("others"), Some(Text::Others));
    for name in ["", "License", "LICENSE.txt", "..", "https://example.com"] {
        assert_eq!(Text::from_name(name), None);
    }
}

#[test]
fn the_texts_are_those_the_installer_carries() {
    let settings = Path::new(env!("CARGO_MANIFEST_DIR")).join("tauri.conf.json");
    let settings: serde_json::Value = serde_json::from_slice(&fs::read(settings).unwrap()).unwrap();
    let carried = settings["bundle"]["resources"].as_object().unwrap();
    let places: Vec<&str> = carried
        .values()
        .filter_map(|place| place.as_str())
        .collect();
    let root = Path::new("");
    let license = Text::License.place(root);
    assert!(places.iter().any(|place| Path::new(place) == license));
    let others = Text::Others.place(root);
    let inside = |place: &&&str| Path::new(place).parent() == Some(&others);
    assert_eq!(places.iter().filter(inside).count(), 2);
}

#[test]
fn a_text_that_is_not_there_starts_nothing() {
    let nowhere = std::env::temp_dir().join("toktach-no-such-folder");
    for text in [Text::License, Text::Others] {
        assert_eq!(text.open(&nowhere).unwrap_err().kind(), ErrorKind::NotFound);
    }
}

#[test]
fn the_installer_carries_the_extension_of_claude_whole() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR"));
    let settings = fs::read(folder.join("tauri.conf.json")).unwrap();
    let settings: serde_json::Value = serde_json::from_slice(&settings).unwrap();
    let carried = settings["bundle"]["resources"].as_object().unwrap();
    let source = "../extension/claude/";
    let ours = carried.iter().filter_map(|(from, to)| {
        let name = from.strip_prefix(source)?;
        assert!(folder.join(from).is_file(), "{from}");
        assert_eq!(to.as_str(), Some(&*format!("claude-extension/{name}")));
        Some(name)
    });
    let ours: Vec<&str> = ours.collect();
    for name in [
        ".claude-plugin/plugin.json",
        "hooks/hooks.json",
        "hooks/register.js",
    ] {
        assert!(ours.contains(&name), "{name}");
    }
}
