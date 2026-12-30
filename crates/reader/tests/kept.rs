//! What the user chose and what was learned about the accounts outlives the program.

use monitor_reader::kept::Kept;
use std::fs;

#[test]
fn a_choice_and_an_account_seen_to_be_one_are_there_at_the_next_start() {
    let dir = std::env::temp_dir().join(format!("monitor-kept-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let file = dir.join("accounts.json");
    let mut kept = Kept::at(file.clone());
    assert!(kept.asks("one") && kept.one_account().is_empty());
    kept.set_asks("one", true).unwrap();
    kept.see_accounts(&[("one", false)]).unwrap();
    assert!(!file.exists(), "nothing has changed");
    kept.set_asks("one", false).unwrap();
    kept.see_accounts(&[("two", true)]).unwrap();
    let mut next = Kept::at(file.clone());
    assert!(!next.asks("one") && next.asks("two"));
    assert!(next.one_account().contains("two"));
    // What is not seen now stays as it was.
    next.see_accounts(&[]).unwrap();
    assert!(next.one_account().contains("two"));
    next.see_accounts(&[("two", false)]).unwrap();
    next.set_asks("one", true).unwrap();
    let last = Kept::at(file.clone());
    assert!(last.asks("one") && last.one_account().is_empty());
    fs::write(&file, "not json").unwrap();
    assert!(Kept::at(file).asks("one"));
    let _ = fs::remove_dir_all(&dir);
}
