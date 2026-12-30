//! Summing token counts from a log made of one JSON object per line.
//!
//! Generic on purpose: which fields to read comes from a spec (later from the catalog), not
//! from the code. The log is read one line at a time with a cap on the line length, so a huge
//! file or a huge line never fills the memory.

use crate::cost::{is_model, CostRule, Pricing, WindowCost};
use crate::daily::{DailyUse, Day, Share, Splitter};
use crate::extract::{count_at, instant_at, text_at, Count};
use crate::mark::mark;
use serde_json::Value;
use std::collections::HashSet;
use std::io::{self, BufRead};

const KEY_SEPARATOR: char = '\u{1f}';

#[derive(Debug, Clone)]
pub struct JsonlSpec {
    /// JSON Pointer of the instant of a row.
    pub time: String,
    /// JSON Pointers of the numbers that are summed.
    pub tokens: Vec<String>,
    /// JSON Pointers whose values together identify a row; rows seen twice are counted once.
    /// A missing or null component preserves the row and increments `dedupe_missing`.
    pub dedupe: Vec<String>,
    /// Window lengths in seconds: `(now - length, now]`; zero is empty.
    /// Totals are reported in the same order.
    pub windows: Vec<u64>,
    /// Lines longer than this are skipped.
    pub max_line_bytes: usize,
    /// Most distinct keys remembered for the duplicate check.
    pub max_dedupe: usize,
    /// Most bytes those keys may take together; a key that does not fit is not remembered.
    pub max_dedupe_bytes: usize,
    /// How to price each row, when its cost is wanted.
    pub cost: Option<(CostRule, Pricing)>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct JsonlTotals {
    pub lines: u64,
    pub unreadable: u64,
    pub too_long: u64,
    pub no_usage: u64,
    pub no_time: u64,
    /// Usage rows later than the reference second; excluded before deduplication.
    pub future_time: u64,
    pub duplicates: u64,
    /// Eligible rows with an incomplete identity; uniqueness could not be established.
    pub dedupe_missing: u64,
    /// Rows counted without being remembered: a later copy of them would be counted again.
    pub dedupe_full: u64,
    pub counted: u64,
    /// Counted rows inside the longest window without one of the numbers: it was added as zero.
    pub missing_number: u64,
    /// The same for rows with something that is not a count in its place.
    pub invalid_number: u64,
    /// The input could not be read to the end (an I/O error); the totals are partial.
    pub read_error: bool,
    /// Tokens inside each window, in the order of `JsonlSpec::windows`.
    pub tokens_in_window: Vec<f64>,
    /// The same tokens split by pointer: `per_token[window][pointer]`, in spec order.
    pub per_token: Vec<Vec<f64>>,
    /// Counted rows that had each pointer, whatever their window: zero means it was never there.
    pub seen_per_token: Vec<u64>,
    /// The cost of each window; empty when it is not wanted.
    pub cost: Vec<WindowCost>,
}

/// Whether the identity of a row can be compared.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Identity {
    /// The spec asks for none.
    NotAsked,
    Incomplete,
    /// The mark of the identity and how long it was: the text itself is not kept.
    Key {
        mark: u128,
        bytes: usize,
    },
}

/// A row with something to add, reduced to what the sums need.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Event {
    pub(crate) instant: i64,
    pub(crate) identity: Identity,
    pub(crate) numbers: Vec<Count>,
    /// The model, when a cost is wanted and the row says it.
    pub(crate) model: Option<String>,
    /// The listed prices are for rows like this one.
    pub(crate) listed: bool,
}

impl Event {
    /// The model whose listed prices are the ones of this row.
    fn priced_model(&self) -> Option<&str> {
        self.model.as_deref().filter(|_| self.listed)
    }
}

/// What some lines hold, reduced to what the sums need: they can be added up again later, at
/// another time, without reading them again.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Digest {
    pub(crate) lines: u64,
    pub(crate) unreadable: u64,
    pub(crate) too_long: u64,
    pub(crate) no_usage: u64,
    pub(crate) no_time: u64,
    pub read_error: bool,
    pub(crate) events: Vec<Event>,
}

/// What came from one input. A last line without its end is kept apart: it may still be growing.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Digested {
    pub finished: Digest,
    /// Length of the finished lines, line ends included.
    pub finished_bytes: u64,
    pub unfinished: Digest,
}

struct Line {
    /// `None` when it was longer than allowed.
    text: Option<Vec<u8>>,
    finished: bool,
    bytes: u64,
}

impl Line {
    fn push(&mut self, bytes: &[u8], max: usize) {
        self.bytes += bytes.len() as u64;
        if let Some(text) = &mut self.text {
            text.extend_from_slice(bytes);
            if text.len() > max {
                self.text = None;
            }
        }
    }
}

/// The next line, or `None` at the end of the input. A line over `max` bytes is dropped as it
/// is read, so it never occupies more than `max` bytes of memory.
fn next_line<R: BufRead>(reader: &mut R, max: usize) -> io::Result<Option<Line>> {
    let mut line = Line {
        text: Some(Vec::new()),
        finished: false,
        bytes: 0,
    };
    loop {
        let chunk = reader.fill_buf()?;
        if chunk.is_empty() {
            return Ok((line.bytes > 0).then_some(line));
        }
        match chunk.iter().position(|&byte| byte == b'\n') {
            Some(end) => {
                line.push(&chunk[..end], max);
                line.bytes += 1;
                line.finished = true;
                reader.consume(end + 1);
                return Ok(Some(line));
            }
            None => {
                let length = chunk.len();
                line.push(chunk, max);
                reader.consume(length);
            }
        }
    }
}

fn identity_of(spec: &JsonlSpec, row: &Value) -> Identity {
    if spec.dedupe.is_empty() {
        return Identity::NotAsked;
    }
    let parts: Option<Vec<String>> = spec
        .dedupe
        .iter()
        .map(|pointer| {
            row.pointer(pointer)
                .filter(|value| !value.is_null())
                .map(Value::to_string)
        })
        .collect();
    parts.map_or(Identity::Incomplete, |parts| {
        let key = parts.join(&KEY_SEPARATOR.to_string());
        Identity::Key {
            mark: mark(key.as_bytes()),
            bytes: key.len(),
        }
    })
}

fn model_of(spec: &JsonlSpec, row: &Value) -> Option<String> {
    let (rule, _) = spec.cost.as_ref()?;
    text_at(row, &rule.model)
        .filter(|model| is_model(model))
        .map(str::to_string)
}

fn is_listed(spec: &JsonlSpec, row: &Value) -> bool {
    let only = spec.cost.as_ref().and_then(|(rule, _)| rule.only.as_ref());
    only.is_none_or(|only| only.wants(row))
}

impl Digest {
    /// How many rows it keeps in memory.
    pub fn len(&self) -> usize {
        self.events.len()
    }

    pub fn is_empty(&self) -> bool {
        self.events.is_empty()
    }

    /// The instant of the newest row.
    pub fn newest(&self) -> Option<i64> {
        self.events.iter().map(|event| event.instant).max()
    }

    /// True when it was read to the end and time alone cannot change what its rows are worth,
    /// apart from their age.
    pub fn is_settled(&self, now_unix: i64) -> bool {
        !self.read_error && self.events.iter().all(|event| event.instant <= now_unix)
    }

    /// Add what was read later from the same input.
    pub fn append(&mut self, later: Digest) {
        self.lines += later.lines;
        self.unreadable += later.unreadable;
        self.too_long += later.too_long;
        self.no_usage += later.no_usage;
        self.no_time += later.no_time;
        self.read_error |= later.read_error;
        self.events.extend(later.events);
    }

    fn row(&mut self, spec: &JsonlSpec, row: &Value) {
        let numbers: Vec<Count> = spec.tokens.iter().map(|p| count_at(row, p)).collect();
        if numbers.iter().all(|number| *number == Count::Missing) {
            self.no_usage += 1;
            return;
        }
        match instant_at(row, &spec.time) {
            None => self.no_time += 1,
            Some(instant) => self.events.push(Event {
                instant,
                identity: identity_of(spec, row),
                model: model_of(spec, row),
                listed: is_listed(spec, row),
                numbers,
            }),
        }
    }

    fn line(&mut self, spec: &JsonlSpec, line: &Line, show: &mut dyn FnMut(&Value, bool)) {
        let Some(bytes) = &line.text else {
            self.lines += 1;
            self.too_long += 1;
            return;
        };
        let text = bytes.trim_ascii();
        if text.is_empty() {
            return;
        }
        self.lines += 1;
        match serde_json::from_slice::<Value>(text) {
            Ok(row) => {
                show(&row, line.finished);
                self.row(spec, &row);
            }
            Err(_) => self.unreadable += 1,
        }
    }
}

/// Read one input to its end, or to the first I/O error, which is recorded. Every readable row is
/// also shown, with whether its line is finished, so that a log is read only once.
pub fn digest<R: BufRead>(
    mut reader: R,
    spec: &JsonlSpec,
    show: &mut dyn FnMut(&Value, bool),
) -> Digested {
    let mut digested = Digested::default();
    loop {
        match next_line(&mut reader, spec.max_line_bytes) {
            Ok(Some(line)) if line.finished => {
                digested.finished_bytes += line.bytes;
                digested.finished.line(spec, &line, show);
            }
            Ok(Some(line)) => digested.unfinished.line(spec, &line, show),
            Ok(None) => return digested,
            Err(_) => {
                digested.finished.read_error = true;
                return digested;
            }
        }
    }
}

/// Reads several inputs one after the other, sharing the duplicate memory and the totals.
pub struct Aggregator<'a> {
    spec: &'a JsonlSpec,
    now_unix: i64,
    seen: HashSet<u128>,
    seen_bytes: usize,
    totals: JsonlTotals,
    daily: Option<Splitter>,
}

impl<'a> Aggregator<'a> {
    pub fn new(spec: &'a JsonlSpec, now_unix: i64) -> Self {
        let totals = JsonlTotals {
            tokens_in_window: vec![0.0; spec.windows.len()],
            per_token: vec![vec![0.0; spec.tokens.len()]; spec.windows.len()],
            seen_per_token: vec![0; spec.tokens.len()],
            cost: match spec.cost {
                Some(_) => vec![WindowCost::default(); spec.windows.len()],
                None => Vec::new(),
            },
            ..JsonlTotals::default()
        };
        Self {
            spec,
            now_unix,
            seen: HashSet::new(),
            seen_bytes: 0,
            totals,
            daily: None,
        }
    }

    /// Also split the rows by these days, the first one first.
    pub fn by_day(mut self, days: &[Day], shares: Vec<Option<Share>>) -> Self {
        self.daily = Some(Splitter::new(days, shares));
        self
    }

    /// Read one input to its end (or to the first I/O error, which is recorded). One line at a
    /// time is added, so the rows are never all in memory.
    pub fn feed<R: BufRead>(&mut self, mut reader: R) {
        loop {
            let mut one = Digest::default();
            match next_line(&mut reader, self.spec.max_line_bytes) {
                Ok(Some(line)) => one.line(self.spec, &line, &mut |_, _| {}),
                Ok(None) => return,
                Err(_) => {
                    self.totals.read_error = true;
                    return;
                }
            }
            self.add(&one);
        }
    }

    /// Add lines that were read before.
    pub fn add(&mut self, digest: &Digest) {
        self.totals.lines += digest.lines;
        self.totals.unreadable += digest.unreadable;
        self.totals.too_long += digest.too_long;
        self.totals.no_usage += digest.no_usage;
        self.totals.no_time += digest.no_time;
        self.totals.read_error |= digest.read_error;
        digest.events.iter().for_each(|event| self.event(event));
    }

    /// Start a new space of identities, for logs where they are unique in one input only.
    pub fn forget_identities(&mut self) {
        self.seen.clear();
        self.seen_bytes = 0;
    }

    pub fn finish(self) -> JsonlTotals {
        self.totals
    }

    /// The totals and, when asked for, the use of each day.
    pub fn finish_with_days(self) -> (JsonlTotals, Option<DailyUse>) {
        (self.totals, self.daily.map(|daily| daily.found))
    }

    /// Remember a new key if both caps allow it.
    fn remember(&mut self, key: u128, length: usize) {
        let bytes = self.seen_bytes.saturating_add(length);
        if self.seen.len() < self.spec.max_dedupe && bytes <= self.spec.max_dedupe_bytes {
            self.seen_bytes = bytes;
            self.seen.insert(key);
        } else {
            self.totals.dedupe_full += 1;
        }
    }

    /// True when the row was already counted. Remembers new keys up to the caps.
    fn is_duplicate(&mut self, identity: &Identity) -> bool {
        let (key, length) = match identity {
            Identity::NotAsked => return false,
            Identity::Incomplete => {
                self.totals.dedupe_missing += 1;
                return false;
            }
            Identity::Key { mark, bytes } => (*mark, *bytes),
        };
        if self.seen.contains(&key) {
            self.totals.duplicates += 1;
            return true;
        }
        self.remember(key, length);
        false
    }

    /// Say which numbers of a row in some window are not there or cannot be added.
    fn report(&mut self, age: i128, numbers: &[Count]) {
        let longest = self.spec.windows.iter().max().copied().unwrap_or(0);
        if age < i128::from(longest) {
            self.totals.missing_number += u64::from(numbers.contains(&Count::Missing));
            self.totals.invalid_number += u64::from(numbers.contains(&Count::Invalid));
        }
    }

    fn add_to_windows(&mut self, age: i128, event: &Event, dollars: Option<f64>) {
        for index in 0..self.spec.windows.len() {
            if age >= i128::from(self.spec.windows[index]) {
                continue;
            }
            for (column, number) in event.numbers.iter().enumerate() {
                if let Count::Whole(value) = number {
                    self.totals.per_token[index][column] += value;
                    self.totals.tokens_in_window[index] += value;
                }
            }
            if let Some(cost) = self.totals.cost.get_mut(index) {
                cost.add(event.priced_model(), &event.numbers, dollars);
            }
        }
    }

    fn event(&mut self, event: &Event) {
        if event.instant > self.now_unix {
            self.totals.future_time += 1;
            return;
        }
        if self.is_duplicate(&event.identity) {
            return;
        }
        self.totals.counted += 1;
        for (seen, number) in self.totals.seen_per_token.iter_mut().zip(&event.numbers) {
            *seen += u64::from(matches!(number, Count::Whole(_)));
        }
        // Future rows were rejected already. Widen before subtracting so every u64
        // duration and every supported signed timestamp retain exact boundaries.
        let age = i128::from(self.now_unix) - i128::from(event.instant);
        self.report(age, &event.numbers);
        let pricing = self.spec.cost.as_ref().map(|(_, pricing)| pricing);
        let dollars = pricing.and_then(|p| p.dollars(event.priced_model(), &event.numbers));
        self.add_to_windows(age, event, dollars);
        if let Some(daily) = &mut self.daily {
            daily.add(
                event.instant,
                event.model.as_deref(),
                &event.numbers,
                dollars,
            );
        }
    }
}

pub fn aggregate<R: BufRead>(reader: R, spec: &JsonlSpec, now_unix: i64) -> JsonlTotals {
    let mut aggregator = Aggregator::new(spec, now_unix);
    aggregator.feed(reader);
    aggregator.finish()
}
