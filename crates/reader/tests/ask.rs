//! Asking the installed programs: what starts, what is accepted, and when they are asked again.

use monitor_core::plan::Choice;
use monitor_core::question::Question;
use monitor_reader::ask::{
    check, program_in, questions, start, Answers, AskError, Expect, Moments,
};
use monitor_reader::probe::SystemProbe;
use monitor_reader::reading::Preferences;
use serde_json::{json, Value};
use std::cell::RefCell;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;
use std::time::{Duration, Instant};

const EXE: &str = if cfg!(windows) { "demo.exe" } else { "demo" };

fn folder(name: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("monitor-ask-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&path);
    fs::create_dir_all(&path).unwrap();
    path
}

#[test]
fn an_answer_is_good_only_when_the_program_says_so_and_nothing_was_spent() {
    let claude = |state: &str, cost: Value| {
        let usage = json!({"response": {"subtype": state, "response": {"session": {"total_cost_usd": cost}}}});
        check(Question::ClaudeUsage, &json!([usage, {}]))
    };
    assert_eq!(claude("success", json!(0)), Ok(()));
    assert_eq!(claude("error", json!(0)), Err(AskError::BadAnswer));
    assert_eq!(claude("success", json!(null)), Err(AskError::BadAnswer));
    assert_eq!(claude("success", json!(0.07)), Err(AskError::Paid));
    let codex = |answer: Value| check(Question::CodexLimits, &json!([answer]));
    assert_eq!(codex(json!({"id": 2, "result": {}})), Ok(()));
    assert_eq!(
        codex(json!({"id": 2, "error": {}})),
        Err(AskError::BadAnswer)
    );
    let agy = |answer: Value| check(Question::AntigravityUsage, &answer);
    assert_eq!(agy(json!({"status": "SUCCESS", "num_turns": 0})), Ok(()));
    assert_eq!(
        agy(json!({"status": "ERROR", "num_turns": 0})),
        Err(AskError::BadAnswer)
    );
    assert_eq!(
        agy(json!({"status": "SUCCESS", "num_turns": 1})),
        Err(AskError::Paid)
    );
}

#[test]
fn the_program_is_a_file_of_a_folder_given_in_full() {
    let dir = folder("find");
    let dirs = [PathBuf::from("."), dir.clone()];
    assert_eq!(program_in(&dirs, "demo"), None);
    fs::write(dir.join("demo.cmd"), "").unwrap();
    let script = cfg!(windows).then(|| dir.join("demo.cmd"));
    assert_eq!(program_in(&dirs, "demo"), script);
    fs::write(dir.join(EXE), "").unwrap();
    assert_eq!(program_in(&dirs, "demo"), Some(dir.join(EXE)));
    fs::remove_dir_all(&dir).unwrap();
}

/// Not a test of its own: what the next test starts.
#[test]
fn helper() {
    match std::env::var("MONITOR_ASK_HELPER").as_deref() {
        Ok("whole") => eprintln!("noise"),
        Ok("dialog") => {
            let mut line = String::new();
            std::io::stdin().read_line(&mut line).unwrap();
            let heard = line.trim();
            println!("\nnot json\n{{\"id\":1}}\n{{\"id\":\"3\"}}\n{{\"id\":2,\"heard\":{heard}}}");
            // It ends only when nobody can ask any more.
            while std::io::stdin().read_line(&mut line).unwrap() > 0 {}
        }
        Ok("hang") => std::thread::sleep(Duration::from_secs(30)),
        _ => {}
    }
}

#[test]
fn a_program_is_heard_until_its_answer_and_never_for_too_long() {
    let run = |what: &str, expect: &Expect, limit: Duration| {
        let mut command = Command::new(std::env::current_exe().unwrap());
        command
            .args(["--exact", "helper", "--nocapture"])
            .env("MONITOR_ASK_HELPER", what);
        start(&mut command, expect, limit)
    };
    let long = Duration::from_secs(20);
    let begin = Instant::now();
    let dialog = Expect::Replies {
        say: "7\n",
        at: "/id",
        ids: &["2", "3"],
    };
    assert_eq!(
        run("dialog", &dialog, long),
        Ok(json!([{"id": 2, "heard": 7}, {"id": "3"}]))
    );
    // What a test prints is not one JSON document.
    assert_eq!(
        run("whole", &Expect::Document, long),
        Err(AskError::BadAnswer)
    );
    let short = Duration::from_millis(300);
    assert_eq!(run("hang", &dialog, short), Err(AskError::TooLong));
    assert!(begin.elapsed() < Duration::from_secs(15));
    let mut missing = Command::new(folder("missing").join(EXE));
    let missing = start(&mut missing, &Expect::Document, short);
    assert_eq!(missing, Err(AskError::NotStarted));
}

#[test]
fn only_an_ai_that_is_here_and_in_use_is_asked() {
    let home = folder("home");
    let catalog = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../catalog");
    let preferences = RefCell::new(Preferences::default());
    let asked = || {
        let probe = SystemProbe::with_inputs(home.clone(), Vec::new(), Vec::new());
        questions(&catalog, &probe, &preferences.borrow()).unwrap()
    };
    assert_eq!(asked(), []);
    for path in [".claude", ".codex", ".gemini/antigravity"] {
        fs::create_dir_all(home.join(path)).unwrap();
    }
    let ai = |name: &str, question| (name.to_string(), question);
    let all = [
        ai("antigravity", Question::AntigravityUsage),
        ai("claude", Question::ClaudeUsage),
        ai("openai", Question::CodexLimits),
    ];
    assert_eq!(asked(), all);
    let disabled = ("claude".to_string(), Choice::Disable);
    preferences.borrow_mut().choices.extend([disabled]);
    assert_eq!(asked(), [all[0].clone(), all[2].clone()]);
    fs::remove_dir_all(&home).unwrap();
}

/// Rounds of questions at the given minutes; the clock starts from zero.
struct Rounds {
    begin: Instant,
    answers: Answers,
    /// What is known of Claude.
    known: Moments,
}

impl Rounds {
    fn new() -> Self {
        Self {
            begin: Instant::now(),
            answers: Answers::default(),
            known: Moments::default(),
        }
    }

    /// Which questions were asked.
    fn at(
        &mut self,
        minute: u64,
        reply: &(dyn Fn(Question) -> Result<Value, AskError> + Sync),
    ) -> Vec<Question> {
        let wanted = [
            ("claude".to_string(), Question::ClaudeUsage),
            ("codex".to_string(), Question::CodexLimits),
        ];
        let asked = Mutex::new(Vec::new());
        let seconds = minute * 60;
        let now = self.begin + Duration::from_secs(seconds);
        let clock = || seconds as i64;
        self.answers.renew(
            &wanted,
            &HashMap::from([("claude".to_string(), self.known)]),
            now,
            &clock,
            &|question| {
                asked.lock().unwrap().push(question);
                reply(question)
            },
        );
        let mut asked = asked.into_inner().unwrap();
        asked.sort_by_key(|question| *question != Question::ClaudeUsage);
        asked
    }

    fn known(&self, question: Question) -> Option<(i64, Value)> {
        let answer = self.answers.given().get(&question);
        answer.map(|answer| (answer.at, answer.document.clone()))
    }
}

use Question::{ClaudeUsage, CodexLimits};

#[test]
fn a_good_answer_stays_after_a_failure_and_a_paid_one_is_the_last() {
    let mut rounds = Rounds::new();
    let paid = |question| match question {
        ClaudeUsage => Err(AskError::Paid),
        _ => Ok(json!(1)),
    };
    let claude = ("claude".to_string(), AskError::Paid);
    let good = Some((0, json!(1)));
    assert_eq!(rounds.at(0, &paid), [ClaudeUsage, CodexLimits]);
    assert_eq!(rounds.answers.failed(), std::slice::from_ref(&claude));
    // Too early: nobody is asked, and what is known stays.
    assert_eq!(rounds.at(4, &paid), []);
    assert_eq!(rounds.answers.failed(), std::slice::from_ref(&claude));
    assert_eq!(rounds.at(99, &|_| Err(AskError::TooLong)), [CodexLimits]);
    let codex = ("codex".to_string(), AskError::TooLong);
    assert_eq!(rounds.answers.failed(), [claude, codex]);
    assert_eq!(rounds.known(CodexLimits), good);
}

#[test]
fn claude_is_asked_only_after_it_was_used_and_every_15_minutes_at_most() {
    let mut rounds = Rounds::new();
    let mut asked = |minute, used: Option<i64>| {
        rounds.known.used = used.map(|used| used * 60);
        rounds.at(minute, &|_| Ok(json!(1)))
    };
    assert_eq!(asked(0, None), [ClaudeUsage, CodexLimits]);
    assert_eq!(asked(14, Some(4)), [CodexLimits]);
    assert!(asked(15, Some(4)).contains(&ClaudeUsage));
    // Not used after the last question: its limits have not moved, however long it takes.
    assert_eq!(asked(600, Some(4)), [CodexLimits]);
    assert!(asked(601, Some(601)).contains(&ClaudeUsage));
}

#[test]
fn a_window_that_has_reset_is_asked_about_at_once_and_only_once() {
    let mut rounds = Rounds::new();
    let good = |_| Ok(json!(1));
    assert!(rounds.at(0, &good).contains(&ClaudeUsage));
    // Nobody uses it: nothing is asked until its window ends.
    assert!(!rounds.at(100, &good).contains(&ClaudeUsage));
    rounds.known.reset = Some(300 * 60);
    assert!(rounds.at(302, &good).contains(&ClaudeUsage));
    assert!(!rounds.at(303, &good).contains(&ClaudeUsage));
    assert!(!rounds.at(590, &good).contains(&ClaudeUsage));
    // The next one ends a minute after a question for a use: no need to wait the usual pace.
    rounds.known.used = Some(595 * 60);
    assert!(rounds.at(599, &good).contains(&ClaudeUsage));
    rounds.known.reset = Some(600 * 60);
    assert!(rounds.at(601, &good).contains(&ClaudeUsage));
    // A service that refuses is left alone also after a reset.
    rounds.known.reset = Some(900 * 60);
    let refused = json!([{"response": {"response": {"rate_limits_available": true}}}, {}]);
    assert!(rounds
        .at(901, &|_| Ok(refused.clone()))
        .contains(&ClaudeUsage));
    rounds.known.reset = Some(950 * 60);
    assert!(!rounds.at(951, &good).contains(&ClaudeUsage));
    assert!(rounds.at(1081, &good).contains(&ClaudeUsage));
}

#[test]
fn a_use_whose_question_had_no_answer_is_asked_again() {
    let mut rounds = Rounds::new();
    rounds.at(0, &|_| Err(AskError::TooLong));
    assert!(!rounds.at(14, &|_| Ok(json!(1))).contains(&ClaudeUsage));
    assert!(rounds.at(15, &|_| Ok(json!(1))).contains(&ClaudeUsage));
    assert!(!rounds.at(99, &|_| Ok(json!(1))).contains(&ClaudeUsage));
}

#[test]
fn a_service_that_refuses_is_left_alone_and_the_last_limits_stay() {
    let usage = |limits: Value| json!([{"response": {"response": {"rate_limits_available": true, "rate_limits": limits}}}, {}]);
    let mut rounds = Rounds::new();
    rounds.known.used = Some(i64::MAX);
    let good = |_| Ok(usage(json!({"five_hour": {}})));
    let empty = |_| Ok(usage(Value::Null));
    rounds.at(0, &good);
    assert!(rounds.at(15, &empty).contains(&ClaudeUsage));
    assert_eq!(
        rounds.answers.failed(),
        [("claude".to_string(), AskError::Refused)]
    );
    assert_eq!(
        rounds.known(ClaudeUsage),
        Some((0, usage(json!({"five_hour": {}}))))
    );
    // In use, but refused: three hours of silence, and then the usual pace once an answer is good.
    assert!(!rounds.at(194, &good).contains(&ClaudeUsage));
    assert!(rounds.at(195, &good).contains(&ClaudeUsage));
    assert_eq!(rounds.answers.failed(), []);
    assert!(rounds.at(210, &good).contains(&ClaudeUsage));
    // Refused from the start: the rest of the answer, such as the plan, is still good.
    let mut rounds = Rounds::new();
    rounds.at(0, &empty);
    assert!(rounds.known(ClaudeUsage).is_some());
}

#[test]
fn limits_the_program_writes_by_itself_take_the_place_of_a_question() {
    let mut rounds = Rounds::new();
    let refused = json!([{"response": {"response": {"rate_limits_available": true}}}, {}]);
    let refuse = |_| Ok(refused.clone());
    let good = |_| Ok(json!(1));
    rounds.at(0, &refuse);
    assert_eq!(rounds.answers.failed().len(), 1);
    // Told while the service refuses: there is no problem any more, and no reason to ask.
    for minute in [5, 60, 200, 900] {
        rounds.known.used = Some(minute as i64 * 60 - 1);
        rounds.known.told = Some(minute as i64 * 60);
        assert!(!rounds.at(minute, &good).contains(&ClaudeUsage));
        assert_eq!(rounds.answers.failed(), []);
    }
    // Used by a session that tells nothing: asked again at the usual pace.
    rounds.known.used = Some(904 * 60);
    assert!(!rounds.at(914, &good).contains(&ClaudeUsage));
    assert!(rounds.at(915, &good).contains(&ClaudeUsage));
    // A window ends at rest: asked about once, as always.
    rounds.known.reset = Some(1_000 * 60);
    assert!(rounds.at(1_001, &good).contains(&ClaudeUsage));
    assert!(!rounds.at(1_002, &good).contains(&ClaudeUsage));
}

#[test]
fn another_way_is_needed_after_a_refusal_or_after_lasting_trouble() {
    let mut rounds = Rounds::new();
    let refused = json!([{"response": {"response": {"rate_limits_available": true}}}, {}]);
    let reply = |question| match question {
        ClaudeUsage => Ok(refused.clone()),
        _ => Err(AskError::TooLong),
    };
    rounds.at(0, &reply);
    assert_eq!(rounds.answers.need(ClaudeUsage), Some(1));
    assert_eq!(rounds.answers.need(CodexLimits), None);
    rounds.at(5, &reply);
    assert_eq!(rounds.answers.need(CodexLimits), None);
    rounds.at(10, &reply);
    assert_eq!(rounds.answers.need(CodexLimits), Some(3));
    rounds.at(15, &|_| Ok(json!(1)));
    assert_eq!(rounds.answers.need(CodexLimits), None);
    // A second refusal is told from the first one.
    rounds.at(180, &reply);
    assert_eq!(rounds.answers.need(ClaudeUsage), Some(2));
    // Without its program there is no other way either.
    rounds.at(360, &|_| Err(AskError::NoProgram));
    assert_eq!(rounds.answers.need(ClaudeUsage), None);
}

#[test]
fn a_restart_is_no_reason_to_ask_who_has_just_told() {
    let good = |_| Ok(json!(1));
    let start = |minute: u64, used: Option<i64>, reset: Option<i64>| {
        let mut rounds = Rounds::new();
        let seconds = |minute: i64| minute * 60;
        rounds.known = Moments {
            used: used.map(seconds),
            reset: reset.map(seconds),
            told: Some(seconds(100)),
        };
        (rounds.at(minute, &good).contains(&ClaudeUsage), rounds)
    };
    assert!(!start(600, None, None).0, "not used since");
    assert!(!start(600, Some(99), Some(50)).0, "nothing is new");
    assert!(start(600, None, Some(300)).0, "a window has ended since");
    // Used by a session that tells nothing: the wait goes on from what was told.
    let (asked, mut rounds) = start(110, Some(105), None);
    assert!(!asked && !rounds.at(114, &good).contains(&ClaudeUsage));
    assert!(rounds.at(115, &good).contains(&ClaudeUsage));
}

#[test]
fn only_the_plan_and_the_size_of_the_context_are_kept_for_the_next_start() {
    let mut rounds = Rounds::new();
    assert_eq!(rounds.answers.to_saved(), None);
    let part = |inside: Value| json!({"response": {"response": inside}});
    let usage =
        json!({"subscription_type": "max", "rate_limits": {"five_hour": {}}, "session": "private"});
    let context = json!({"model": "m", "rawMaxTokens": 9, "files": ["private"]});
    rounds.at(1, &|_| {
        Ok(json!([part(usage.clone()), part(context.clone())]))
    });
    let saved = rounds.answers.to_saved().unwrap();
    let kept = json!({"at": 60, "plan": "max", "context": {"model": "m", "rawMaxTokens": 9}});
    assert_eq!(saved, kept);
    let mut next = Rounds::new();
    next.answers.restore(&saved);
    let document = json!([
        part(json!({"subscription_type": "max"})),
        part(kept["context"].clone())
    ]);
    assert_eq!(next.known(ClaudeUsage), Some((60, document)));
    assert_eq!(next.answers.to_saved(), Some(kept));
    // It says nothing of the limits, so who has not told them is still asked.
    assert!(next.at(2, &|_| Ok(json!(1))).contains(&ClaudeUsage));
    let mut none = Rounds::new();
    none.answers.restore(&Value::Null);
    assert_eq!(none.known(ClaudeUsage), None);
}
