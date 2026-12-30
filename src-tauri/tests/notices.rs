//! The texts of the licenses of others, which travel with the program.

#[path = "../build/notices.rs"]
mod notices;

use notices::{packages, text, Package};
use serde_json::json;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

const LIST: &str = "one | 1.0.0 | MIT\ntwo | 2.0.0 | Apache-2.0\n";

/// A new one each time: the tests run together.
fn folder() -> PathBuf {
    static MADE: AtomicU32 = AtomicU32::new(0);
    let made = MADE.fetch_add(1, Ordering::Relaxed);
    let folder =
        std::env::temp_dir().join(format!("toktach-notices-{}-{made}", std::process::id()));
    let _ = fs::remove_dir_all(&folder);
    let write = |path: &str, words: &str| {
        let path = folder.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, words).unwrap();
    };
    write("one/LICENSE-MIT", "Copyright one\r\nsame words");
    write("one/src/LICENSE-TABLES", "words of the tables");
    write("one/src/license.rs", "not a text of a license");
    write("two/COPYING", "Copyright one\nsame words\n");
    write("two/NOTICE", "a notice");
    write("bare/src/lib.rs", "");
    folder
}

fn package(name: &str, license: &str) -> Package {
    Package {
        name: name.into(),
        version: "1.0.0".into(),
        license: license.into(),
        source: "place".into(),
        authors: vec!["Someone".into()],
        folder: folder().join(name),
    }
}

fn remove(package: &Package) {
    fs::remove_dir_all(package.folder.parent().unwrap()).unwrap();
}

#[test]
fn every_text_is_there_once_with_who_uses_it() {
    let both = [package("one", "MIT"), package("two", "Apache-2.0")];
    let text = text(&both).unwrap();
    both.iter().for_each(remove);
    for words in [
        "one 1.0.0",
        "two 1.0.0",
        "place",
        "words of the tables",
        "a notice",
    ] {
        assert!(text.contains(words), "{words}");
    }
    assert_eq!(text.matches("same words").count(), 1);
    assert!(!text.contains("not a text of a license") && !text.contains('\r'));
}

#[test]
fn without_a_text_of_its_own_only_the_mit_license_can_be_written() {
    let bare = package("bare", "MIT");
    let written = text(std::slice::from_ref(&bare)).unwrap();
    assert!(written.contains("Someone") && written.contains("Permission is hereby granted"));
    let other = package("bare", "Apache-2.0");
    assert!(text(std::slice::from_ref(&other)).is_err());
    [bare, other].iter().for_each(remove);
}

#[test]
fn only_the_components_in_the_list_are_taken() {
    let known = |name: &str, version: &str| {
        json!({ "name": name, "version": version, "license": "MIT", "repository": null,
                "authors": [], "manifest_path": "a/b/Cargo.toml" })
    };
    let all = json!({ "packages": [known("one", "1.0.0"), known("one", "9.0.0"), known("tool", "1.0.0")] });
    let found = packages(&all, LIST).unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(
        (found[0].name.as_str(), found[0].version.as_str()),
        ("one", "1.0.0")
    );
    assert_eq!(found[0].folder, PathBuf::from("a/b"));
}

#[test]
fn the_texts_made_for_this_program_are_whole() {
    let gen = concat!(env!("CARGO_MANIFEST_DIR"), "/gen/");
    let text = fs::read_to_string(format!("{gen}licenses.txt")).unwrap();
    for words in [
        "\ntauri ",
        "\nserde_json ",
        "\nminisign-verify ",
        "Apache License",
        "Mozilla Public License",
    ] {
        assert!(text.contains(words), "{words}");
    }
    let library = fs::read_to_string(format!("{gen}rust-library.html")).unwrap();
    assert!(library.contains("Apache License"));
}

#[test]
fn what_the_maker_of_the_installer_adds_is_told_too() {
    let one = package("one", "MIT");
    let written = text(std::slice::from_ref(&one)).unwrap();
    remove(&one);
    for words in [
        "nsis_tauri_utils | MIT OR Apache-2.0 | https://github.com/tauri-apps/nsis-tauri-utils",
        "NSIS | Zlib, and CPL-1.0 with an exception for LZMA | https://nsis.sourceforge.io",
        "Copyright (c) 2019 - 2022 Tauri Programme within The Commons Conservancy",
        "expressly permit you to statically or dynamically link your code",
    ] {
        assert!(written.contains(words), "{words}");
    }
    assert_eq!(written.matches("Permission is hereby granted").count(), 1);
}
