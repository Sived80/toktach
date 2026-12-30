//! What is closed for the developer can be opened with the private key and in no other way.

use monitor_reader::sealed::{new_pair, seal, unseal, PublicKey};

const REPORT: &str = "TokTach 1.2, è\nclaude ready\n";

/// Made by another program, with the sealed boxes of libsodium, for the key made of 32 sevens.
const FROM_ELSEWHERE: &str = "d0622d07ec7a0046f84ed91257348f169edf7cab67b6b0451276c23ce12f432e1c4bba7262e0233e14e0ae8248e2b2358b699458c2";

#[test]
fn only_the_private_key_opens_a_report() {
    let (private, public) = new_pair().unwrap();
    let (other, _) = new_pair().unwrap();
    let key = PublicKey::from_text(&public).unwrap();
    let file = seal(REPORT, &key).unwrap();
    assert!(file.is_ascii());
    assert!(!file.contains("claude"));
    assert!(file.lines().all(|line| line.len() <= 100));
    assert_eq!(unseal(&file, &private).as_deref(), Some(REPORT));
    assert_eq!(
        unseal(&file, &format!("{private}\n")).as_deref(),
        Some(REPORT)
    );
    assert_eq!(unseal(&file, &other), None);
    assert_eq!(unseal(&file, &public), None, "what is in the program");
    assert_ne!(seal(REPORT, &key).unwrap(), file, "a new key each time");
}

#[test]
fn a_changed_file_does_not_open() {
    let (private, public) = new_pair().unwrap();
    let file = seal(REPORT, &PublicKey::from_text(&public).unwrap()).unwrap();
    let end = file.find("\n-----END").unwrap();
    let last = if file[..end].ends_with('0') { "1" } else { "0" };
    let changed = format!("{}{last}{}", &file[..end - 1], &file[end..]);
    assert_eq!(unseal(&changed, &private), None);
    assert_eq!(unseal(&file[..end], &private), None, "cut");
    assert_eq!(unseal(&file.replace("-----BEGIN", "BEGIN"), &private), None);
    assert_eq!(unseal("", &private), None);
}

#[test]
fn a_report_travels_as_text_that_a_mail_or_a_page_can_change() {
    let (private, public) = new_pair().unwrap();
    let file = seal(REPORT, &PublicKey::from_text(&public).unwrap()).unwrap();
    let carried = format!("hello\r\n{}\r\nbye", file.replace('\n', "\r\n"));
    assert_eq!(unseal(&carried, &private).as_deref(), Some(REPORT));
}

#[test]
fn the_form_is_the_one_known_elsewhere() {
    let file =
        format!("-----BEGIN TOKTACH REPORT-----\n{FROM_ELSEWHERE}\n-----END TOKTACH REPORT-----");
    assert_eq!(unseal(&file, &"07".repeat(32)).as_deref(), Some("hello"));
}

#[test]
fn a_key_is_64_letters_and_never_empty() {
    let good = "0a".repeat(32);
    assert!(PublicKey::from_text(&format!(" {good}\n")).is_some());
    for bad in [
        "",
        "0a",
        &"0g".repeat(32),
        &good[1..],
        &"00".repeat(32),
        &"é".repeat(32),
    ] {
        assert!(PublicKey::from_text(bad).is_none(), "{bad}");
    }
}
