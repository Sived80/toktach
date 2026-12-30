//! One front end reading this machine again and again.
//!
//! A session keeps what makes the next reading quick and polite: the logs already read, the last
//! answers of the installed programs and when each AI was last used here.

use crate::ask::{ask_installed, questions, Answer, Answers, AskError, Moments};
use crate::awake::awake_while;
use crate::entries::{load_entries, Loaded, Unusable};
use crate::files::{write_whole, DEFAULT_LIMITS};
use crate::journal::{state_of, Journal, Level};
use crate::kept::Kept;
use crate::link::{told_by_app, Offers, Wish};
use crate::locallog::LogAccess;
use crate::logcache::LogCache;
use crate::probe::{app_folders, home_folder, program_folders, SystemProbe};
use crate::reading::{read_catalog, read_models_again, AiReading, Attempt, Preferences};
use crate::report::{last_moments, one_account, only_app, snapshot_of, usage_of};
use crate::saved::Saved;
use monitor_core::daily::{last_days, Day};
use monitor_core::egress::{Egress, Transport};
use monitor_core::question::Question;
use monitor_core::route::RouteSpec;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// How many days to split the use by, how many minutes the clock is ahead of UTC, and whether to ask
/// the installed programs for their limits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Period {
    pub days: usize,
    pub utc_offset: i32,
    pub ask: bool,
}

pub fn now_unix() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs() as i64)
        .unwrap_or(0)
}

/// The access to the files of this user, now.
pub fn local_access(days: Vec<Day>, answers: HashMap<Question, Answer>) -> LogAccess {
    LogAccess {
        home: home_folder(),
        now_unix: now_unix(),
        limits: DEFAULT_LIMITS,
        days,
        answers,
    }
}

fn notes_of(found: &AiReading) -> Vec<String> {
    let ai = &found.plan.ai;
    let notes = found.attempts.iter().flat_map(|attempt| match attempt {
        Attempt::Read { notes, .. } => notes.as_slice(),
        Attempt::Skipped { .. } => &[],
    });
    notes
        .map(|(log, note)| format!("{ai} {log} {note}"))
        .collect()
}

/// The entries that can be used and, in words for who maintains the catalog, what went wrong: the
/// programs that gave no answer, the entries that cannot be used and what each log left out.
fn sort_out(
    entries: Vec<Result<AiReading, Unusable>>,
    failed: &[(String, AskError)],
) -> (Vec<AiReading>, Vec<String>) {
    let mut found = Vec::new();
    let mut problems: Vec<String> = failed
        .iter()
        .map(|(ai, error)| format!("{ai} ask={}", error.name()))
        .collect();
    for entry in entries {
        match entry {
            Ok(reading) => {
                problems.extend(notes_of(&reading));
                found.push(reading);
            }
            Err(why) => problems.push(why.to_string()),
        }
    }
    (found, problems)
}

/// A reading that takes longer than this is worth a word.
const SLOW: Duration = Duration::from_secs(20);
/// How often the time of a reading is looked at.
const PACE: Duration = Duration::from_secs(1);

#[derive(Debug, Default)]
pub struct Session {
    cache: LogCache,
    answers: Answers,
    /// What the last reading says of when to ask each program again.
    moments: HashMap<String, Moments>,
    /// What the last reading found, and the routes of the AIs that run on this machine.
    found: Vec<AiReading>,
    routes_here: Vec<RouteSpec>,
    /// Where the memory of the logs is written, when the front end wants it.
    saved: Option<Saved>,
    /// The other ways to the limits, when the front end offers them.
    offers: Option<Offers>,
    /// Every question there is for the AIs of this machine, also those the user does not want.
    asked: Vec<(String, Question)>,
    kept: Kept,
    has_read: bool,
    /// Where the part of the answers that is good for the next start is written.
    answers_file: Option<PathBuf>,
    /// Where what happens is written, when the front end wants it.
    journal: Option<Journal>,
}

/// The routes of the AIs that run on this machine.
fn routes_here(catalog: &Path) -> io::Result<Vec<RouteSpec>> {
    let entries = load_entries(catalog)?.into_iter();
    let here = entries.filter_map(|loaded| match loaded {
        Loaded::Entry(entry) if entry.local => Some(entry.routes),
        _ => None,
    });
    Ok(here.flatten().collect())
}

impl Session {
    /// A session that goes on from what the last one read, and writes it to this file.
    pub fn saved_at(file: PathBuf) -> Self {
        let answers_file = file.with_file_name("answers.json");
        let mut answers = Answers::default();
        // Without it the plan and the size of the context wait for the next question.
        let kept = std::fs::read(&answers_file).unwrap_or_default();
        answers.restore(&serde_json::from_slice(&kept).unwrap_or_default());
        let saved = Saved::at(file);
        Self {
            cache: saved.load(now_unix()),
            saved: Some(saved),
            answers,
            kept: Kept::at(answers_file.with_file_name("accounts.json")),
            answers_file: Some(answers_file),
            ..Self::default()
        }
    }

    /// Offer the other ways to the limits.
    pub fn with_offers(mut self, offers: Offers) -> Self {
        self.offers = Some(offers);
        self
    }

    /// Write what happens.
    pub fn with_journal(mut self, journal: Journal) -> Self {
        self.journal = Some(journal);
        self
    }

    fn say(&mut self, subject: &str, level: Level, state: String) {
        if let Some(journal) = &mut self.journal {
            journal.change(now_unix(), subject, (level, state));
        }
    }

    /// How the questions just asked went, and what was known when they were.
    fn say_answers(&self, heard: Vec<(Question, Duration)>) {
        let Some(journal) = &self.journal else {
            return;
        };
        let now = now_unix();
        let ago = |moment: Option<i64>| moment.map_or("?".to_string(), |at| (now - at).to_string());
        for (question, took) in heard {
            for (ai, _) in self.asked.iter().filter(|(_, one)| *one == question) {
                let known = self.moments.get(ai).copied().unwrap_or_default();
                let failed = self.answers.failed().iter().find(|(one, _)| one == ai);
                let (level, end) = match failed {
                    Some((_, error)) => (Level::Warning, error.name()),
                    None => (Level::Info, "answered"),
                };
                let text = format!(
                    "{ai} ask={end} took={}ms used={}s ago, told={}s ago",
                    took.as_millis(),
                    ago(known.used),
                    ago(known.told)
                );
                journal.note(now, level, &text);
            }
        }
    }

    /// Do what the user wants with the other way of an AI. The snapshot then says how it went.
    pub fn link(&mut self, ai: &str, wish: Wish) -> Value {
        let question = self.asked.iter().find(|(asked, _)| asked == ai);
        if let (Some((_, question)), Some(offers)) = (question, &mut self.offers) {
            offers.follow(*question, wish, self.answers.need(*question));
            self.note(Level::Info, format!("{ai} link wish={}", wish.name()));
            // Who takes a link back returns to the questions, as the dialog says.
            let asks = match wish {
                Wish::Ask | Wish::Disconnect => Some(true),
                Wish::Stop => Some(false),
                Wish::Connect | Wish::Later => None,
            };
            let kept = asks.map_or(Ok(()), |asks| self.kept.set_asks(ai, asks));
            self.say_kept(kept);
        }
        self.snapshot()
    }

    fn note(&self, level: Level, text: String) {
        if let Some(journal) = &self.journal {
            journal.note(now_unix(), level, &text);
        }
    }

    /// The choice holds until the program closes, and is then forgotten.
    fn say_kept(&self, kept: io::Result<()>) {
        if let Err(error) = kept {
            self.note(
                Level::Warning,
                format!("accounts not kept: {}", error.kind()),
            );
        }
    }

    fn used(&self, ai: &str) -> Option<i64> {
        self.moments.get(ai).and_then(|known| known.used)
    }

    /// Whether the program of this AI can be asked: the user can say no, or have linked it.
    fn asks(&self, ai: &str, question: Question) -> bool {
        let offers = self.offers.as_ref();
        self.kept.asks(ai)
            && offers.is_none_or(|offers| offers.leaves_asking(question, self.used(ai)))
    }

    fn snapshot(&mut self) -> Value {
        let now = now_unix();
        let kept = self.kept.see_accounts(&one_account(&self.found, now));
        self.say_kept(kept);
        // What went wrong with a question that is no longer asked is of no use.
        let asked = |ai: &str| self.asked.iter().find(|(asked, _)| asked == ai);
        let still = |ai: &str| asked(ai).is_none_or(|(_, question)| self.asks(ai, *question));
        let failed = self.answers.failed().iter();
        let failed: Vec<_> = failed.filter(|(ai, _)| still(ai)).cloned().collect();
        let mut snapshot = snapshot_of(&self.found, &failed, now, self.kept.one_account());
        let link_of = |ai: &str| {
            let (_, question) = asked(ai)?;
            let need = self.answers.need(*question);
            let offers = self.offers.as_ref()?;
            let link = offers.link_of(*question, need, self.used(ai), self.kept.asks(ai))?;
            let app_alone = self.found.iter().find(|one| one.plan.ai == ai);
            let app_alone = app_alone.is_some_and(|one| only_app(one, now));
            Some(if app_alone { told_by_app(link) } else { link })
        };
        for provider in snapshot["providers"].as_array_mut().into_iter().flatten() {
            if let Some(link) = provider["id"].as_str().and_then(link_of) {
                if link["way"] == "choice" && link["state"] == "off" {
                    provider["problem"] = json!("choose");
                }
                provider["link"] = link;
            }
        }
        for provider in snapshot["providers"].as_array().into_iter().flatten() {
            let (level, state) = state_of(provider);
            self.say(provider["id"].as_str().unwrap_or("?"), level, state);
        }
        snapshot
    }

    /// What an interface receives, `{"snapshot", "usage", "problems"}`. `usage` is null when no
    /// source knows the use of each day.
    pub fn read<T: Transport>(
        &mut self,
        catalog: &Path,
        preferences: &Preferences,
        period: &Period,
        make_egress: impl Fn(&RouteSpec) -> Egress<T>,
    ) -> io::Result<Value> {
        if let Some(journal) = &mut self.journal {
            journal.set_offset(period.utc_offset);
        }
        let work = || self.read_all(catalog, preferences, period, make_egress);
        let (read, took) = awake_while(PACE, work);
        let problems = match &read {
            Ok(read) => read["problems"].to_string(),
            Err(error) => format!("catalog {}", error.kind()),
        };
        self.say("problems", Level::Info, problems);
        if took > SLOW {
            let text = format!("reading took={}s", took.as_secs());
            if let Some(journal) = &self.journal {
                journal.note(now_unix(), Level::Warning, &text);
            }
        }
        read
    }

    fn read_all<T: Transport>(
        &mut self,
        catalog: &Path,
        preferences: &Preferences,
        period: &Period,
        make_egress: impl Fn(&RouteSpec) -> Egress<T>,
    ) -> io::Result<Value> {
        let probe = SystemProbe::new();
        if period.ask && !self.has_read {
            // Whom to ask depends on what is already written here.
            let access = local_access(Vec::new(), HashMap::new());
            let cache = &mut self.cache;
            let entries = read_catalog(catalog, &probe, preferences, &access, cache, &make_egress)?;
            self.moments = last_moments(&sort_out(entries, &[]).0, access.now_unix);
        }
        self.has_read = true;
        if period.ask {
            self.asked = questions(catalog, &probe, preferences)?;
            let wanted = self.asked.iter();
            let wanted: Vec<_> = wanted
                .filter(|(ai, question)| self.asks(ai, *question))
                .cloned()
                .collect();
            let (folders, apps) = (program_folders(), app_folders());
            let heard = Mutex::new(Vec::new());
            let ask = |question| {
                let begin = Instant::now();
                let answer = ask_installed(question, &folders, &apps);
                if let Ok(mut heard) = heard.lock() {
                    heard.push((question, begin.elapsed()));
                }
                answer
            };
            let now = Instant::now();
            self.answers
                .renew(&wanted, &self.moments, now, &now_unix, &ask);
            let heard = heard.into_inner().unwrap_or_default();
            if let (false, Some(file)) = (heard.is_empty(), &self.answers_file) {
                if let Some(kept) = self.answers.to_saved() {
                    // Only the next start would miss it.
                    let _ = write_whole(file, kept.to_string().as_bytes());
                }
            }
            self.say_answers(heard);
        }
        let days = last_days(now_unix(), period.days, period.utc_offset);
        let access = local_access(days, self.answers.given().clone());
        let cache = &mut self.cache;
        let entries = read_catalog(catalog, &probe, preferences, &access, cache, make_egress)?;
        let failed = self.answers.failed();
        let (found, mut problems) = sort_out(entries, failed);
        let written = self
            .saved
            .as_mut()
            .map_or(Ok(()), |saved| saved.follow(&self.cache, Instant::now()));
        // The logs were read all the same: only the next start will be slower.
        problems.extend(written.err().map(|why| format!("saved {}", why.kind())));
        self.moments = last_moments(&found, access.now_unix);
        self.routes_here = routes_here(catalog)?;
        let usage = usage_of(&found, &access.days);
        self.found = found;
        Ok(json!({"snapshot": self.snapshot(), "usage": usage, "problems": problems}))
    }

    /// Between two readings: which models are in memory on this machine, the one thing that changes
    /// by the second and costs nothing to ask. The new snapshot, or nothing when it is the same.
    pub fn glance<T: Transport>(
        &mut self,
        make_egress: impl Fn(&RouteSpec) -> Egress<T>,
    ) -> Option<Value> {
        let mut changed = false;
        for one in self.found.iter_mut().filter(|one| one.runs_here) {
            changed |= read_models_again(one, &self.routes_here, &make_egress);
        }
        changed.then(|| self.snapshot())
    }
}
