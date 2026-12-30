//! `jsonl`: add up the numbers of any JSON Lines log. It prints counts and sums only, never the
//! content of a log.

use crate::args::{parse_number, require, unknown_flag, ArgsError, RunError};
use monitor_core::jsonl::{Aggregator, JsonlSpec, JsonlTotals};
use monitor_reader::files::{
    list_recent, open_regular, open_tail, period_start, read_files, FileRead, Listing, ReadLimits,
    DEFAULT_LIMITS, DEFAULT_MAX_DEDUPE, DEFAULT_MAX_DEDUPE_BYTES, DEFAULT_MAX_DEPTH,
    DEFAULT_MAX_LINE_BYTES, DEFAULT_TAIL_BYTES,
};
use monitor_reader::packed::{is_packed, Unpacked};
use std::io::BufReader;
use std::path::{Path, PathBuf};

const LOG_EXTENSION: &str = "jsonl";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JsonlArgs {
    pub file: Option<String>,
    pub dir: Option<String>,
    pub time: String,
    pub tokens: Vec<String>,
    pub dedupe: Vec<String>,
    pub windows: Vec<u64>,
    pub tail_bytes: u64,
}

fn split_list(text: &str) -> Vec<String> {
    text.split(',')
        .filter(|part| !part.is_empty())
        .map(str::to_string)
        .collect()
}

fn parse_windows(text: &str) -> Result<Vec<u64>, ArgsError> {
    split_list(text)
        .iter()
        .map(|part| parse_number("--windows", part))
        .collect()
}

#[derive(Default)]
struct Collected {
    file: Option<String>,
    dir: Option<String>,
    time: Option<String>,
    tokens: Option<Vec<String>>,
    dedupe: Vec<String>,
    windows: Option<Vec<u64>>,
    tail_bytes: Option<u64>,
}

fn store(collected: &mut Collected, flag: &str, value: &str) -> Result<(), ArgsError> {
    match flag {
        "--file" => collected.file = Some(value.into()),
        "--dir" => collected.dir = Some(value.into()),
        "--time" => collected.time = Some(value.into()),
        "--tokens" => collected.tokens = Some(split_list(value)),
        "--dedupe" => collected.dedupe = split_list(value),
        "--windows" => collected.windows = Some(parse_windows(value)?),
        "--tail-bytes" => collected.tail_bytes = Some(parse_number(flag, value)?),
        other => return Err(unknown_flag(other)),
    }
    Ok(())
}

/// A flag without a value is `MissingValue` when the flag is known, `UnknownFlag` otherwise.
fn dangling(flag: &str) -> ArgsError {
    match store(&mut Collected::default(), flag, "0") {
        Err(error) => error,
        Ok(()) => ArgsError::MissingValue(flag.into()),
    }
}

fn collect(args: &[String]) -> Result<Collected, ArgsError> {
    let mut collected = Collected::default();
    let mut items = args.iter();
    while let Some(flag) = items.next() {
        let value = items.next().ok_or_else(|| dangling(flag))?;
        store(&mut collected, flag, value)?;
    }
    Ok(collected)
}

fn check_source(collected: &Collected) -> Result<(), ArgsError> {
    match (&collected.file, &collected.dir) {
        (Some(_), Some(_)) => Err(ArgsError::Conflict("--file and --dir".into())),
        (None, None) => Err(ArgsError::MissingFlag("--file or --dir".into())),
        _ => Ok(()),
    }
}

pub fn parse_jsonl_args(args: &[String]) -> Result<JsonlArgs, ArgsError> {
    let collected = collect(args)?;
    check_source(&collected)?;
    Ok(JsonlArgs {
        file: collected.file,
        dir: collected.dir,
        time: require(collected.time, "--time")?,
        tokens: require(collected.tokens, "--tokens")?,
        dedupe: collected.dedupe,
        windows: require(collected.windows, "--windows")?,
        tail_bytes: collected.tail_bytes.unwrap_or(DEFAULT_TAIL_BYTES),
    })
}

pub fn spec_from_args(args: &JsonlArgs) -> JsonlSpec {
    JsonlSpec {
        time: args.time.clone(),
        tokens: args.tokens.clone(),
        dedupe: args.dedupe.clone(),
        windows: args.windows.clone(),
        max_line_bytes: DEFAULT_MAX_LINE_BYTES,
        max_dedupe: DEFAULT_MAX_DEDUPE,
        max_dedupe_bytes: DEFAULT_MAX_DEDUPE_BYTES,
        cost: None,
    }
}

/// The files to read: the one file asked for, or the recent files of the folder asked for.
fn inputs(args: &JsonlArgs, now_unix: i64, limits: &ReadLimits) -> Result<Listing, RunError> {
    if let Some(file) = &args.file {
        return Ok(Listing {
            recent: vec![PathBuf::from(file)],
            ..Listing::default()
        });
    }
    let since = period_start(&args.windows, now_unix);
    let dir = Path::new(args.dir.as_deref().unwrap_or_default());
    list_recent(
        dir,
        LOG_EXTENSION,
        since,
        DEFAULT_MAX_DEPTH,
        limits.max_entries,
    )
    .map_err(|e| RunError::Io(e.kind()))
}

/// The whole job: parse the arguments, read what is needed, sum, and render the numbers.
pub fn run(args: &[String], now_unix: i64) -> Result<Vec<String>, RunError> {
    run_with_limits(args, now_unix, &DEFAULT_LIMITS)
}

/// `run` with the limits given.
pub fn run_with_limits(
    args: &[String],
    now_unix: i64,
    limits: &ReadLimits,
) -> Result<Vec<String>, RunError> {
    let parsed = parse_jsonl_args(args).map_err(RunError::Args)?;
    let listing = inputs(&parsed, now_unix, limits)?;
    let spec = spec_from_args(&parsed);
    let mut aggregator = Aggregator::new(&spec, now_unix);
    if let Some(file) = &parsed.file {
        // The only file asked for: not being able to open it is an error, not a count.
        open_tail(Path::new(file), 0).map_err(|error| RunError::Io(error.kind()))?;
    }
    let paths = &listing.recent;
    let counts = read_files(
        |path, max_bytes| {
            if is_packed(path) {
                let (file, bytes) = open_regular(path)?;
                let text = Unpacked::new(BufReader::new(file), max_bytes)?;
                aggregator.feed(BufReader::new(text));
                return Ok(FileRead { bytes, cut: false });
            }
            let tail = open_tail(path, max_bytes)?;
            aggregator.feed(tail.reader);
            Ok(FileRead {
                bytes: tail.bytes,
                cut: tail.cut,
            })
        },
        paths,
        parsed.tail_bytes,
        limits,
    );
    let mut lines = render(&parsed, &aggregator.finish());
    lines.push(format!("files_read={}", counts.read));
    lines.push(format!("files_skipped_old={}", listing.skipped_old));
    lines.push(format!("files_unreadable={}", counts.unreadable));
    lines.push(format!("dirs_unreadable={}", listing.unreadable_dirs));
    lines.push(format!("files_cut={}", counts.cut));
    lines.push(format!("files_over_limit={}", counts.over_limit));
    lines.push(format!("listing_cut={}", listing.cut));
    Ok(lines)
}

fn pointer_name(pointer: &str) -> &str {
    pointer.rsplit('/').next().unwrap_or(pointer)
}

/// One `name=value` line per number, in a fixed order: counts first, then for every window the
/// total followed by the sum of each token pointer.
pub fn render(args: &JsonlArgs, totals: &JsonlTotals) -> Vec<String> {
    let mut lines = vec![
        format!("lines={}", totals.lines),
        format!("counted={}", totals.counted),
        format!("unreadable={}", totals.unreadable),
        format!("too_long={}", totals.too_long),
        format!("no_usage={}", totals.no_usage),
        format!("no_time={}", totals.no_time),
        format!("future_time={}", totals.future_time),
        format!("duplicates={}", totals.duplicates),
        format!("dedupe_missing={}", totals.dedupe_missing),
        format!("dedupe_full={}", totals.dedupe_full),
        format!("missing_number={}", totals.missing_number),
        format!("invalid_number={}", totals.invalid_number),
        format!("read_error={}", totals.read_error),
    ];
    for (index, seconds) in args.windows.iter().enumerate() {
        lines.push(format!(
            "tokens_window_{seconds}s={:.0}",
            totals.tokens_in_window[index]
        ));
        for (column, pointer) in args.tokens.iter().enumerate() {
            let value = totals.per_token[index][column];
            lines.push(format!(
                "tokens_window_{seconds}s_{}={value:.0}",
                pointer_name(pointer)
            ));
        }
    }
    lines
}
