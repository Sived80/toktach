use monitor_cli::args::{ArgsError, RunError};
use monitor_cli::jsonl::{parse_jsonl_args, render, run, run_with_limits, spec_from_args};
use monitor_core::jsonl::JsonlTotals;
use monitor_reader::files::{
    list_recent, open_tail, tail_of, ReadLimits, DEFAULT_LIMITS, DEFAULT_MAX_DEDUPE,
    DEFAULT_MAX_DEDUPE_BYTES, DEFAULT_MAX_LINE_BYTES, DEFAULT_TAIL_BYTES,
};
use std::fs;
use std::io::{self, Cursor, Read};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const DAY: u64 = 86_400;

fn strings(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| s.to_string()).collect()
}

fn scratch_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("monitor-cli-test-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn scratch(name: &str, content: &[u8]) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("monitor-cli-test-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join(name);
    fs::write(&path, content).unwrap();
    path
}

fn write_in(dir: &Path, relative: &str, content: &str) -> PathBuf {
    let path = dir.join(relative);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, content).unwrap();
    path
}

fn age(path: &Path, seconds: u64) {
    let file = fs::File::options().write(true).open(path).unwrap();
    file.set_modified(SystemTime::now() - Duration::from_secs(seconds))
        .unwrap();
}

fn real_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64
}

fn full() -> Vec<String> {
    strings(&[
        "--file",
        "log.jsonl",
        "--time",
        "/timestamp",
        "--tokens",
        "/u/in,/u/out",
        "--windows",
        "18000,604800",
    ])
}

// ---------------------------------------------------------------- tail

/// Everything the tail gives, read to its end.
fn read_tail(path: &Path, max_bytes: u64) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    open_tail(path, max_bytes)?.reader.read_to_end(&mut bytes)?;
    Ok(bytes)
}

#[test]
fn what_is_appended_while_reading_waits_for_the_next_time() {
    // The length was taken before the last line was appended.
    for (length, max, expected, cut) in [
        (10, 100, "aaaa\nbbbb\n", false),
        (10, 10, "aaaa\nbbbb\n", false),
        (10, 5, "bbbb\n", true),
    ] {
        let file = Cursor::new(b"aaaa\nbbbb\ncccc\n".to_vec());
        let mut tail = tail_of(file, length, max).unwrap();
        let mut text = String::new();
        tail.reader.read_to_string(&mut text).unwrap();
        assert_eq!((text.as_str(), tail.cut), (expected, cut));
    }
}

#[test]
fn a_folder_is_not_read_as_a_file() {
    assert!(open_tail(&scratch_dir("not-a-file"), 10).is_err());
}

#[test]
fn a_small_file_is_read_whole() {
    let path = scratch("small.txt", b"one\ntwo\n");
    assert_eq!(read_tail(&path, 1024).unwrap(), b"one\ntwo\n");
}

#[test]
fn a_long_file_is_cut_at_a_line_boundary() {
    let path = scratch("long.txt", b"aaaa\nbbbb\ncccc\n");
    assert_eq!(read_tail(&path, 7).unwrap(), b"cccc\n");
}

#[test]
fn a_cut_that_lands_exactly_on_a_line_start_keeps_that_line() {
    let path = scratch("exact.txt", b"aaaa\nbbbb\ncccc\n");
    assert_eq!(read_tail(&path, 10).unwrap(), b"bbbb\ncccc\n");
}

#[test]
fn a_file_with_no_newline_in_the_tail_gives_an_empty_result() {
    let path = scratch("blob.txt", b"xxxxxxxxxxxxxxxxxxxx");
    assert_eq!(read_tail(&path, 5).unwrap(), b"");
}

#[test]
fn an_empty_file_and_a_missing_file() {
    let path = scratch("empty.txt", b"");
    assert_eq!(read_tail(&path, 10).unwrap(), b"");
    assert!(read_tail(&path.with_file_name("missing.txt"), 10).is_err());
}

// ---------------------------------------------------------------- listing recent files

#[test]
fn recent_files_are_listed_newest_first_and_old_or_foreign_ones_are_left_out() {
    let dir = scratch_dir("list");
    let newer = write_in(&dir, "a.jsonl", "{}\n");
    let older = write_in(&dir, "sub/b.jsonl", "{}\n");
    let old = write_in(&dir, "old.jsonl", "{}\n");
    write_in(&dir, "note.txt", "x");
    age(&newer, 60);
    age(&older, 3_600);
    age(&old, 30 * DAY);
    let since = real_now() - 7 * DAY as i64;
    let listing = list_recent(&dir, "jsonl", since, 4, 100).unwrap();
    assert_eq!(listing.recent, vec![newer, older]);
    assert_eq!(listing.skipped_old, 1);
}

#[test]
fn the_depth_limit_is_respected() {
    let dir = scratch_dir("depth");
    write_in(&dir, "a/b/c/d/e/deep.jsonl", "{}\n");
    write_in(&dir, "a/b/ok.jsonl", "{}\n");
    let listing = list_recent(&dir, "jsonl", 0, 3, 100).unwrap();
    assert_eq!(listing.recent.len(), 1);
}

#[test]
fn a_missing_folder_is_an_error() {
    assert!(list_recent(&scratch_dir("gone").join("nope"), "jsonl", 0, 3, 100).is_err());
}

// ---------------------------------------------------------------- arguments

#[test]
fn the_required_flags_are_parsed() {
    let args = parse_jsonl_args(&full()).unwrap();
    assert_eq!(args.file.as_deref(), Some("log.jsonl"));
    assert_eq!(args.dir, None);
    assert_eq!(args.time, "/timestamp");
    assert_eq!(args.tokens, vec!["/u/in", "/u/out"]);
    assert_eq!(args.windows, vec![18_000, 604_800]);
    assert!(args.dedupe.is_empty());
    assert_eq!(args.tail_bytes, DEFAULT_TAIL_BYTES);
}

#[test]
fn a_folder_can_be_given_instead_of_a_file() {
    let raw = strings(&[
        "--dir",
        "logs",
        "--time",
        "/t",
        "--tokens",
        "/a",
        "--windows",
        "60",
    ]);
    let args = parse_jsonl_args(&raw).unwrap();
    assert_eq!((args.file, args.dir.as_deref()), (None, Some("logs")));
}

#[test]
fn a_file_and_a_folder_together_are_refused() {
    let mut raw = full();
    raw.extend(strings(&["--dir", "logs"]));
    assert!(matches!(
        parse_jsonl_args(&raw),
        Err(ArgsError::Conflict(_))
    ));
}

#[test]
fn one_of_file_or_folder_is_required() {
    let raw = strings(&["--time", "/t", "--tokens", "/a", "--windows", "60"]);
    assert_eq!(
        parse_jsonl_args(&raw),
        Err(ArgsError::MissingFlag("--file or --dir".into()))
    );
}

#[test]
fn optional_flags_are_parsed() {
    let mut raw = full();
    raw.extend(strings(&["--dedupe", "/id,/req", "--tail-bytes", "2048"]));
    let args = parse_jsonl_args(&raw).unwrap();
    assert_eq!(args.dedupe, vec!["/id", "/req"]);
    assert_eq!(args.tail_bytes, 2048);
}

#[test]
fn a_missing_flag_is_named() {
    let raw = strings(&["--file", "x", "--time", "/t", "--tokens", "/a"]);
    assert_eq!(
        parse_jsonl_args(&raw),
        Err(ArgsError::MissingFlag("--windows".into()))
    );
}

#[test]
fn unknown_flags_missing_values_and_bad_numbers_are_errors() {
    let mut unknown = full();
    unknown.extend(strings(&["--shell", "rm"]));
    assert_eq!(
        parse_jsonl_args(&unknown),
        Err(ArgsError::UnknownFlag("--shell".into()))
    );
    let mut dangling = full();
    dangling.push("--dedupe".into());
    assert_eq!(
        parse_jsonl_args(&dangling),
        Err(ArgsError::MissingValue("--dedupe".into()))
    );
    let mut bad = full();
    bad.extend(strings(&["--tail-bytes", "lots"]));
    assert_eq!(
        parse_jsonl_args(&bad),
        Err(ArgsError::BadNumber("--tail-bytes".into()))
    );
    let raw = strings(&[
        "--file",
        "x",
        "--time",
        "/t",
        "--tokens",
        "/a",
        "--windows",
        "5h",
    ]);
    assert_eq!(
        parse_jsonl_args(&raw),
        Err(ArgsError::BadNumber("--windows".into()))
    );
}

#[test]
fn the_spec_carries_the_arguments_and_the_default_caps() {
    let spec = spec_from_args(&parse_jsonl_args(&full()).unwrap());
    assert_eq!(spec.time, "/timestamp");
    assert_eq!(spec.tokens, vec!["/u/in", "/u/out"]);
    assert_eq!(spec.windows, vec![18_000, 604_800]);
    assert_eq!(spec.max_line_bytes, DEFAULT_MAX_LINE_BYTES);
    assert_eq!(spec.max_dedupe, DEFAULT_MAX_DEDUPE);
    assert_eq!(spec.max_dedupe_bytes, DEFAULT_MAX_DEDUPE_BYTES);
}

// ---------------------------------------------------------------- running

fn row(now: i64, seconds_ago: i64, id: &str, tokens: u64) -> String {
    let at = now - seconds_ago;
    format!(
        "{{\"id\": \"{id}\", \"timestamp\": {at}, \"u\": {{\"in\": {tokens}, \"out\": 0}}, \"secret\": \"do-not-print\"}}\n"
    )
}

#[test]
fn run_reads_a_real_file_end_to_end_and_prints_numbers_only() {
    let now = real_now();
    let content = [
        row(now, 3_600, "a", 10),
        "garbage\n".into(),
        row(now, 86_400, "b", 5),
    ]
    .concat();
    let path = scratch("e2e.jsonl", content.as_bytes());
    let args = strings(&[
        "--file",
        path.to_str().unwrap(),
        "--time",
        "/timestamp",
        "--tokens",
        "/u/in,/u/out",
        "--windows",
        "18000,604800",
    ]);
    let lines = run(&args, now).unwrap();
    for expected in [
        "counted=2",
        "unreadable=1",
        "tokens_window_18000s=10",
        "tokens_window_604800s=15",
        "tokens_window_18000s_in=10",
        "tokens_window_18000s_out=0",
        "tokens_window_604800s_in=15",
    ] {
        assert!(
            lines.contains(&expected.to_string()),
            "{expected}: {lines:?}"
        );
    }
    assert!(lines.iter().all(|l| !l.contains("do-not-print")));
}

#[test]
fn run_reads_a_folder_skips_old_files_and_counts_duplicates_across_files() {
    let now = real_now();
    let dir = scratch_dir("folder");
    let a = write_in(&dir, "a.jsonl", &row(now, 3_600, "m1", 10));
    let b = write_in(
        &dir,
        "sub/b.jsonl",
        &[row(now, 3_600, "m1", 10), row(now, 7_200, "m2", 5)].concat(),
    );
    let old = write_in(&dir, "old.jsonl", &row(now, 10_800, "m9", 999));
    age(&a, 30);
    age(&b, 60);
    age(&old, 30 * DAY);
    let args = strings(&[
        "--dir",
        dir.to_str().unwrap(),
        "--time",
        "/timestamp",
        "--tokens",
        "/u/in",
        "--dedupe",
        "/id",
        "--windows",
        "18000",
    ]);
    let lines = run(&args, now).unwrap();
    for expected in [
        "files_read=2",
        "files_skipped_old=1",
        "counted=2",
        "duplicates=1",
        "tokens_window_18000s=15",
    ] {
        assert!(
            lines.contains(&expected.to_string()),
            "{expected}: {lines:?}"
        );
    }
}

#[test]
fn run_reports_a_missing_file_and_bad_arguments_without_printing_content() {
    let mut args = full();
    args[1] = "definitely-missing.jsonl".into();
    assert!(matches!(run(&args, 0), Err(RunError::Io(_))));
    assert!(matches!(
        run(&strings(&["--nope"]), 0),
        Err(RunError::Args(_))
    ));
}

#[test]
fn the_output_is_numbers_only_in_a_fixed_order() {
    let args = parse_jsonl_args(&full()).unwrap();
    let totals = JsonlTotals {
        lines: 10,
        unreadable: 1,
        too_long: 2,
        no_usage: 3,
        no_time: 4,
        future_time: 9,
        duplicates: 5,
        dedupe_missing: 8,
        dedupe_full: 6,
        counted: 7,
        read_error: false,
        tokens_in_window: vec![123.0, 4567.0],
        per_token: vec![vec![100.0, 23.0], vec![4000.0, 567.0]],
        ..JsonlTotals::default()
    };
    assert_eq!(
        render(&args, &totals),
        vec![
            "lines=10",
            "counted=7",
            "unreadable=1",
            "too_long=2",
            "no_usage=3",
            "no_time=4",
            "future_time=9",
            "duplicates=5",
            "dedupe_missing=8",
            "dedupe_full=6",
            "missing_number=0",
            "invalid_number=0",
            "read_error=false",
            "tokens_window_18000s=123",
            "tokens_window_18000s_in=100",
            "tokens_window_18000s_out=23",
            "tokens_window_604800s=4567",
            "tokens_window_604800s_in=4000",
            "tokens_window_604800s_out=567",
        ]
    );
}

#[test]
fn run_preserves_rows_without_ids_and_reports_incomplete_deduplication() {
    let now = real_now();
    let content = [7, 11]
        .map(|tokens| {
            format!(
                "{{\"timestamp\":{},\"u\":{{\"in\":{tokens}}},\"private\":\"do-not-print\"}}\n",
                now - 1
            )
        })
        .concat();
    let path = scratch("missing-dedupe-id.jsonl", content.as_bytes());
    let args = strings(&[
        "--file",
        path.to_str().unwrap(),
        "--time",
        "/timestamp",
        "--tokens",
        "/u/in",
        "--windows",
        "18000",
        "--dedupe",
        "/id",
    ]);
    let lines = run(&args, now).unwrap();
    for expected in [
        "counted=2",
        "duplicates=0",
        "dedupe_missing=2",
        "tokens_window_18000s=18",
    ] {
        assert!(
            lines.contains(&expected.to_string()),
            "{expected}: {lines:?}"
        );
    }
    assert!(lines.iter().all(|line| !line.contains("do-not-print")));
}

#[test]
fn run_keeps_incomplete_keys_and_deduplicates_complete_keys_across_files() {
    let now = real_now();
    let dir = scratch_dir("mixed-dedupe-identities");
    let missing = format!("{{\"timestamp\":{},\"u\":{{\"in\":7}}}}\n", now - 1);
    let null = format!(
        "{{\"id\":null,\"timestamp\":{},\"u\":{{\"in\":11}}}}\n",
        now - 1
    );
    let identified = row(now, 1, "a", 13);
    write_in(
        &dir,
        "a.jsonl",
        &[missing.clone(), null.clone(), identified.clone()].concat(),
    );
    write_in(&dir, "b.jsonl", &[missing, null, identified].concat());
    let args = strings(&[
        "--dir",
        dir.to_str().unwrap(),
        "--time",
        "/timestamp",
        "--tokens",
        "/u/in",
        "--windows",
        "18000",
        "--dedupe",
        "/id",
    ]);
    let lines = run(&args, now).unwrap();
    for expected in [
        "files_read=2",
        "counted=5",
        "duplicates=1",
        "dedupe_missing=4",
        "tokens_window_18000s=49",
    ] {
        assert!(
            lines.contains(&expected.to_string()),
            "{expected}: {lines:?}"
        );
    }
}

#[test]
fn run_excludes_future_rows_and_observes_rolling_window_edges() {
    let now = real_now();
    let content = [
        row(now, -1, "a", 99),
        row(now, 0, "a", 7),
        row(now, 60, "edge", 11),
    ]
    .concat();
    let path = scratch("time-boundaries.jsonl", content.as_bytes());
    let args = strings(&[
        "--file",
        path.to_str().unwrap(),
        "--time",
        "/timestamp",
        "--tokens",
        "/u/in",
        "--windows",
        "0,60,61",
        "--dedupe",
        "/id",
    ]);
    let lines = run(&args, now).unwrap();
    for expected in [
        "counted=2",
        "future_time=1",
        "duplicates=0",
        "tokens_window_0s=0",
        "tokens_window_60s=7",
        "tokens_window_61s=18",
    ] {
        assert!(
            lines.contains(&expected.to_string()),
            "{expected}: {lines:?}"
        );
    }
    assert!(lines.iter().all(|line| !line.contains("do-not-print")));
}

#[test]
fn future_rows_in_one_file_do_not_hide_valid_rows_in_another() {
    let now = real_now();
    let dir = scratch_dir("future-identity");
    let future = write_in(&dir, "future.jsonl", &row(now, -1, "a", 99));
    let current = write_in(&dir, "current.jsonl", &row(now, 1, "a", 7));
    age(&future, 10);
    age(&current, 20);
    let args = strings(&[
        "--dir",
        dir.to_str().unwrap(),
        "--time",
        "/timestamp",
        "--tokens",
        "/u/in",
        "--windows",
        "60",
        "--dedupe",
        "/id",
    ]);
    let lines = run(&args, now).unwrap();
    for expected in [
        "files_read=2",
        "counted=1",
        "future_time=1",
        "duplicates=0",
        "tokens_window_60s=7",
    ] {
        assert!(
            lines.contains(&expected.to_string()),
            "{expected}: {lines:?}"
        );
    }
}

#[test]
fn argument_errors_never_repeat_a_value() {
    type ErrorOf = fn(&[String]) -> Option<ArgsError>;
    let commands: [ErrorOf; 3] = [
        |list| parse_jsonl_args(list).err(),
        |list| monitor_cli::scan::parse_scan_args(list).err(),
        |list| monitor_cli::planning::parse_plan_args(list).err(),
    ];
    for parse in commands {
        for list in [
            vec!["SENTINEL-7f3a"],
            vec!["SENTINEL-7f3a", "x"],
            vec!["--api-key=SENTINEL-7f3a"],
            vec!["--api-key=SENTINEL-7f3a", "x"],
            vec!["--SENTINEL-7f3a", "x"],
            vec!["--tail=SENTINEL-7f3a"],
        ] {
            let owned: Vec<String> = list.iter().map(|item| item.to_string()).collect();
            let text = format!("{:?}", parse(&owned).unwrap());
            assert!(!text.contains("SENTINEL-7f3a"), "{text}");
            assert!(text.contains("UnknownFlag"), "{text}");
        }
        let named = parse(&["--api-key=SENTINEL-7f3a".to_string(), "x".to_string()]);
        assert_eq!(named, Some(ArgsError::UnknownFlag("--api-key".into())));
    }
}

// ---------------------------------------------------------------- limits

fn file_args(flag: &str, path: &Path, extra: &[&str]) -> Vec<String> {
    let mut args = strings(&[
        flag,
        path.to_str().unwrap(),
        "--time",
        "/timestamp",
        "--tokens",
        "/u/in",
        "--windows",
        "18000",
    ]);
    args.extend(strings(extra));
    args
}

fn assert_has(lines: &[String], expected: &[&str]) {
    for line in expected {
        assert!(lines.contains(&line.to_string()), "{line}: {lines:?}");
    }
}

#[test]
fn reading_only_the_tail_of_a_file_is_said() {
    let now = real_now();
    let rows = [row(now, 20, "a", 10), row(now, 10, "b", 5)];
    let path = scratch("cut.jsonl", rows.concat().as_bytes());
    let whole = run(&file_args("--file", &path, &[]), now).unwrap();
    assert_has(&whole, &["files_cut=0", "tokens_window_18000s=15"]);
    let tail = rows[1].len().to_string();
    let cut = run(&file_args("--file", &path, &["--tail-bytes", &tail]), now).unwrap();
    assert_has(&cut, &["files_cut=1", "tokens_window_18000s=5"]);
}

#[test]
fn a_folder_with_too_many_entries_is_listed_in_part_and_said() {
    let dir = scratch_dir("too-many");
    for name in ["a.jsonl", "b.txt", "sub/c.jsonl", "sub/d.jsonl"] {
        write_in(&dir, name, "{}\n");
    }
    // Five entries in all: three files, one folder, one foreign file.
    let whole = list_recent(&dir, "jsonl", 0, 4, 5).unwrap();
    assert_eq!((whole.recent.len(), whole.cut), (3, false));
    let part = list_recent(&dir, "jsonl", 0, 4, 2).unwrap();
    assert!(part.cut && part.recent.len() <= 2);
}

/// Three files, the newest first: `a` with 10 tokens, `b` with 5, `c` with 1.
fn three_files(name: &str, now: i64) -> PathBuf {
    let dir = scratch_dir(name);
    for (index, (id, tokens)) in [("a", 10), ("b", 5), ("c", 1)].into_iter().enumerate() {
        let path = write_in(&dir, &format!("{id}.jsonl"), &row(now, 60, id, tokens));
        age(&path, 10 * (index as u64 + 1));
    }
    dir
}

#[test]
fn only_the_newest_files_are_read_and_the_others_are_counted() {
    let now = real_now();
    let args = file_args("--dir", &three_files("max-files", now), &[]);
    let limits = |max_files| ReadLimits {
        max_files,
        ..DEFAULT_LIMITS
    };
    let all = run_with_limits(&args, now, &limits(3)).unwrap();
    assert_has(
        &all,
        &["files_read=3", "files_over_limit=0", "listing_cut=false"],
    );
    assert_has(&all, &["tokens_window_18000s=16"]);
    let two = run_with_limits(&args, now, &limits(2)).unwrap();
    assert_has(
        &two,
        &[
            "files_read=2",
            "files_over_limit=1",
            "tokens_window_18000s=15",
        ],
    );
}

#[test]
fn the_bytes_of_one_run_are_shared_by_its_files() {
    let now = real_now();
    let args = file_args("--dir", &three_files("total-bytes", now), &[]);
    let first = row(now, 60, "a", 10).len() as u64;
    let run_at = |total_bytes| {
        let limits = ReadLimits {
            total_bytes,
            ..DEFAULT_LIMITS
        };
        run_with_limits(&args, now, &limits).unwrap()
    };
    // Enough for the first file only.
    assert_has(
        &run_at(first),
        &["files_read=1", "files_cut=0", "files_over_limit=2"],
    );
    // Ten bytes more: the second file is opened, but holds no whole line in its tail.
    assert_has(
        &run_at(first + 10),
        &[
            "files_read=2",
            "files_cut=1",
            "files_over_limit=1",
            "tokens_window_18000s=10",
        ],
    );
}

#[test]
fn a_listing_that_stopped_early_is_said_in_the_output() {
    let now = real_now();
    let args = file_args("--dir", &three_files("listing-cut", now), &[]);
    let limits = ReadLimits {
        max_entries: 2,
        ..DEFAULT_LIMITS
    };
    let lines = run_with_limits(&args, now, &limits).unwrap();
    assert_has(&lines, &["listing_cut=true", "files_read=2"]);
}

#[test]
fn a_long_file_is_cut_only_by_the_limit_of_all_files_together() {
    assert_eq!(DEFAULT_TAIL_BYTES, DEFAULT_LIMITS.total_bytes);
}
