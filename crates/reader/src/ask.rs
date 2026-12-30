//! Asking the installed programs about their own account.
//!
//! Each program signs in by itself, as it always does: nothing of the account is read or sent from
//! here. Programs and arguments are written below; the catalog can only name a question. All are
//! asked at the same time, each one no more often than its `pace`.

use crate::entries::{load_entries, Loaded};
use crate::quiet::quiet;
use crate::reading::{plan_entry, Preferences};
use monitor_core::detect::Probe;
use monitor_core::question::Question;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// How long to wait before asking again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Pace {
    /// The AI was used here after the last question: its limits have moved.
    in_use: Duration,
    /// It was not; `None` when there is then nothing to ask.
    at_rest: Option<Duration>,
    /// Its service has refused.
    refused: Duration,
}

/// The service of Claude refuses who asks often, and counts together all the programs that ask. Asked
/// again at the end of the hour it wants, it refused every time; after three hours it answered. Its
/// limits only move when it is used or when a window ends, so it is asked only then.
const fn pace(question: Question) -> Pace {
    let (in_use, at_rest, refused) = match question {
        Question::ClaudeUsage => (15, None, 180),
        Question::CodexLimits | Question::AntigravityUsage => (5, Some(5), 5),
    };
    Pace {
        in_use: Duration::from_secs(in_use * 60),
        at_rest: match at_rest {
            Some(minutes) => Some(Duration::from_secs(minutes * 60)),
            None => None,
        },
        refused: Duration::from_secs(refused * 60),
    }
}

/// A program that starts for the first time in the day can take half a minute.
const LONGEST: Duration = Duration::from_secs(45);
const PAUSE: Duration = Duration::from_millis(20);
const MAX_ANSWER_BYTES: u64 = 1024 * 1024;
const MAX_SCRIPT_BYTES: u64 = 64 * 1024;
/// The program itself first, then the script a package manager leaves in its place.
const ENDINGS: &[&str] = if cfg!(windows) {
    &[".exe", ".cmd"]
} else {
    &[""]
};

/// Claude as its own front ends start it, to be told things by messages. No request is ever sent to
/// it, only questions about itself; hooks, tools and connections are off, and no conversation is
/// left behind.
const CLAUDE: [&str; 11] = [
    "-p",
    "--input-format=stream-json",
    "--output-format=stream-json",
    "--verbose",
    "--no-session-persistence",
    "--setting-sources=user",
    r#"--settings={"disableAllHooks":true}"#,
    "--strict-mcp-config",
    "--no-chrome",
    "--tools",
    "",
];
const CLAUDE_TALK: &str = concat!(
    r#"{"type":"control_request","request_id":"1","request":{"subtype":"initialize"}}"#,
    "\n",
    r#"{"type":"control_request","request_id":"2","request":{"subtype":"get_usage","skip_behaviors":true}}"#,
    "\n",
    r#"{"type":"control_request","request_id":"3","request":{"subtype":"get_context_usage"}}"#,
    "\n"
);
/// One line for each message; the second one has no reply.
const CODEX_TALK: &str = concat!(
    r#"{"id":1,"method":"initialize","params":{"clientInfo":{"name":"toktach","version":"0.1"}}}"#,
    "\n",
    r#"{"method":"initialized"}"#,
    "\n",
    r#"{"id":2,"method":"account/rateLimits/read"}"#,
    "\n"
);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AskError {
    NoProgram,
    NotStarted,
    TooLong,
    BadAnswer,
    /// A model was used: this question is not asked again.
    Paid,
    /// The program answered, but its service gave no limits for now.
    Refused,
}

impl AskError {
    pub fn name(self) -> &'static str {
        match self {
            Self::NoProgram => "no_program",
            Self::NotStarted => "not_started",
            Self::TooLong => "too_long",
            Self::BadAnswer => "bad_answer",
            Self::Paid => "paid",
            Self::Refused => "refused",
        }
    }
}

/// What to say to a program and what its answer looks like.
#[derive(Debug, Clone, Copy)]
pub enum Expect<'a> {
    /// All that it prints is one JSON document.
    Document,
    /// One JSON document for each line; the answer is the list of those with these ids, in order.
    Replies {
        say: &'a str,
        /// Pointer to the id of a reply.
        at: &'a str,
        ids: &'a [&'a str],
    },
}

/// A script of a package manager starts a file of the package beside it: with that file gone, the
/// script is only a leftover.
pub fn is_leftover(script: &Path) -> bool {
    let is_script = script.extension().is_some_and(|ending| ending == "cmd");
    let small = script
        .metadata()
        .is_ok_and(|about| about.len() <= MAX_SCRIPT_BYTES);
    if !is_script || !small {
        return false;
    }
    let (Ok(text), Some(dir)) = (std::fs::read_to_string(script), script.parent()) else {
        return false;
    };
    let mut started = text
        .split('"')
        .filter_map(|part| part.strip_prefix("%dp0%").or(part.strip_prefix("%~dp0")))
        .map(|part| part.trim_start_matches('\\').replace('\\', "/"))
        .filter(|part| part.starts_with("node_modules/"));
    started.any(|part| !dir.join(part).exists())
}

/// The program in one of the folders; a folder relative to the present one is never looked at.
pub fn program_in(dirs: &[PathBuf], name: &str) -> Option<PathBuf> {
    ENDINGS.iter().find_map(|ending| {
        let full = dirs.iter().filter(|dir| dir.is_absolute());
        full.map(|dir| dir.join(format!("{name}{ending}")))
            .find(|path| path.is_file() && !is_leftover(path))
    })
}

/// Stop the program and, where a script started it, what the script started.
fn stop(child: &mut Child) {
    #[cfg(windows)]
    let _ = quiet("taskkill")
        .args(["/T", "/F", "/PID", &child.id().to_string()])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    let _ = child.kill();
    let _ = child.wait();
}

/// Leave the program the time to end by itself, then stop it.
fn end(mut child: Child, until: Instant) {
    while Instant::now() < until {
        if !matches!(child.try_wait(), Ok(None)) {
            return;
        }
        std::thread::sleep(PAUSE);
    }
    stop(&mut child);
}

/// A reply with one of the ids, and its place among them.
fn reply_in(line: &[u8], at: &str, ids: &[String]) -> Option<(usize, Value)> {
    let reply: Value = serde_json::from_slice(line).ok()?;
    let id = match reply.pointer(at)? {
        Value::String(id) => id.clone(),
        id => id.to_string(),
    };
    let place = ids.iter().position(|wanted| *wanted == id)?;
    Some((place, reply))
}

/// The answer in what the program prints; `None` when it is not all there.
fn listen(output: impl Read, wanted: Option<(String, Vec<String>)>) -> Option<Value> {
    let mut output = BufReader::new(output.take(MAX_ANSWER_BYTES));
    let Some((at, ids)) = wanted else {
        let mut bytes = Vec::new();
        output.read_to_end(&mut bytes).ok()?;
        return serde_json::from_slice(&bytes).ok();
    };
    let mut replies = vec![None; ids.len()];
    let mut line = Vec::new();
    while replies.contains(&None) {
        line.clear();
        if output.read_until(b'\n', &mut line).ok()? == 0 {
            return None;
        }
        if let Some((place, reply)) = reply_in(&line, &at, &ids) {
            replies[place] = Some(reply);
        }
    }
    replies.into_iter().collect()
}

/// Start the program and return its answer, waiting no longer than the limit.
pub fn start(command: &mut Command, expect: &Expect, limit: Duration) -> Result<Value, AskError> {
    let until = Instant::now() + limit;
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| AskError::NotStarted)?;
    let (Some(output), Some(mut input)) = (child.stdout.take(), child.stdin.take()) else {
        stop(&mut child);
        return Err(AskError::NotStarted);
    };
    let (wanted, open) = match expect {
        Expect::Document => (None, None),
        Expect::Replies { say, at, ids } => {
            // A program that does not listen gives no answer either.
            let _ = input.write_all(say.as_bytes()).and_then(|()| input.flush());
            let ids = ids.iter().map(|id| id.to_string()).collect();
            (Some((at.to_string(), ids)), Some(input))
        }
    };
    let (send, receive) = mpsc::channel();
    std::thread::spawn(move || send.send(listen(output, wanted)));
    let answer = receive.recv_timeout(limit);
    // With nothing more to hear, the program ends by itself.
    drop(open);
    end(child, until);
    match answer {
        Ok(Some(answer)) => Ok(answer),
        Ok(None) => Err(AskError::BadAnswer),
        Err(_) => Err(AskError::TooLong),
    }
}

/// Good only when the program says that it worked and that no model was used.
pub fn check(question: Question, answer: &Value) -> Result<(), AskError> {
    let at = |pointer: &str| answer.pointer(pointer).unwrap_or(&Value::Null);
    let (good, spent) = match question {
        Question::ClaudeUsage => {
            let spent = at("/0/response/response/session/total_cost_usd");
            (at("/0/response/subtype") == "success", spent.as_f64())
        }
        // It has no model to use: only the server was started.
        Question::CodexLimits => (at("/0/result").is_object(), Some(0.0)),
        Question::AntigravityUsage => (at("/status") == "SUCCESS", at("/num_turns").as_f64()),
    };
    match spent {
        Some(spent) if spent > 0.0 => Err(AskError::Paid),
        Some(_) if good => Ok(()),
        _ => Err(AskError::BadAnswer),
    }
}

/// True when the account has limits and the answer comes without them.
fn is_refused(question: Question, answer: &Value) -> bool {
    let usage = "/0/response/response";
    let at = |key: &str| answer.pointer(&format!("{usage}/{key}"));
    question == Question::ClaudeUsage
        && at("rate_limits_available") == Some(&Value::Bool(true))
        && at("rate_limits").is_none_or(Value::is_null)
}

/// Ask the program found in the folders of the system or, without one, the copy an app keeps.
pub fn ask_installed(
    question: Question,
    dirs: &[PathBuf],
    apps: &[PathBuf],
) -> Result<Value, AskError> {
    let claude = Expect::Replies {
        say: CLAUDE_TALK,
        at: "/response/request_id",
        ids: &["2", "3"],
    };
    let codex = Expect::Replies {
        say: CODEX_TALK,
        at: "/id",
        ids: &["2"],
    };
    let (name, args, expect): (_, &[&str], _) = match question {
        Question::ClaudeUsage => ("claude", &CLAUDE, claude),
        Question::CodexLimits => ("codex", &["app-server"], codex),
        Question::AntigravityUsage => ("agy", &["usage", "--json"], Expect::Document),
    };
    let program = program_in(dirs, name).or_else(|| program_in(apps, name));
    let program = program.ok_or(AskError::NoProgram)?;
    let mut command = quiet(program);
    command
        .args(args)
        .current_dir(std::env::temp_dir())
        // Asking for the usage must not update the program.
        .env("AGY_CLI_DISABLE_AUTO_UPDATE", "true");
    let answer = start(&mut command, &expect, LONGEST)?;
    check(question, &answer).map(|()| answer)
}

/// Of an answer of Claude, what is still good after a restart and only the program says: the plan
/// and the size of the context. The rest, such as the limits and the session, is left out.
const PLAN: &str = "/0/response/response/subscription_type";
const CONTEXT: &str = "/1/response/response";
const CONTEXT_KEYS: [&str; 3] = ["model", "autoWindowAhead", "rawMaxTokens"];

/// What there is to ask: for each AI in use, the questions of its chosen route.
pub fn questions(
    dir: &Path,
    probe: &dyn Probe,
    preferences: &Preferences,
) -> io::Result<Vec<(String, Question)>> {
    let mut found = Vec::new();
    for loaded in load_entries(dir)? {
        let Loaded::Entry(entry) = loaded else {
            continue;
        };
        let chosen = plan_entry(&entry, probe, preferences).chosen;
        let mut routes = entry.routes.iter();
        let route = routes.find(|route| Some(&route.id) == chosen.as_ref() && route.automatic());
        let asked = route.into_iter().flat_map(|route| route.local.questions());
        found.extend(asked.map(|question| (entry.id.clone(), question)));
    }
    Ok(found)
}

/// What a program said, and when.
#[derive(Debug, Clone, PartialEq)]
pub struct Answer {
    pub at: i64,
    pub document: Value,
}

impl Answer {
    pub fn new(at: i64, document: Value) -> Self {
        Self { at, document }
    }
}

/// What is known of an AI, in seconds of the clock, that says when to ask its program again.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Moments {
    /// When it was last used here.
    pub used: Option<i64>,
    /// When a window of its limits ended, while the new numbers are not known.
    pub reset: Option<i64>,
    /// When its limits were last told, by an answer or by what its program writes by itself.
    pub told: Option<i64>,
}

/// The last time a question was asked.
#[derive(Debug, Clone, Copy)]
struct Asked {
    when: Instant,
    /// The same moment, in seconds of the clock.
    at: i64,
    failed: Option<AskError>,
    /// How many times in a row it had no good answer.
    failures: u32,
}

/// So many failures in a row are not a moment of trouble.
const LASTING: u32 = 3;

impl Asked {
    /// The question does not work and will not soon: the failures so far, when it is so.
    fn need(&self) -> Option<u32> {
        let lasting = match self.failed? {
            // Another way needs the program too.
            AskError::NoProgram | AskError::NotStarted => false,
            AskError::Refused | AskError::Paid => true,
            AskError::TooLong | AskError::BadAnswer => self.failures >= LASTING,
        };
        lasting.then_some(self.failures)
    }

    /// After a reset nothing is known, so a good answer is asked for at once: it happens a few times
    /// a day.
    fn is_due(&self, question: Question, known: Moments, now: Instant) -> bool {
        let pace = pace(question);
        let since = |moment: Option<i64>| moment.is_some_and(|moment| moment >= self.at);
        let wait = match self.failed {
            Some(AskError::Paid) => return false,
            Some(AskError::Refused) => pace.refused,
            Some(_) => pace.in_use,
            None if since(known.reset) => return true,
            None if since(known.used) => pace.in_use,
            None => match pace.at_rest {
                Some(wait) => wait,
                None => return false,
            },
        };
        now.saturating_duration_since(self.when) >= wait
    }
}

/// The last good answer to each question, kept from one reading to the next.
#[derive(Debug, Default)]
pub struct Answers {
    asked: HashMap<Question, Asked>,
    given: HashMap<Question, Answer>,
    failed: Vec<(String, AskError)>,
}

impl Answers {
    pub fn given(&self) -> &HashMap<Question, Answer> {
        &self.given
    }

    /// What to write for the next start; nothing before Claude has answered.
    pub fn to_saved(&self) -> Option<Value> {
        let answer = self.given.get(&Question::ClaudeUsage)?;
        let at = |pointer: &str| answer.document.pointer(pointer).cloned();
        let context = CONTEXT_KEYS.map(|key| (key.to_string(), at(&format!("{CONTEXT}/{key}"))));
        let context: serde_json::Map<_, _> = context
            .into_iter()
            .filter_map(|(key, value)| Some((key, value?)))
            .collect();
        Some(json!({"at": answer.at, "plan": at(PLAN), "context": context}))
    }

    /// Go on from what the last start wrote. It is not a question that was asked.
    pub fn restore(&mut self, saved: &Value) {
        let Some(at) = saved["at"].as_i64() else {
            return;
        };
        let part = |inside: Value| json!({"response": {"response": inside}});
        let document = json!([
            part(json!({"subscription_type": saved["plan"]})),
            part(saved["context"].clone())
        ]);
        let answer = Answer::new(at, document);
        self.given.entry(Question::ClaudeUsage).or_insert(answer);
    }

    /// How many times in a row a question that does not work has failed; `None` while it works.
    pub fn need(&self, question: Question) -> Option<u32> {
        self.asked.get(&question)?.need()
    }

    /// The AIs whose last question had no good answer.
    pub fn failed(&self) -> &[(String, AskError)] {
        &self.failed
    }

    /// Keep an answer. One without the limits never takes the place of one that had them.
    fn keep(&mut self, question: Question, answer: Result<Answer, AskError>) -> Option<AskError> {
        match answer {
            Ok(answer) if is_refused(question, &answer.document) => {
                self.given.entry(question).or_insert(answer);
                Some(AskError::Refused)
            }
            Ok(answer) => {
                self.given.insert(question, answer);
                None
            }
            Err(error) => Some(error),
        }
    }

    /// Limits that a program wrote by itself after the last question are as good as an answer to
    /// it, also when that question was refused. A program that is asked often and answers is asked
    /// all the same. At the start they stand for a question asked when they were written, so that a
    /// restart is no reason to ask.
    fn hear(&mut self, question: Question, told: Option<i64>, now: Instant, present: i64) {
        let Some(told) = told else {
            return;
        };
        let sparing = pace(question).at_rest.is_none();
        if sparing && !self.asked.contains_key(&question) {
            let age = Duration::from_secs(u64::try_from(present - told).unwrap_or(0));
            let first = Asked {
                when: now.checked_sub(age).unwrap_or(now),
                at: told,
                failed: None,
                failures: 0,
            };
            self.asked.insert(question, first);
            return;
        }
        let answered = self.given.get(&question).map(|answer| answer.at);
        let Some(asked) = self.asked.get_mut(&question) else {
            return;
        };
        let news = told > asked.at && answered.is_none_or(|answered| told > answered);
        let useful = asked.failed.is_some() || sparing;
        if news && useful && asked.failed != Some(AskError::Paid) {
            *asked = Asked {
                when: now,
                at: told,
                failed: None,
                failures: 0,
            };
        }
    }

    /// Ask at the same time everything it is time to ask. `known` is what the last reading says of
    /// each AI; `clock` gives the present second, read before and after each question.
    pub fn renew(
        &mut self,
        wanted: &[(String, Question)],
        known: &HashMap<String, Moments>,
        now: Instant,
        clock: &(dyn Fn() -> i64 + Sync),
        ask: &(dyn Fn(Question) -> Result<Value, AskError> + Sync),
    ) {
        let at = clock();
        let known = |ai: &String| known.get(ai).copied().unwrap_or_default();
        for (ai, question) in wanted {
            self.hear(*question, known(ai).told, now, at);
        }
        let is_due = |(ai, question): &&(String, Question)| {
            let asked = self.asked.get(question);
            asked.is_none_or(|asked| asked.is_due(*question, known(ai), now))
        };
        let due: Vec<Question> = wanted.iter().filter(is_due).map(|(_, one)| *one).collect();
        let heard: Vec<_> = std::thread::scope(|scope| {
            let asking: Vec<_> = due
                .into_iter()
                .map(|question| {
                    let answer = move || ask(question).map(|found| Answer::new(clock(), found));
                    (question, scope.spawn(answer))
                })
                .collect();
            let heard = asking.into_iter().map(|(question, answer)| {
                (question, answer.join().unwrap_or(Err(AskError::BadAnswer)))
            });
            heard.collect()
        });
        for (question, answer) in heard {
            let failed = self.keep(question, answer);
            let before = self.asked.get(&question).map_or(0, |asked| asked.failures);
            let asked = Asked {
                when: now,
                at,
                failed,
                failures: failed.map_or(0, |_| before + 1),
            };
            self.asked.insert(question, asked);
        }
        let failed = wanted.iter().filter_map(|(ai, question)| {
            let error = self.asked.get(question)?.failed?;
            Some((ai.clone(), error))
        });
        self.failed = failed.collect();
    }
}
