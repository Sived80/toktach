//! Putting a file already checked in its place.
#![cfg(any(windows, target_os = "linux"))]

use std::fs;
use std::path::PathBuf;
use toktach::install::{put, MARK};

fn folder(name: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("toktach-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(&folder).unwrap();
    folder
}

fn program(text: &str) -> Vec<u8> {
    [MARK, text.as_bytes()].concat()
}

#[cfg(windows)]
#[test]
fn the_installer_stands_alone_in_a_new_folder_and_is_removed_later() {
    let temporary = folder("put");
    let first = put(&temporary, "2.0.0", &program("a")).unwrap();
    let second = put(&temporary, "2.0.0", &program("b")).unwrap();
    assert_eq!(fs::read(&first).unwrap(), program("a"));
    assert_ne!(first.parent(), second.parent());
    assert_eq!(fs::read_dir(first.parent().unwrap()).unwrap().count(), 1);
    toktach::update::remove_left(&temporary);
    assert_eq!(fs::read_dir(&temporary).unwrap().count(), 0);
    assert!(put(&temporary, "2.0.0", b"not a program").is_err());
    assert_eq!(fs::read_dir(&temporary).unwrap().count(), 0);
    fs::remove_dir_all(&temporary).unwrap();
}

#[cfg(target_os = "linux")]
#[test]
fn the_new_program_takes_the_place_of_the_old_one_or_nothing_changes() {
    use std::os::unix::fs::PermissionsExt;
    let folder = folder("put");
    let old = folder.join("TokTach.AppImage");
    fs::write(&old, program("old")).unwrap();
    fs::set_permissions(&old, fs::Permissions::from_mode(0o750)).unwrap();
    assert!(put(&old, "2.0.0", b"not a program").is_err());
    assert_eq!(fs::read(&old).unwrap(), program("old"));
    // What an attempt cut short left does not stop the next one.
    fs::write(folder.join("TokTach.AppImage.new"), "half").unwrap();
    assert_eq!(put(&old, "2.0.0", &program("new")).unwrap(), old);
    assert_eq!(fs::read(&old).unwrap(), program("new"));
    let mode = fs::metadata(&old).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o750);
    assert_eq!(fs::read_dir(&folder).unwrap().count(), 1);
    fs::remove_dir_all(&folder).unwrap();
}
