//! From the real catalog and synthetic logs to the data an interface receives.

use monitor_core::daily::last_days;
use monitor_core::egress::{Egress, Limits, Request, Response, Transport, TransportError};
use monitor_core::fetch::route_policy;
use monitor_core::question::Question;
use monitor_reader::ask::{Answer, AskError, Moments};
use monitor_reader::files::DEFAULT_LIMITS;
use monitor_reader::locallog::LogAccess;
use monitor_reader::logcache::LogCache;
use monitor_reader::probe::SystemProbe;
use monitor_reader::reading::{read_catalog, Preferences};
use monitor_reader::report::{last_moments, one_account, only_app, snapshot_of, usage_of};
use ruzstd::encoding::{compress_to_vec, CompressionLevel};
use serde_json::{json, Value};
use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

struct NoNetwork;

impl Transport for NoNetwork {
    fn send(&self, _: &Request, _: &Limits) -> Result<Response, TransportError> {
        panic!("nothing may be sent");
    }
}

const SECRET: &str = "SENTINEL-private-text";
const DAY: i64 = 86_400;

struct Home {
    root: PathBuf,
    now: i64,
    answers: HashMap<Question, Answer>,
    failed: Vec<(String, AskError)>,
    /// The AIs whose two accounts were seen to be one.
    one_account: BTreeSet<String>,
    /// What this reading says of it.
    seen: RefCell<Vec<(String, bool)>>,
    /// The AIs whose limits come only from their app.
    only_app: RefCell<Vec<String>>,
    /// What the last reading says of when to ask again.
    moments: RefCell<HashMap<String, Moments>>,
    /// Bytes of logs read by two readings, one after the other.
    bytes: RefCell<u64>,
}

impl Home {
    fn new(name: &str) -> Self {
        let root =
            std::env::temp_dir().join(format!("monitor-report-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("catalog")).unwrap();
        for entry in ["antigravity.json", "claude.json", "openai.json"] {
            let source = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../catalog");
            fs::copy(source.join(entry), root.join("catalog").join(entry)).unwrap();
        }
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
        Self {
            root,
            now: now.as_secs() as i64,
            answers: HashMap::new(),
            failed: Vec::new(),
            one_account: BTreeSet::new(),
            seen: RefCell::default(),
            only_app: RefCell::default(),
            moments: RefCell::default(),
            bytes: RefCell::default(),
        }
    }

    fn file(&self, path: &str, rows: &[Value]) {
        let path = self.root.join("home").join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let text: String = rows.iter().map(|row| format!("{row}\n")).collect();
        fs::write(path, text).unwrap();
    }

    /// What the program does with an old log: the last line has no end, to see that it counts.
    fn pack(&self, path: &str) {
        let path = self.root.join("home").join(path);
        let text = fs::read(&path).unwrap();
        let packed = compress_to_vec(text.trim_ascii_end(), CompressionLevel::Fastest);
        fs::write(path.with_extension("jsonl.zst"), packed).unwrap();
        fs::remove_file(path).unwrap();
    }

    fn claude(&self, id: u32, age: i64, model: &str) -> Value {
        json!({"timestamp": self.now - age, "requestId": id, "message": {
            "id": id, "content": SECRET, "model": model, "usage": {"speed": "standard",
            "input_tokens": 10, "output_tokens": 20, "cache_read_input_tokens": 300,
            "cache_creation_input_tokens": 40, "cache_creation": {"ephemeral_1h_input_tokens": 40}}}})
    }

    fn codex(&self, id: u32, age: i64) -> Value {
        json!({"timestamp": self.now - age, "payload": {"response_id": id, "model": "gpt-6.1-sol",
            "usage": {"input_tokens": 100, "cached_input_tokens": 60, "cache_write_input_tokens": 10,
                      "output_tokens": 30, "reasoning_output_tokens": 5}}})
    }

    fn codex_limits(&self, age: i64, resets_in: i64) -> Value {
        let limit = |used: f64, minutes: u64| json!({"used_percent": used, "window_minutes": minutes, "resets_at": self.now + resets_in});
        json!({"timestamp": self.now - age, "payload": {"rate_limits": {"limit_id": "codex",
            "primary": limit(12.5, 300), "secondary": limit(40.0, 10080)}}})
    }

    /// The snapshot and the record of use of the last days.
    fn read(&self, days: usize) -> (Value, Option<Value>) {
        let days = last_days(self.now, days, 0);
        let home = self.root.join("home");
        let access = LogAccess {
            home: home.clone(),
            now_unix: self.now,
            limits: DEFAULT_LIMITS,
            days: days.clone(),
            answers: self.answers.clone(),
        };
        let probe = SystemProbe::with_inputs(home, vec![], vec![]);
        let send = |route: &_| Egress::new(NoNetwork, route_policy(route, "test"));
        let (dir, mut cache) = (self.root.join("catalog"), LogCache::default());
        let mut read = || {
            let found = read_catalog(
                &dir,
                &probe,
                &Preferences::default(),
                &access,
                &mut cache,
                send,
            );
            let found: Vec<_> = found.unwrap().into_iter().map(Result::unwrap).collect();
            *self.moments.borrow_mut() = last_moments(&found, self.now);
            let app = found.iter().filter(|one| only_app(one, self.now));
            *self.only_app.borrow_mut() = app.map(|one| one.plan.ai.clone()).collect();
            let seen = one_account(&found, self.now).into_iter();
            *self.seen.borrow_mut() = seen.map(|(ai, one)| (ai.to_string(), one)).collect();
            (
                snapshot_of(&found, &self.failed, self.now, &self.one_account),
                usage_of(&found, &days),
            )
        };
        let first = read();
        assert_eq!(first, read(), "what the cache keeps gives the same");
        *self.bytes.borrow_mut() = cache.bytes_read;
        assert!(!format!("{first:?}").contains(SECRET));
        first
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn series<'a>(usage: &'a Value, model: &str) -> &'a Value {
    let all = usage["series"].as_array().unwrap();
    all.iter().find(|one| one["model"] == model).unwrap()
}

#[test]
fn limits_become_providers_with_short_names_in_the_order_of_the_catalog() {
    let home = Home::new("limits");
    home.file(".codex/sessions/a.jsonl", &[home.codex_limits(60, 3600)]);
    home.file(
        ".claude/projects/p/a.jsonl",
        &[home.claude(1, 60, "claude-opus-5-6")],
    );
    let (snapshot, _) = home.read(2);
    let [claude, openai] = &snapshot["providers"].as_array().unwrap()[..] else {
        panic!("{snapshot}");
    };
    assert_eq!(snapshot["version"], 1);
    assert_eq!(
        (&claude["id"], &claude["name"]),
        (&json!("claude"), &json!("Claude"))
    );
    assert_eq!(
        claude["state"], "unavailable",
        "its quota exists and is not known here"
    );
    assert_eq!(
        (&openai["name"], &openai["state"]),
        (&json!("OpenAI"), &json!("ready"))
    );
    assert_eq!(openai["readAt"], home.now - 60);
    assert_eq!(
        openai["limits"],
        json!([
            {"usedPercent": 12.5, "windowMinutes": 300, "resetsAt": home.now + 3600},
            {"usedPercent": 40.0, "windowMinutes": 10080, "resetsAt": home.now + 3600}
        ])
    );
}

#[test]
fn a_limit_that_has_reset_is_still_given_so_that_it_is_waited_for() {
    let home = Home::new("expired");
    home.file(".codex/sessions/a.jsonl", &[home.codex_limits(7200, -3600)]);
    let (snapshot, usage) = home.read(2);
    let openai = &snapshot["providers"][0];
    assert_eq!(
        (&openai["id"], &openai["state"]),
        (&json!("openai"), &json!("ready"))
    );
    assert_eq!(openai["limits"][0]["resetsAt"], home.now - 3600);
    assert_eq!(usage, None, "no use, no record");
}

#[test]
fn what_is_not_on_this_machine_is_not_there() {
    let home = Home::new("absent");
    let (snapshot, usage) = home.read(2);
    assert_eq!((snapshot["providers"].clone(), usage), (json!([]), None));
}

#[test]
fn use_becomes_a_record_by_day_and_model() {
    let home = Home::new("use");
    home.file(
        ".claude/projects/p/a.jsonl",
        &[
            home.claude(1, 0, "claude-opus-5-6"),
            home.claude(2, DAY, "claude-unknown"),
        ],
    );
    home.file(".codex/sessions/a.jsonl", &[home.codex(1, 0)]);
    home.file(".codex/archived_sessions/b.jsonl", &[home.codex(2, 0)]);
    let (_, usage) = home.read(30);
    let usage = usage.unwrap();
    assert_eq!(
        (&usage["version"], &usage["currency"]),
        (&json!(1), &json!("USD"))
    );
    assert_eq!(usage["pricesOn"], "2026-12-30");
    // How many dollars a euro is worth, with its day: who shows euros needs both.
    let euro = &usage["euro"];
    assert!((0.5..2.0).contains(&euro["dollars"].as_f64().unwrap()));
    assert_eq!(euro["on"].as_str().unwrap().len(), 10);
    assert_eq!(
        usage["days"].as_array().unwrap().len(),
        2,
        "from the first day known"
    );
    let opus = series(&usage, "claude-opus-5-6");
    assert_eq!(opus["provider"], "claude");
    assert_eq!(opus["input"], json!([0.0, 50.0]), "cache writes are input");
    assert_eq!(
        (&opus["output"], &opus["cached"]),
        (&json!([0.0, 20.0]), &json!([0.0, 300.0]))
    );
    let cost = opus["cost"][1].as_f64().unwrap();
    assert!((cost - 0.00082).abs() < 1e-9, "{cost}");
    let unknown = series(&usage, "claude-unknown");
    assert_eq!(
        (&unknown["cost"], &unknown["unpriced"]),
        (&json!([null, 0.0]), &json!([1, 0]))
    );
    let codex = series(&usage, "gpt-6.1-sol");
    assert_eq!(
        codex["input"],
        json!([null, 80.0]),
        "nothing is known before its first row"
    );
    assert_eq!(
        (&codex["cached"], &codex["output"]),
        (&json!([null, 120.0]), &json!([null, 60.0]))
    );
}

#[test]
fn an_older_log_says_that_the_empty_days_are_zero_and_a_log_not_read_that_they_are_unknown() {
    let home = Home::new("covered");
    home.file(".codex/sessions/a.jsonl", &[home.codex(1, 0)]);
    home.file(".codex/sessions/old.jsonl", &[]);
    let old = home.root.join("home/.codex/sessions/old.jsonl");
    let file = fs::File::options().write(true).open(old).unwrap();
    file.set_modified(SystemTime::now() - std::time::Duration::from_secs(90 * 86_400))
        .unwrap();
    let inputs = |home: &Home| series(&home.read(3).1.unwrap(), "gpt-6.1-sol")["input"].clone();
    assert_eq!(inputs(&home), json!([0.0, 0.0, 40.0]));
    home.file(".codex/sessions/b.jsonl.zst", &[json!(1)]);
    assert_eq!(inputs(&home), json!([null, null, 40.0]));
}

#[test]
fn a_log_counts_the_same_after_its_program_compressed_it_and_is_read_once() {
    let home = Home::new("packed");
    let path = ".codex/sessions/a.jsonl";
    home.file(
        path,
        &[
            home.codex(1, DAY),
            home.codex(2, 0),
            home.codex_limits(60, 3600),
        ],
    );
    let before = (home.read(2), *home.bytes.borrow());
    home.pack(path);
    assert_eq!((home.read(2), *home.bytes.borrow()), before);
    assert_eq!(
        series(&before.0 .1.unwrap(), "gpt-6.1-sol")["input"],
        json!([40.0, 40.0])
    );
}

#[test]
fn the_last_conversation_of_codex_and_its_plan_are_shown_and_those_of_a_helper_are_not() {
    let home = Home::new("context");
    let count = |age: i64, used: u64| {
        let mut row = home.codex_limits(age, 3600);
        row["payload"]["info"] =
            json!({"last_token_usage": {"total_tokens": used}, "model_context_window": 1000});
        row["payload"]["rate_limits"]["plan_type"] = json!("plus");
        row
    };
    let turn =
        json!({"timestamp": home.now - 60, "payload": {"model": "gpt-6.1-sol", "effort": "high"}});
    home.file(".codex/sessions/a.jsonl", &[turn, count(50, 380)]);
    let helper = json!({"timestamp": home.now - 40, "payload": {"source": {"subagent": {"x": 1}}}});
    home.file(".codex/sessions/b.jsonl", &[helper, count(30, 900)]);
    let (snapshot, _) = home.read(2);
    let openai = &snapshot["providers"][0];
    assert_eq!(
        openai["context"],
        json!({"usedPercent": 38.0, "model": "gpt-6.1-sol", "effort": "high"})
    );
    assert_eq!(openai["facts"], json!({"plan": "plus"}));
}

#[test]
fn a_fresh_answer_takes_the_place_of_the_same_limit_in_the_logs() {
    let mut home = Home::new("answer");
    home.file(".codex/sessions/a.jsonl", &[home.codex_limits(600, 3600)]);
    home.file(".gemini/antigravity-cli/settings.json", &[]);
    let limit = |used: u64, minutes: u64| json!({"usedPercent": used, "windowDurationMins": minutes, "resetsAt": home.now + 7200});
    let codex = json!([{"id": 2, "result": {"rateLimits": {"limitId": "codex", "planType": "plus",
        "primary": limit(5, 300), "secondary": null}}}]);
    let bucket = |id: &str, left: f64| json!({"id": id, "remaining_fraction": left, "reset_time": home.now + 900});
    let agy = json!({"command": {"data": {"groups": [
        {"buckets": [bucket("gemini-weekly", 0.75), bucket("gemini-5h", 1.0)]}]}}});
    let answers = [
        (Question::CodexLimits, codex),
        (Question::AntigravityUsage, agy),
    ];
    home.answers = answers
        .map(|(question, document)| (question, Answer::new(home.now - 5, document)))
        .into();
    let (snapshot, _) = home.read(2);
    let of = |id: &str| {
        let all = snapshot["providers"].as_array().unwrap();
        all.iter().find(|one| one["id"] == id).unwrap().clone()
    };
    let openai = of("openai");
    // The answer says nothing of the longer window: the logs still do, and are older.
    assert_eq!(
        openai["limits"],
        json!([
            {"usedPercent": 5.0, "windowMinutes": 300, "resetsAt": home.now + 7200},
            {"usedPercent": 40.0, "windowMinutes": 10080, "resetsAt": home.now + 3600},
        ])
    );
    assert_eq!(openai["readAt"], home.now - 600);
    assert_eq!(openai["facts"], json!({"plan": "plus"}));
    let antigravity = of("antigravity");
    assert_eq!(
        (&antigravity["state"], &antigravity["readAt"]),
        (&json!("ready"), &json!(home.now - 5))
    );
    assert_eq!(
        antigravity["limits"],
        json!([
            {"usedPercent": 0.0, "windowMinutes": 300, "resetsAt": home.now + 900},
            {"usedPercent": 25.0, "windowMinutes": 10080, "resetsAt": home.now + 900},
        ])
    );
}

#[test]
fn claude_gives_limits_plan_and_the_size_of_its_context() {
    let mut home = Home::new("claude-answer");
    home.file(
        ".claude/projects/a.jsonl",
        &[home.claude(1, 60, "claude-opus-5-6")],
    );
    let limit = |used: u64, left: i64| json!({"utilization": used, "resets_at": home.now + left});
    let usage = json!({"response": {"subtype": "success", "response": {"subscription_type": "pro",
        "rate_limits": {"five_hour": limit(44, 900), "seven_day": limit(24, 9_000)}}}});
    let context = json!({"response": {"response": {"model": "claude-opus-5-6", "autoWindowAhead": 700, "rawMaxTokens": 1000}}});
    let answer = Answer::new(home.now - 5, json!([usage, context]));
    home.answers = [(Question::ClaudeUsage, answer)].into();
    let (snapshot, _) = home.read(2);
    let claude = &snapshot["providers"][0];
    assert_eq!(claude["limits"][0]["usedPercent"], 44.0);
    assert_eq!(claude["limits"][1]["windowMinutes"], 10_080);
    assert_eq!(claude["facts"], json!({"plan": "pro"}));
    // 10 + 300 + 40 tokens of 700.
    assert_eq!(
        claude["context"],
        json!({"usedPercent": 50.0, "model": "claude-opus-5-6", "effort": null})
    );
}

#[test]
fn an_ai_without_its_limits_says_why() {
    let mut home = Home::new("why");
    home.file(".codex/sessions/a.jsonl", &[home.codex_limits(60, 3600)]);
    home.file(".claude/projects/p/a.jsonl", &[home.claude(1, 60, "x")]);
    let problems = |home: &Home| {
        let (snapshot, _) = home.read(1);
        let all = snapshot["providers"].as_array().unwrap().clone();
        let one = |id: &str| all.iter().find(|one| one["id"] == id).unwrap()["problem"].clone();
        (one("claude"), one("openai"))
    };
    assert_eq!(problems(&home), (json!("no_data"), Value::Null));
    let failed = |error| vec![("claude".to_string(), error), ("openai".to_string(), error)];
    // The limits of the second one are in its files: its program is not missed.
    home.failed = failed(AskError::NoProgram);
    assert_eq!(problems(&home), (json!("no_program"), Value::Null));
    // Once they have all reset, nothing else can bring new ones.
    home.file(".codex/sessions/a.jsonl", &[home.codex_limits(7200, -3600)]);
    assert_eq!(problems(&home).1, json!("no_program"));
    home.file(".codex/sessions/a.jsonl", &[home.codex_limits(60, 3600)]);
    for (error, name) in [
        (AskError::NotStarted, "broken_program"),
        (AskError::TooLong, "too_long"),
        (AskError::BadAnswer, "no_answer"),
        (AskError::Paid, "stopped"),
        (AskError::Refused, "refused"),
    ] {
        home.failed = failed(error);
        assert_eq!(problems(&home), (json!(name), json!(name)));
    }
}

#[test]
fn a_window_that_has_ended_says_when_and_one_not_begun_is_zero() {
    let mut home = Home::new("ended");
    let row = home.claude(1, 60, "claude-opus-5-6");
    home.file(".claude/projects/p/a.jsonl", &[row]);
    let answer = |at: i64, five: Value| {
        let limits = json!({"five_hour": five, "seven_day": {"utilization": 33, "resets_at": home.now + DAY}});
        let usage = json!({"response": {"response": {"rate_limits": limits}}});
        HashMap::from([(Question::ClaudeUsage, Answer::new(at, json!([usage, {}])))])
    };
    let ended = home.now - 600;
    let before = answer(
        home.now - 900,
        json!({"utilization": 19, "resets_at": ended}),
    );
    // Known to have ended only a minute later: the clock of the service can be a little behind.
    let just = answer(
        home.now - 900,
        json!({"utilization": 19, "resets_at": home.now - 30}),
    );
    let new = answer(home.now, json!({"utilization": 0, "resets_at": null}));
    let old = answer(
        home.now - 5 * 3600 - 90,
        json!({"utilization": 0, "resets_at": null}),
    );
    let mut five = |answers| {
        home.answers = answers;
        let (snapshot, _) = home.read(1);
        let providers = snapshot["providers"].as_array().unwrap();
        let claude = providers.iter().find(|one| one["id"] == "claude").unwrap();
        let resets = home.moments.borrow()["claude"].reset;
        (claude["limits"][0].clone(), resets)
    };
    let row = |used: f64, resets_at: Value| json!({"usedPercent": used, "windowMinutes": 300, "resetsAt": resets_at});
    let now = ended + 600;
    assert_eq!(five(before), (row(19.0, json!(ended)), Some(ended)));
    assert_eq!(five(just), (row(19.0, json!(now - 30)), None));
    assert_eq!(five(new), (row(0.0, Value::Null), None));
    // Nobody looked for a whole window: the zero is no longer known to be true.
    assert_eq!(five(old), (row(0.0, json!(now - 90)), Some(now - 90)));
}

#[test]
fn what_the_extension_writes_is_newer_than_the_last_answer_and_is_shown() {
    let home = Home::new("told");
    home.file(
        ".claude/projects/p/a.jsonl",
        &[home.claude(1, 60, "claude-opus-5-6")],
    );
    let limit = |used: f64, left: i64| json!({"percentUsed": used, "resetsAt": home.now + left});
    let at = (home.now - 30) * 1_000;
    home.file(
        ".toktach/claude-limits.json",
        &[json!({"at": at, "five_hour": limit(75.5, 900), "seven_day": limit(43.0, DAY)})],
    );
    let (snapshot, _) = home.read(1);
    let claude = &snapshot["providers"][0];
    assert_eq!(claude["limits"][0]["usedPercent"], 75.5);
    assert_eq!(claude["limits"][1]["usedPercent"], 43.0);
    assert_eq!(claude["readAt"], home.now - 30);
    let known = home.moments.borrow()["claude"];
    let expected = (Some(home.now - 60), None, Some(home.now - 30));
    assert_eq!((known.used, known.reset, known.told), expected);
}

impl Home {
    /// What the extension writes: used and left of the two windows, and the size of the context.
    fn told(&self, file: &str, age: i64, five: (f64, i64), seven: (f64, i64)) {
        let limit =
            |(used, left): (f64, i64)| json!({"percentUsed": used, "resetsAt": self.now + left});
        let context = json!({"model": "claude-opus-5-6", "window": 1000});
        let told = json!({"at": (self.now - age) * 1_000, "context": context,
            "five_hour": limit(five), "seven_day": limit(seven)});
        self.file(&format!(".toktach/{file}.json"), &[told]);
    }

    /// The history that the app of Claude keeps, in one of the folders it can be in.
    fn history(&self, folder: &str, samples: &[(i64, f64, f64)]) {
        let sample = |(age, five, seven): &(i64, f64, f64)| json!({"t": (self.now - age) * 1_000, "org": SECRET, "u": {"fh": five, "sd": seven}});
        let samples: Vec<Value> = samples.iter().map(sample).collect();
        let history = json!({"version": 2, "samples": samples});
        self.file(&format!("{folder}/plan-usage-history.json"), &[history]);
    }

    fn talk(&self, file: &str, age: i64, app: bool) {
        let mut row = self.claude(age as u32, age, "claude-opus-5-6");
        if app {
            row["entrypoint"] = json!("claude-desktop");
            row["message"]["usage"]["input_tokens"] = json!(160);
        }
        self.file(&format!(".claude/projects/p/{file}.jsonl"), &[row]);
    }
}

fn used(provider: &Value) -> Vec<f64> {
    let limits = provider["limits"].as_array().unwrap().iter();
    limits
        .map(|limit| limit["usedPercent"].as_f64().unwrap())
        .collect()
}

#[test]
fn two_accounts_have_their_own_limits_and_context_and_one_count_of_the_use() {
    let home = Home::new("two");
    home.talk("terminal", 90, false);
    home.talk("app", 30, true);
    home.told("claude-limits", 80, (12.0, 900), (63.0, DAY));
    home.told("claude-app-limits", 20, (71.0, 5_000), (38.0, 3 * DAY));
    let (snapshot, usage) = home.read(1);
    let providers = snapshot["providers"].as_array().unwrap();
    let [terminal, app] = &providers[..] else {
        panic!("{snapshot}");
    };
    let names = |one: &Value| json!([one["id"], one["family"], one["account"], one["name"]]);
    assert_eq!(
        names(terminal),
        json!(["claude", "claude", "terminal", "Claude"])
    );
    assert_eq!(names(app), json!(["claude-app", "claude", "app", "Claude"]));
    assert_eq!(
        [used(terminal), used(app)],
        [vec![12.0, 63.0], vec![71.0, 38.0]]
    );
    assert_eq!(
        [&terminal["readAt"], &app["readAt"]],
        [home.now - 80, home.now - 20]
    );
    // 350 and 500 tokens of 1000.
    assert_eq!(
        [
            &terminal["context"]["usedPercent"],
            &app["context"]["usedPercent"]
        ],
        [35.0, 50.0]
    );
    assert_eq!(usage.unwrap()["series"].as_array().unwrap().len(), 1);
    assert_eq!(*home.seen.borrow(), [("claude".to_string(), false)]);
    // When to ask the program of the terminal is not said by the app.
    let known = home.moments.borrow()["claude"];
    assert_eq!(
        (known.used, known.told),
        (Some(home.now - 90), Some(home.now - 80))
    );
}

#[test]
fn accounts_whose_windows_end_together_are_one_and_the_newest_numbers_count() {
    let mut home = Home::new("same");
    home.talk("terminal", 90, false);
    home.told("claude-limits", 80, (12.0, 900), (63.0, DAY));
    home.told("claude-app-limits", 20, (14.0, 901), (64.0, DAY));
    home.read(1);
    assert_eq!(*home.seen.borrow(), [("claude".to_string(), true)]);
    home.one_account.insert("claude".to_string());
    let one = |home: &Home| {
        let (snapshot, _) = home.read(1);
        let providers = snapshot["providers"].as_array().unwrap().clone();
        assert_eq!(providers.len(), 1, "{snapshot}");
        assert_eq!(providers[0]["account"], Value::Null);
        used(&providers[0])
    };
    assert_eq!(one(&home), [14.0, 64.0]);
    // After a reset that only the app has seen nothing says that they are two.
    home.told("claude-limits", 80, (12.0, -30), (63.0, DAY));
    home.told("claude-app-limits", 20, (3.0, 9_000), (64.0, DAY));
    assert_eq!(one(&home), [3.0, 64.0]);
    assert!(home.seen.borrow().is_empty());
}

#[test]
fn in_doubt_the_accounts_stay_apart() {
    let home = Home::new("doubt");
    home.talk("terminal", 90, false);
    // Only one window ends at the same time in both.
    home.told("claude-limits", 80, (12.0, -30), (63.0, DAY));
    home.told("claude-app-limits", 20, (3.0, 9_000), (64.0, DAY));
    let (snapshot, _) = home.read(1);
    assert_eq!(snapshot["providers"].as_array().unwrap().len(), 2);
    assert!(home.seen.borrow().is_empty());
}

#[test]
fn who_uses_only_the_app_has_one_row_and_no_trouble_with_the_terminal() {
    let mut home = Home::new("only-app");
    home.talk("app", 30, true);
    home.told("claude-app-limits", 20, (71.0, 5_000), (38.0, DAY));
    home.failed = vec![("claude".to_string(), AskError::NoProgram)];
    let (snapshot, _) = home.read(1);
    let providers = snapshot["providers"].as_array().unwrap();
    assert_eq!(providers.len(), 1);
    assert_eq!(used(&providers[0]), [71.0, 38.0]);
    assert_eq!(providers[0]["problem"], Value::Null);
    assert_eq!(providers[0]["context"]["usedPercent"], 50.0);
}

#[test]
fn an_app_not_used_for_a_whole_window_takes_no_row() {
    let home = Home::new("old-app");
    home.talk("terminal", 90, false);
    home.told("claude-limits", 80, (12.0, 900), (63.0, DAY));
    home.told("claude-app-limits", 8 * DAY, (71.0, -7 * DAY), (38.0, -DAY));
    let (snapshot, _) = home.read(1);
    let providers = snapshot["providers"].as_array().unwrap();
    assert_eq!(
        (providers.len(), used(&providers[0])),
        (1, vec![12.0, 63.0])
    );
}

const APP: &str = "AppData/Roaming/Claude";
const STORE_APP: &str = "AppData/Local/Packages/Claude_pzs8sxrjxfjjc/LocalCache/Roaming/Claude";

fn resets(provider: &Value) -> Vec<Value> {
    let limits = provider["limits"].as_array().unwrap().iter();
    limits.map(|limit| limit["resetsAt"].clone()).collect()
}

#[test]
fn who_has_only_the_app_sees_its_limits_without_any_link() {
    for folder in [APP, STORE_APP] {
        let mut home = Home::new(&format!("history-{}", folder.len()));
        home.history(folder, &[(4_000, 10.0, 60.0), (420, 34.0, 64.0)]);
        home.failed = vec![("claude".to_string(), AskError::NoProgram)];
        let (snapshot, _) = home.read(1);
        let providers = snapshot["providers"].as_array().unwrap();
        assert_eq!(providers.len(), 1, "{snapshot}");
        let one = &providers[0];
        assert_eq!(
            (&one["id"], &one["account"]),
            (&json!("claude"), &Value::Null)
        );
        assert_eq!(
            (used(one), resets(one)),
            (vec![34.0, 64.0], vec![Value::Null; 2])
        );
        assert_eq!(one["readAt"], home.now - 420);
        assert_eq!(one["problem"], Value::Null);
        assert_eq!(*home.only_app.borrow(), ["claude"]);
    }
}

#[test]
fn an_old_history_says_nothing_of_the_session_and_then_nothing_at_all() {
    let home = Home::new("history-old");
    home.history(APP, &[(6 * 3_600, 34.0, 64.0)]);
    let (snapshot, _) = home.read(1);
    let one = &snapshot["providers"][0];
    assert_eq!(resets(one), [json!(home.now - 3_600), Value::Null]);
    home.history(APP, &[(8 * DAY, 34.0, 64.0)]);
    let (snapshot, _) = home.read(1);
    assert_eq!(snapshot["providers"][0]["state"], "unavailable");
}

#[test]
fn the_linked_app_wins_over_its_history_until_it_is_much_older() {
    let home = Home::new("history-linked");
    home.talk("app", 30, true);
    home.history(APP, &[(60, 36.0, 64.0)]);
    let one = |age: i64| {
        home.told("claude-app-limits", age, (30.0, 5_000), (63.0, DAY));
        let (snapshot, _) = home.read(1);
        used(&snapshot["providers"][0])
    };
    assert_eq!(one(1_200), [30.0, 63.0], "it also says when they reset");
    assert_eq!(
        one(3_600),
        [36.0, 64.0],
        "the app was used outside Claude Code"
    );
}

#[test]
fn the_history_beside_the_terminal_is_a_second_row_until_they_are_seen_to_be_one() {
    let mut home = Home::new("history-two");
    home.talk("terminal", 90, false);
    let seen = |home: &Home, own: (f64, f64), app: (f64, f64), apart: i64| {
        home.told("claude-limits", 80, (own.0, 900), (own.1, DAY));
        home.history(APP, &[(80 + apart, app.0, app.1)]);
        let (snapshot, _) = home.read(1);
        assert!(home.only_app.borrow().is_empty());
        let seen = home.seen.borrow().first().map(|(_, one)| *one);
        (snapshot["providers"].as_array().unwrap().len(), seen)
    };
    // Numbers told at almost the same time, and not small ones that anybody can have.
    assert_eq!(
        seen(&home, (12.0, 63.0), (71.0, 38.0), 60),
        (2, Some(false))
    );
    assert_eq!(seen(&home, (12.0, 63.0), (13.0, 63.0), 60), (2, Some(true)));
    assert_eq!(seen(&home, (12.0, 63.0), (13.0, 63.0), 1_200), (2, None));
    assert_eq!(seen(&home, (0.0, 1.0), (0.0, 1.0), 60), (2, None));
    // The session can move in a few minutes, the week cannot.
    assert_eq!(seen(&home, (12.0, 63.0), (19.0, 64.0), 60), (2, None));
    home.one_account.insert("claude".to_string());
    assert_eq!(seen(&home, (12.0, 63.0), (13.0, 63.0), 60).0, 1);
}
