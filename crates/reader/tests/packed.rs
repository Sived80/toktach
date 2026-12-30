//! Logs that their program has compressed.

use monitor_reader::files::list_matching;
use monitor_reader::packed::{is_packed, Unpacked};
use ruzstd::encoding::{compress_to_vec, CompressionLevel};
use std::fs;
use std::io::{ErrorKind, Read};
use std::path::Path;

/// Three times `{"timestamp":1}` with its line end and `{"timestamp":2}` without, written by the
/// library of the makers of the format.
const FRAME: [u8; 34] = [
    0x28, 0xb5, 0x2f, 0xfd, 0x20, 0x3f, 0xcd, 0x00, 0x00, 0x90, 0x7b, 0x22, 0x74, 0x69, 0x6d, 0x65,
    0x73, 0x74, 0x61, 0x6d, 0x70, 0x22, 0x3a, 0x31, 0x7d, 0x0a, 0x32, 0x7d, 0x01, 0x00, 0x1c, 0x73,
    0x2e, 0x01,
];

fn text() -> String {
    "{\"timestamp\":1}\n".repeat(3) + "{\"timestamp\":2}"
}

fn unpack(bytes: &[u8], most: u64) -> std::io::Result<String> {
    let mut text = String::new();
    Unpacked::new(bytes, most)?.read_to_string(&mut text)?;
    Ok(text)
}

#[test]
fn a_compressed_log_gives_its_text_also_in_more_parts() {
    assert_eq!(unpack(&FRAME, 63).unwrap(), text());
    let long = "one line of a long log\n".repeat(50_000);
    let packed = compress_to_vec(long.as_bytes(), CompressionLevel::Fastest);
    assert!(packed.len() < long.len() / 4);
    assert_eq!(unpack(&packed, u64::MAX).unwrap(), long);
    let both = [&FRAME[..], &packed[..]].concat();
    assert_eq!(unpack(&both, u64::MAX).unwrap(), text() + &long);
}

#[test]
fn what_is_damaged_or_too_long_is_an_error_and_never_a_shorter_text() {
    for end in 0..FRAME.len() {
        assert!(unpack(&FRAME[..end], u64::MAX).is_err(), "{end}");
    }
    assert!(unpack(b"{\"timestamp\":1}\n", u64::MAX).is_err());
    assert!(unpack(&[&FRAME[..], b"more"].concat(), u64::MAX).is_err());
    let error = unpack(&FRAME, 62).unwrap_err();
    assert_eq!(error.kind(), ErrorKind::FileTooLarge);
}

/// The window is the memory needed: a header that asks for a gigabyte is refused at once.
#[test]
fn a_file_cannot_ask_for_all_the_memory() {
    let greedy = [0x28, 0xb5, 0x2f, 0xfd, 0x00, 0xa0, 0x01, 0x00, 0x00];
    assert!(unpack(&greedy, u64::MAX).is_err());
}

#[test]
fn of_a_log_and_its_compressed_copy_only_the_log_is_listed() {
    let folder = std::env::temp_dir().join(format!("toktach-packed-{}", std::process::id()));
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(&folder).unwrap();
    for name in ["a.jsonl", "a.jsonl.zst", "b.jsonl.zst", "c.zst"] {
        fs::write(folder.join(name), FRAME).unwrap();
    }
    let matches = |name: &str| name.ends_with(".jsonl");
    let mut found = list_matching(&folder, &matches, 0, 1, 100).unwrap().recent;
    fs::remove_dir_all(&folder).unwrap();
    found.sort();
    assert_eq!(
        found,
        ["a.jsonl", "b.jsonl.zst"].map(|name| folder.join(name))
    );
    assert!(is_packed(&found[1]) && !is_packed(Path::new("a.jsonl")));
}
