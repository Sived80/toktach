//! Reading the local files a route declares: find the logs, add them up, take the limits, say what
//! was left out.

use crate::ask::Answer;
use crate::files::{
    list_matching, open_regular, period_start, read_files, FileCounts, Listing, ReadLimits,
    DEFAULT_MAX_DEDUPE, DEFAULT_MAX_DEDUPE_BYTES, DEFAULT_MAX_DEPTH, DEFAULT_MAX_LINE_BYTES,
    DEFAULT_TAIL_BYTES,
};
use crate::logcache::LogCache;
use crate::probe::expand_path;
use monitor_core::conversation::Latest;
use monitor_core::cost::Prices;
use monitor_core::daily::{DailyUse, Day, Share};
use monitor_core::fetch::{FetchError, ReadResult, RouteReading};
use monitor_core::jsonl::{Aggregator, JsonlSpec, JsonlTotals};
use monitor_core::limits::{LimitSpec, NewestLimits};
use monitor_core::locallog::{sums_outcome, LocalLog, Scope, Sums};
use monitor_core::question::{Asked, Question};
use monitor_core::recipe::Outcome;
use monitor_core::route::RouteSpec;
use monitor_core::snapshot::Snapshot;
use serde_json::Value;
use std::collections::HashMap;
use std::io::{self, Read};
use std::path::PathBuf;

/// How far back the newest limits are looked for, at least.
const LIMITS_LOOKBACK: u64 = 7 * 86_400;
const MAX_SNAPSHOT_BYTES: u64 = 4 * 1024 * 1024;

/// What reading a local log needs from outside: the home folder, the time and the limits.
#[derive(Debug, Clone)]
pub struct LogAccess {
    pub home: PathBuf,
    pub now_unix: i64,
    /// For each log on its own.
    pub limits: ReadLimits,
    /// The days to split the use by, the first one first; none when it is not wanted.
    pub days: Vec<Day>,
    /// What the installed programs said; nothing when they were not asked.
    pub answers: HashMap<Question, Answer>,
}

/// The readings of a route and, for each log with something to say, its name and its notes.
pub(crate) struct LogReading {
    pub reading: RouteReading,
    /// The limits of the other account of the same AI.
    pub other: Vec<ReadResult>,
    pub notes: Vec<(String, String)>,
    pub daily: Option<DailyUse>,
    pub latest: Latest,
}

fn spec_of(log: &LocalLog, prices: Option<&Prices>) -> JsonlSpec {
    let (fields, windows) = log
        .sums
        .as_ref()
        .map_or((&[][..], &[][..]), |sums| (&sums.fields, &sums.windows));
    JsonlSpec {
        time: log.time.clone(),
        tokens: fields.iter().map(|field| field.json.clone()).collect(),
        dedupe: log.identity.clone(),
        windows: windows.to_vec(),
        max_line_bytes: DEFAULT_MAX_LINE_BYTES,
        max_dedupe: DEFAULT_MAX_DEDUPE,
        max_dedupe_bytes: DEFAULT_MAX_DEDUPE_BYTES,
        // The route was refused if its prices did not fit.
        cost: log
            .sums
            .as_ref()
            .and_then(|sums| sums.pricing(prices).ok().flatten()),
    }
}

/// What the totals do not cover, or could not check: only what is not zero, as `name:count`.
fn notes_of(listing: &Listing, files: &FileCounts, totals: &JsonlTotals) -> String {
    let counts = [
        ("files_unreadable", files.unreadable as u64),
        ("dirs_unreadable", listing.unreadable_dirs as u64),
        ("files_cut", files.cut as u64),
        ("files_over_limit", files.over_limit as u64),
        ("listing_cut", u64::from(listing.cut)),
        ("read_error", u64::from(totals.read_error)),
        ("rows_unreadable", totals.unreadable),
        ("rows_too_long", totals.too_long),
        ("rows_without_time", totals.no_time),
        ("rows_in_future", totals.future_time),
        ("rows_unidentified", totals.dedupe_missing),
        ("rows_not_remembered", totals.dedupe_full),
        ("rows_missing_number", totals.missing_number),
        ("rows_invalid_number", totals.invalid_number),
    ];
    join_notes(&counts)
}

fn join_notes(counts: &[(&str, u64)]) -> String {
    counts
        .iter()
        .filter(|(_, count)| *count > 0)
        .map(|(name, count)| format!("{name}:{count}"))
        .collect::<Vec<_>>()
        .join(",")
}

/// The log is there, all of it was listed, and nothing was written to it in the period.
fn is_idle(listing: &Listing) -> bool {
    listing.recent.is_empty()
        && listing.skipped_old > 0
        && listing.unreadable_dirs == 0
        && !listing.cut
}

/// Something that could hold rows of the days was not read.
fn is_incomplete(listing: &Listing, files: &FileCounts, totals: &JsonlTotals) -> bool {
    let left_out = listing.unreadable_dirs + files.unreadable + files.cut + files.over_limit;
    listing.cut || left_out > 0 || totals.read_error || totals.too_long > 0
}

/// How far back the files must go for the windows, the limits and the days.
fn since(log: &LocalLog, windows: &[u64], access: &LogAccess) -> i64 {
    let mut period = windows.to_vec();
    if !log.limits.is_empty() {
        period.push(LIMITS_LOOKBACK);
    }
    let since = period_start(&period, access.now_unix);
    let first_day = access.days.first().filter(|_| shares_of(log).is_some());
    first_day.map_or(since, |day| since.min(day.starts))
}

fn shares_of(log: &LocalLog) -> Option<Vec<Option<Share>>> {
    log.sums.as_ref().and_then(Sums::shares)
}

/// What one log gave.
struct FromLog {
    result: ReadResult,
    notes: String,
    daily: Option<DailyUse>,
    latest: Latest,
}

fn read_log(
    key: &str,
    log: &LocalLog,
    prices: Option<&Prices>,
    access: &LogAccess,
    cache: &mut LogCache,
) -> io::Result<FromLog> {
    let dir = expand_path(&log.dir, &access.home, &|_| None);
    let spec = spec_of(log, prices);
    let since = since(log, &spec.windows, access);
    let matches = |name: &str| log.file.matches(name);
    let entries = access.limits.max_entries;
    let listing = list_matching(&dir, &matches, since, DEFAULT_MAX_DEPTH, entries)?;
    cache.begin(key, log, &spec, &listing.recent, access.now_unix);
    let mut limits = NewestLimits::new(log.limits.len());
    let mut latest = Latest::default();
    let mut aggregator = Aggregator::new(&spec, access.now_unix);
    if let (false, Some(shares)) = (access.days.is_empty(), shares_of(log)) {
        aggregator = aggregator.by_day(&access.days, shares);
    }
    let files = read_files(
        |path, max_bytes| {
            let content = cache.read(key, log, &spec, path, max_bytes)?;
            if log.scope == Scope::File {
                aggregator.forget_identities();
            }
            aggregator.add(&content.finished);
            aggregator.add(&content.unfinished);
            limits.merge(&content.present.limits);
            latest.add(&content.present.state);
            Ok(content.read)
        },
        &listing.recent,
        DEFAULT_TAIL_BYTES,
        &access.limits,
    );
    let (mut totals, mut daily) = aggregator.finish_with_days();
    // The same row can be counted by both, so the larger count is the one that says enough.
    totals.no_time = totals.no_time.max(limits.no_time);
    totals.future_time = totals.future_time.max(limits.future);
    let mut outcome = log.sums.as_ref().map_or_else(Outcome::default, |sums| {
        sums_outcome(sums, &totals, is_idle(&listing))
    });
    limits.finish_into(&log.limits, access.now_unix, &mut outcome);
    let result = ReadResult {
        path: log.id.clone(),
        outcome: Ok(outcome),
    };
    if let Some(daily) = &mut daily {
        daily.incomplete = is_incomplete(&listing, &files, &totals);
        // A file left from before the days shows that the program was already writing.
        if listing.skipped_old > 0 {
            daily.see(since);
        }
    }
    Ok(FromLog {
        result,
        notes: notes_of(&listing, &files, &totals),
        daily,
        latest,
    })
}

fn limits_result(id: &str, specs: &[LimitSpec], found: &NewestLimits, now_unix: i64) -> ReadResult {
    let mut outcome = Outcome::default();
    found.finish_into(specs, now_unix, &mut outcome);
    ReadResult {
        path: id.to_string(),
        outcome: Ok(outcome),
    }
}

/// The limits and the plan in the answer of a program.
fn read_answer(asked: &Asked, answer: &Answer, now_unix: i64) -> (ReadResult, Latest) {
    let found = asked.read(&answer.document, answer.at, now_unix);
    let result = limits_result(&asked.id, &asked.limits, &found, now_unix);
    (result, asked.latest(&answer.document, answer.at))
}

/// Read a snapshot. A file that is not there says nothing: its program may not be installed.
fn read_snapshot(
    snapshot: &Snapshot,
    access: &LogAccess,
) -> Result<(ReadResult, String, Latest), FetchError> {
    let path = expand_path(&snapshot.dir, &access.home, &|_| None).join(&snapshot.file);
    let document = match open_regular(&path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Value::Null,
        Ok((file, length)) if length <= MAX_SNAPSHOT_BYTES => {
            let mut bytes = Vec::new();
            file.take(MAX_SNAPSHOT_BYTES)
                .read_to_end(&mut bytes)
                .map_err(|_| FetchError::FileUnreadable)?;
            serde_json::from_slice(&bytes).map_err(|_| FetchError::NotJson)?
        }
        _ => return Err(FetchError::FileUnreadable),
    };
    let found = snapshot.read(&document, access.now_unix);
    let result = limits_result(&snapshot.id, &snapshot.limits, &found, access.now_unix);
    let notes = join_notes(&[
        ("limits_without_time", found.no_time),
        ("limits_in_future", found.future),
    ]);
    Ok((result, notes, snapshot.latest(&document)))
}

/// Read every local file of the route; one that cannot be read never stops the others.
pub(crate) fn read_local(
    route: &RouteSpec,
    access: &LogAccess,
    cache: &mut LogCache,
) -> LogReading {
    let mut daily: Option<DailyUse> = None;
    let mut latest = Latest::default();
    let logs = route.local.logs.iter().map(|log| {
        let key = format!("{} {}", route.id, log.id);
        let found = read_log(&key, log, route.local.prices.as_ref(), access, cache);
        let days = match &found {
            Ok(found) => found.daily.clone(),
            // A folder that is not there holds nothing.
            Err(error) if error.kind() == io::ErrorKind::NotFound => None,
            Err(_) => Some(DailyUse {
                incomplete: true,
                ..DailyUse::default()
            }),
        };
        if let Some(days) = days {
            daily.get_or_insert_default().merge(&days);
        }
        let found = found.map(|found| (found.result, found.notes, found.latest));
        (&log.id, false, found.map_err(|_| FetchError::LogUnreadable))
    });
    let snapshots = route.local.snapshots.iter();
    let snapshots =
        snapshots.map(|file| (&file.id, file.other_account, read_snapshot(file, access)));
    let (mut results, mut other) = (Vec::new(), Vec::new());
    let mut notes = Vec::new();
    for (id, of_other, found) in logs.chain(snapshots) {
        let results = if of_other { &mut other } else { &mut results };
        match found {
            Ok((result, note, said)) => {
                results.push(result);
                latest.merge(said);
                if !note.is_empty() {
                    notes.push((id.clone(), note));
                }
            }
            Err(error) => results.push(ReadResult {
                path: id.clone(),
                outcome: Err(error),
            }),
        }
    }
    for asked in &route.local.answers {
        if let Some(answer) = access.answers.get(&asked.question) {
            let (result, said) = read_answer(asked, answer, access.now_unix);
            results.push(result);
            latest.merge(said);
        }
    }
    LogReading {
        reading: RouteReading {
            route_id: route.id.clone(),
            results,
        },
        other,
        notes,
        daily,
        latest,
    }
}
