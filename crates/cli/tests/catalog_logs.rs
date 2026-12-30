//! The real catalog entries over synthetic logs in the layout of each program. Nothing is sent.

use monitor_cli::planning::parse_plan_args;
use monitor_cli::status::status;
use monitor_core::egress::{Egress, Limits, Request, Response, Transport, TransportError};
use monitor_core::fetch::route_policy;
use monitor_reader::files::DEFAULT_LIMITS;
use monitor_reader::locallog::LogAccess;
use monitor_reader::logcache::LogCache;
use monitor_reader::probe::SystemProbe;
use serde_json::{json, Value};
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

struct NoNetwork;

impl Transport for NoNetwork {
    fn send(&self, _request: &Request, _limits: &Limits) -> Result<Response, TransportError> {
        panic!("nothing may be sent");
    }
}

const SECRET: &str = "SENTINEL-private-text";
const HOUR: i64 = 3_600;

struct Home {
    root: PathBuf,
    now: i64,
}

impl Home {
    fn new(entry: &str) -> Self {
        let root =
            std::env::temp_dir().join(format!("monitor-real-{}-{entry}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("catalog")).unwrap();
        let file = format!("{entry}.json");
        let source = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../catalog")
            .join(&file);
        fs::copy(source, root.join("catalog").join(file)).unwrap();
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs() as i64;
        Self { root, now }
    }

    /// The time some seconds ago, as the programs write it.
    fn ago(&self, seconds: i64) -> String {
        let instant = self.now - seconds;
        let (mut year, mut days, clock) = (1970, instant / 86_400, instant % 86_400);
        let leap = |y: i64| (y % 4 == 0 && y % 100 != 0) || y % 400 == 0;
        while days >= 365 + i64::from(leap(year)) {
            days -= 365 + i64::from(leap(year));
            year += 1;
        }
        let february = 28 + i64::from(leap(year));
        let mut month = 1;
        for length in [31, february, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31] {
            if days < length {
                break;
            }
            days -= length;
            month += 1;
        }
        let (hour, minute, second) = (clock / 3_600, clock / 60 % 60, clock % 60);
        let day = days + 1;
        format!("{year}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}.500Z")
    }

    fn log(&self, path: &str, rows: &[Value]) {
        let path = self.root.join("home").join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let text: String = rows.iter().map(|row| format!("{row}\n")).collect();
        fs::write(path, text).unwrap();
    }

    fn status(&self) -> Vec<String> {
        let probe = SystemProbe::with_inputs(self.root.join("home"), vec![], vec![]);
        let args = parse_plan_args(&["--catalog".into(), "unused".into()]).unwrap();
        let logs = LogAccess {
            home: self.root.join("home"),
            now_unix: self.now,
            limits: DEFAULT_LIMITS,
            days: Vec::new(),
            answers: Default::default(),
        };
        let send = |route: &_| Egress::new(NoNetwork, route_policy(route, "monitor-test/1"));
        let lines = status(
            &self.root.join("catalog"),
            &probe,
            &args,
            &logs,
            &mut LogCache::default(),
            send,
        )
        .unwrap();
        assert!(!lines.join("\n").contains(SECRET), "{lines:?}");
        lines
    }
}

/// `<head> <name>_18000s=<value> estimated` for each name, then the same for seven days.
fn sums(head: &str, names: &[&str], short: &[u64], week: &[u64]) -> Vec<String> {
    let lines = |seconds: u64, values: &[u64]| -> Vec<String> {
        let pairs = names.iter().zip(values);
        pairs
            .map(|(name, value)| format!("{head} {name}_{seconds}s={value} estimated"))
            .collect()
    };
    [lines(18_000, short), lines(604_800, week)].concat()
}

/// The cost of both windows, whole and for the only model in them.
fn costs(head: &str, model: &str, short: &str, week: &str) -> Vec<String> {
    [("18000s", short), ("604800s", week)]
        .iter()
        .flat_map(|(window, usd)| {
            [String::new(), format!(".{model}")]
                .map(|part| format!("{head} cost_{window}{part}={usd} USD estimated"))
        })
        .collect()
}

#[test]
fn claude_logs_are_added_up_by_category() {
    let home = Home::new("claude");
    let answer = |age: i64, id: &str, tokens: [u64; 5]| {
        json!({"type": "assistant", "timestamp": home.ago(age), "requestId": format!("req-{id}"),
            "message": {"id": format!("msg-{id}"), "content": SECRET, "model": "claude-opus-5-6", "usage": {
                "input_tokens": tokens[0], "output_tokens": tokens[1],
                "cache_read_input_tokens": tokens[2], "cache_creation_input_tokens": tokens[3],
                "cache_creation": {"ephemeral_1h_input_tokens": tokens[4],
                    "ephemeral_5m_input_tokens": tokens[3] - tokens[4]},
                "service_tier": "standard", "speed": "standard"}}})
    };
    let user = json!({"type": "user", "timestamp": home.ago(70), "message": {"content": SECRET}});
    let first = answer(60, "a", [1_000, 20_000, 3_000_000, 400_000, 300_000]);
    home.log(
        ".claude/projects/one/s1.jsonl",
        &[user, first.clone(), first.clone()],
    );
    home.log(
        ".claude/projects/one/s1/agents/a1.jsonl",
        &[
            first,
            answer(30 * HOUR, "b", [2_000, 30_000, 4_000_000, 500_000, 500_000]),
        ],
    );
    let names = [
        "input",
        "output",
        "cache_read",
        "cache_write",
        "cache_write_1h",
    ];
    let head = "claude claude-local-logs";
    let mut expected = sums(
        &format!("{head} usage"),
        &names,
        &[1_000, 20_000, 3_000_000, 400_000, 300_000],
        &[3_000, 50_000, 7_000_000, 900_000, 800_000],
    );
    // 1,000 at 4, 20,000 at 20, 3,000,000 at 0.2, 100,000 at 5 and 300,000 at 8 are 3.904;
    // the older answer, with all its writes at 8, is 5.408.
    let usage = format!("{head} usage");
    expected.extend(costs(&usage, "claude-opus-5-6", "3.90", "9.31"));
    // Nothing was told by the extension.
    expected.push(format!("{head} told five_hour=absent"));
    expected.push(format!("{head} told seven_day=absent"));
    let added = [
        &expected[..],
        &[
            format!("{head} limits five_hour=absent"),
            format!("{head} limits seven_day=absent"),
        ],
    ]
    .concat();
    assert_eq!(home.status(), added);
    // The limits come from the file the program keeps for itself, next to private things.
    let window = |used: u64, left: i64| json!({"utilization": used, "resets_at": home.ago(-left), "x": SECRET});
    let state = json!({"account": {"email": SECRET}, "cachedUsageUtilization": {
        "fetchedAtMs": (home.now - 60) * 1_000 + 999, "accountUuid": SECRET,
        "utilization": {"five_hour": window(35, 900), "seven_day": window(12, 9_000), "seven_day_opus": null}}});
    home.log(".claude.json", &[state]);
    for (id, used, minutes, left) in [
        ("five_hour", 35, 300, 900),
        ("seven_day", 12, 10_080, 9_000),
    ] {
        expected.push(format!(
            "{head} limits {id}={used}% window_minutes={minutes} resets_at={} read_at={}",
            home.now + left,
            home.now - 60
        ));
    }
    assert_eq!(home.status(), expected);
}

#[test]
fn codex_logs_give_estimated_tokens_and_the_newest_main_limit() {
    let home = Home::new("openai");
    let response = |age: i64, id: &str, thousands: [u64; 5]| {
        let tokens = thousands.map(|value| value * 1_000);
        json!({"timestamp": home.ago(age), "type": "token_usage_record", "payload": {
            "response_id": id, "model": "gpt-6.1-sol", "usage": {
                "input_tokens": tokens[0], "cached_input_tokens": tokens[1],
                "cache_write_input_tokens": tokens[2], "output_tokens": tokens[3],
                "reasoning_output_tokens": tokens[4], "total_tokens": tokens[0] + tokens[3]},
            "thread_token_usage": {"input_tokens": 9_999, "output_tokens": 9_999}}})
    };
    // The summary of the same work in the same file: only its limits are used.
    let count = |age: i64, limits: Value| {
        json!({"timestamp": home.ago(age), "type": "event_msg", "payload": {"type": "token_count",
            "info": {
                "total_token_usage": {"total_tokens": 9_999},
                "last_token_usage": {"input_tokens": 9_999, "output_tokens": 9_999}},
            "rate_limits": limits}})
    };
    let limits = |id: &str, used: f64| {
        json!({"limit_id": id, "plan_type": "x",
            "primary": {"used_percent": used, "window_minutes": 300, "resets_at": home.now + 900},
            "secondary": {"used_percent": 15.0, "window_minutes": 10_080, "resets_at": home.now + 9_000}})
    };
    let message =
        json!({"timestamp": home.ago(500), "type": "response_item", "payload": {"text": SECRET}});
    home.log(
        ".codex/sessions/2026/12/27/a.jsonl",
        &[
            message,
            response(400, "r1", [100, 80, 10, 5, 2]),
            count(400, limits("codex", 40.0)),
            response(300, "r2", [300, 150, 0, 7, 0]),
            count(300, limits("codex", 41.5)),
            count(200, limits("premium", 99.0)),
        ],
    );
    // A session started from another one can repeat its responses.
    home.log(
        ".codex/sessions/2026/12/26/b.jsonl",
        &[
            response(400, "r1", [100, 80, 10, 5, 2]),
            response(30 * HOUR, "r3", [100, 80, 0, 5, 1]),
        ],
    );
    home.log(
        ".codex/archived_sessions/c.jsonl",
        &[
            response(HOUR, "r4", [10, 0, 0, 1, 0]),
            count(HOUR, limits("codex", 3.0)),
        ],
    );
    let names = [
        "input",
        "cached_input",
        "cache_write",
        "output",
        "reasoning",
    ];
    let head = "openai openai-codex-local-logs usage";
    let mut expected = sums(
        head,
        &names,
        &[400_000, 230_000, 10_000, 12_000, 2_000],
        &[500_000, 310_000, 10_000, 17_000, 3_000],
    );
    // The first is 0.103; the second has a long prompt, so all of it has the long rates: 0.735;
    // the older one is 0.098.
    expected.extend(costs(head, "gpt-6.1-sol", "0.84", "0.94"));
    for (slot, used, minutes, reset) in [
        ("primary", "41.5", 300, 900),
        ("secondary", "15", 10_080, 9_000),
    ] {
        expected.push(format!(
            "{head} {slot}={used}% window_minutes={minutes} resets_at={} read_at={}",
            home.now + reset,
            home.now - 300
        ));
    }
    let archived = "openai openai-codex-local-logs archived";
    let last = [10_000, 0, 0, 1_000, 0];
    expected.extend(sums(archived, &names, &last, &last));
    expected.extend(costs(archived, "gpt-6.1-sol", "0.03", "0.03"));
    assert_eq!(home.status(), expected);
}

#[test]
fn antigravity_reads_the_app_and_the_command_line_apart() {
    let home = Home::new("antigravity");
    let step = |age: i64, index: u64, tokens: [u64; 3]| {
        json!({"created_at": home.ago(age), "step_index": index, "type": "PLANNER_RESPONSE",
            "content": SECRET, "input_tokens": tokens[0], "output_tokens": tokens[1],
            "cache_read_tokens": tokens[2]})
    };
    let rows = [step(60, 1, [10, 1, 500]), step(50, 2, [20, 2, 600])];
    let logs = ".system_generated/logs";
    home.log(
        &format!(".gemini/antigravity/brain/c1/{logs}/transcript.jsonl"),
        &rows,
    );
    // The same steps are written again in other files, which must not be added.
    home.log(
        &format!(".gemini/antigravity/brain/c1/{logs}/transcript_full.jsonl"),
        &rows,
    );
    home.log(
        &format!(".gemini/antigravity/brain/c1/{logs}/chunks/transcript/1.jsonl"),
        &rows,
    );
    let other = [step(30 * HOUR, 1, [100, 10, 0])];
    home.log(
        &format!(".gemini/antigravity/brain/c2/{logs}/transcript.jsonl"),
        &other,
    );
    let agy = [step(40, 1, [7, 3, 0])];
    home.log(
        &format!(".gemini/antigravity-cli/brain/c3/{logs}/transcript.jsonl"),
        &agy,
    );
    let names = ["input", "cache_read", "output"];
    let head = "antigravity antigravity-local-logs";
    let app = sums(
        &format!("{head} app"),
        &names,
        &[30, 1_100, 3],
        &[130, 1_100, 13],
    );
    let cli = sums(&format!("{head} agy"), &names, &[7, 0, 3], &[7, 0, 3]);
    // Nothing was told by the status line.
    let told = ["five_hour", "seven_day"].map(|id| format!("{head} told {id}=absent"));
    assert_eq!(home.status(), [app, cli, told.to_vec()].concat());
}
