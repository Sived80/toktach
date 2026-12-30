//! `monitor-cli jsonl --file F|--dir D --time /ptr --tokens /a,/b --windows 18000,604800 [...]`
//! `monitor-cli scan --catalog catalog`
//! `monitor-cli status --catalog catalog [--every SECONDS [--times N]]`
//! `monitor-cli export --catalog catalog [--days N] [--utc-offset MINUTES] [--ask] [--every SECONDS [--times N]]`
//! `monitor-cli plan --catalog catalog [--consent ROUTE] [--pin AI=ROUTE] [--disable AI]`
//! `monitor-cli report-key --to FILE` and `monitor-cli report-open --key FILE --file REPORT`
//!
//! Prints numbers and names only. Exit code 0 on success, 2 for bad arguments, 1 for an I/O error.

use monitor_cli::args::RunError;
use monitor_cli::export::split_period;
use monitor_cli::jsonl::run;
use monitor_cli::planning::{parse_plan_args, plan_lines, PlanArgs};
use monitor_cli::repeat::{split_repeat, Repeat};
use monitor_cli::scan::{parse_scan_args, scan};
use monitor_cli::sealed::{make_key, open_report};
use monitor_cli::status::status;
use monitor_core::egress::Egress;
use monitor_core::fetch::route_policy;
use monitor_core::route::RouteSpec;
use monitor_http::UreqTransport;
use monitor_reader::logcache::LogCache;
use monitor_reader::probe::SystemProbe;
use monitor_reader::session::{local_access, now_unix, Session};
use std::collections::HashMap;
use std::path::Path;
use std::time::Instant;

const USAGE: &str = "usage: monitor-cli jsonl --file F|--dir D --time /ptr --tokens /a,/b --windows 18000,604800\n       monitor-cli scan --catalog catalog\n       monitor-cli status --catalog catalog [--every SECONDS [--times N]]\n       monitor-cli export --catalog catalog [--days N] [--utc-offset MINUTES] [--ask] [--every SECONDS [--times N]]\n       monitor-cli plan --catalog catalog [--consent ROUTE] [--pin AI=ROUTE] [--disable AI]\n       monitor-cli report-key --to FILE\n       monitor-cli report-open --key FILE --file REPORT";
const USER_AGENT: &str = "toktach-cli/0.1";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let code = match args.split_first() {
        Some((command, rest)) if command == "jsonl" => finish(run(rest, now_unix())),
        Some((command, rest)) if command == "scan" => finish(run_scan(rest)),
        Some((command, rest)) if command == "status" => finish(run_status(rest)),
        Some((command, rest)) if command == "export" => finish(run_export(rest)),
        Some((command, rest)) if command == "plan" => finish(run_plan(rest)),
        Some((command, rest)) if command == "report-key" => finish(make_key(rest)),
        Some((command, rest)) if command == "report-open" => finish(open_report(rest)),
        _ => {
            eprintln!("{USAGE}");
            2
        }
    };
    std::process::exit(code);
}

fn run_plan(args: &[String]) -> Result<Vec<String>, RunError> {
    let parsed = parse_plan_args(args).map_err(RunError::Args)?;
    plan_lines(Path::new(&parsed.catalog), &SystemProbe::new(), &parsed)
        .map_err(|error| RunError::Io(error.kind()))
}

fn run_scan(args: &[String]) -> Result<Vec<String>, RunError> {
    let catalog = parse_scan_args(args).map_err(RunError::Args)?;
    let probe = SystemProbe::new();
    if !probe.process_list_available() {
        eprintln!("note: the list of running programs could not be read");
    }
    scan(Path::new(&catalog), &probe).map_err(|error| RunError::Io(error.kind()))
}

fn make_egress(route: &RouteSpec) -> Egress<UreqTransport> {
    Egress::new(UreqTransport, route_policy(route, USER_AGENT))
}

fn run_export(args: &[String]) -> Result<Vec<String>, RunError> {
    let (rest, period) = split_period(args).map_err(RunError::Args)?;
    let (rest, repeat) = split_repeat(&rest).map_err(RunError::Args)?;
    let parsed = parse_plan_args(&rest).map_err(RunError::Args)?;
    let catalog = Path::new(&parsed.catalog);
    let mut session = Session::default();
    let mut count = 0;
    loop {
        let read = session.read(catalog, &parsed.preferences, &period, make_egress);
        let line = read
            .map_err(|error| RunError::Io(error.kind()))?
            .to_string();
        count += 1;
        let more = repeat.as_ref().filter(|r| r.times != Some(count));
        let Some(repeat) = more else {
            return Ok(vec![line]);
        };
        println!("{line}");
        std::thread::sleep(repeat.every);
    }
}

fn read_status(parsed: &PlanArgs, cache: &mut LogCache) -> Result<Vec<String>, RunError> {
    status(
        Path::new(&parsed.catalog),
        &SystemProbe::new(),
        parsed,
        &local_access(Vec::new(), HashMap::new()),
        cache,
        make_egress,
    )
    .map_err(|error| RunError::Io(error.kind()))
}

/// Print a reading at each step, after a line that says what it took. Returns the last one.
fn repeat_status(parsed: &PlanArgs, repeat: &Repeat) -> Result<Vec<String>, RunError> {
    let mut cache = LogCache::default();
    let mut count = 0;
    loop {
        let (start, before) = (Instant::now(), cache.bytes_read);
        let mut lines = read_status(parsed, &mut cache)?;
        count += 1;
        let (bytes, time) = (cache.bytes_read - before, start.elapsed().as_millis());
        let head = format!(
            "reading={count} at={} log_bytes={bytes} ms={time}",
            now_unix()
        );
        lines.insert(0, head);
        if repeat.times == Some(count) {
            return Ok(lines);
        }
        lines.iter().for_each(|line| println!("{line}"));
        std::thread::sleep(repeat.every);
    }
}

fn run_status(args: &[String]) -> Result<Vec<String>, RunError> {
    let (rest, repeat) = split_repeat(args).map_err(RunError::Args)?;
    let parsed = parse_plan_args(&rest).map_err(RunError::Args)?;
    match repeat {
        Some(repeat) => repeat_status(&parsed, &repeat),
        None => read_status(&parsed, &mut LogCache::default()),
    }
}

fn finish(result: Result<Vec<String>, RunError>) -> i32 {
    match result {
        Ok(lines) => {
            lines.iter().for_each(|line| println!("{line}"));
            0
        }
        Err(RunError::Args(error)) => {
            eprintln!("argument error: {error:?}");
            2
        }
        Err(RunError::Io(kind)) => {
            eprintln!("could not read: {kind:?}");
            1
        }
    }
}
