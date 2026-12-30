//! Opening with the computer: only what the user asked for, and only for this copy.

use std::path::{Path, PathBuf};
use toktach::startup::{Startup, State};

const PROGRAM: &str = "D:/a b/café/toktach";

/// A place of its own for each test, never the one the system reads.
struct Place {
    path: PathBuf,
}

impl Place {
    fn new(name: &str) -> Self {
        let name = format!("toktach-startup-{}-{name}", std::process::id());
        #[cfg(windows)]
        let path = Path::new("Software").join(name);
        #[cfg(not(windows))]
        let path = std::env::temp_dir().join(name);
        Self { path }
    }

    fn of(&self, program: &str) -> Startup {
        Startup::at(&self.path, Path::new(program))
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        #[cfg(windows)]
        toktach::registry::remove_tree(self.path.to_str().unwrap()).unwrap();
        #[cfg(not(windows))]
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

#[test]
fn nothing_is_there_until_the_user_wants_it() {
    let place = Place::new("wanted");
    let startup = place.of(PROGRAM);
    assert_eq!(startup.state().unwrap(), State::Off);
    startup.set(false).unwrap();
    for _ in 0..2 {
        startup.set(true).unwrap();
        assert_eq!(startup.state().unwrap(), State::On);
    }
    startup.set(false).unwrap();
    assert_eq!(startup.state().unwrap(), State::Off);
}

#[test]
fn another_copy_is_neither_shown_as_this_one_nor_removed() {
    let place = Place::new("other");
    let (mine, other) = (place.of(PROGRAM), place.of("D:/other/toktach"));
    other.set(true).unwrap();
    assert_eq!(mine.state().unwrap(), State::Off);
    mine.set(false).unwrap();
    assert_eq!(other.state().unwrap(), State::On);
    mine.set(true).unwrap();
    assert_eq!(mine.state().unwrap(), State::On);
    assert_eq!(other.state().unwrap(), State::Off);
}

#[cfg(windows)]
mod windows {
    use super::*;
    use toktach::registry;
    use toktach::startup::NAME;

    /// The installer made by Tauri removes the entry with the name of the product, also when a
    /// newer version is installed by hand.
    #[test]
    fn the_entry_does_not_have_the_name_the_installer_removes() {
        let settings = include_str!("../tauri.conf.json");
        let settings: serde_json::Value = serde_json::from_str(settings).unwrap();
        assert_ne!(Some(NAME), settings["productName"].as_str());
    }

    #[test]
    fn the_program_is_written_whole_and_between_quotes() {
        let place = Place::new("quotes");
        place.of(PROGRAM).set(true).unwrap();
        let run = place.path.join("Run");
        let written = registry::text(run.to_str().unwrap(), NAME).unwrap();
        assert_eq!(written, Some(format!("\"{PROGRAM}\"")));
    }

    #[test]
    fn what_the_user_turned_off_in_the_system_is_said_and_not_forced() {
        let place = Place::new("blocked");
        let startup = place.of(PROGRAM);
        startup.set(true).unwrap();
        let approved = place.path.join("Explorer\\StartupApproved\\Run");
        let approved = approved.to_str().unwrap();
        for (first, state) in [(3, State::Blocked), (2, State::On), (7, State::Blocked)] {
            registry::set_bytes(approved, NAME, &[first, 0, 0, 0]).unwrap();
            assert_eq!(startup.state().unwrap(), state);
        }
        startup.set(true).unwrap();
        assert_eq!(startup.state().unwrap(), State::Blocked);
        startup.set(false).unwrap();
        assert_eq!(registry::bytes(approved, NAME).unwrap(), None);
    }
}

#[cfg(not(windows))]
#[test]
fn the_file_is_written_as_the_desktops_read_it() {
    let place = Place::new("file");
    place.of("/a b/50%/q\"$`\\/toktach").set(true).unwrap();
    let file = place.path.join("toktach.desktop.desktop");
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(text.starts_with("[Desktop Entry]\nType=Application\nName=TokTach\n"));
    let line = r#"Exec="/a b/50%%/q\\"\\$\\`\\\\/toktach""#;
    assert!(text.lines().any(|one| one == line), "{text}");
    let off = text + "Hidden=true\n";
    std::fs::write(&file, off).unwrap();
    let startup = place.of("/a b/50%/q\"$`\\/toktach");
    assert_eq!(startup.state().unwrap(), State::Off);
    startup.set(false).unwrap();
    assert!(!file.exists());
}
