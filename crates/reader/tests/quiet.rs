//! No window may open while the programs of the system are asked.

use std::fs;
use std::path::Path;

/// A console window that opens and closes cannot be seen by a test, so the rule is on the code:
/// one place starts programs, and it asks for no window.
#[test]
fn programs_are_started_in_one_place_only() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut looked_at = 0;
    for folder in [root.join("src"), root.join("../../src-tauri/src")] {
        for file in fs::read_dir(folder).unwrap() {
            let path = file.unwrap().path();
            if path.extension().is_none_or(|ending| ending != "rs") {
                continue;
            }
            looked_at += 1;
            let starts = fs::read_to_string(&path).unwrap().contains("Command::new");
            assert_eq!(starts, path.ends_with("quiet.rs"), "{}", path.display());
        }
    }
    assert!(looked_at > 10);
}
