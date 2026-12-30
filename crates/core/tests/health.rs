use monitor_core::breaker::BreakerState;
use monitor_core::detect::{Evidence, EvidenceKind, Presence};
use monitor_core::egress::{EgressError, TransportError};
use monitor_core::fetch::{FetchError, ReadResult, RouteReading};
use monitor_core::health::{HealthBook, DEFAULT_PAUSE, DEFAULT_THRESHOLD};
use monitor_core::plan::{plan_ai, AiInput, Consents, Context, Health, Reason, State};
use monitor_core::recipe::{Outcome, Reading};
use monitor_core::route::{route_from_json, RouteSpec};
use serde_json::json;
use std::collections::HashMap;
use std::time::Duration;

fn secs(n: u64) -> Duration {
    Duration::from_secs(n)
}

fn book() -> HealthBook {
    HealthBook::new(3, secs(60))
}

fn fail(book: &mut HealthBook, route: &str, now: Duration) {
    book.record(route, false, now);
}

#[test]
fn the_defaults_are_three_failures_and_a_pause_of_sixty_seconds() {
    assert_eq!(DEFAULT_THRESHOLD, 3);
    assert_eq!(DEFAULT_PAUSE, secs(60));
}

#[test]
fn a_route_never_seen_is_usable() {
    let book = book();
    assert!(book.view(secs(0)).usable("nothing-yet"));
    assert_eq!(book.state("nothing-yet", secs(0)), BreakerState::Closed);
}

#[test]
fn three_failures_in_a_row_put_a_route_out_of_use() {
    let mut book = book();
    fail(&mut book, "a", secs(1));
    fail(&mut book, "a", secs(2));
    assert!(book.view(secs(3)).usable("a"));
    fail(&mut book, "a", secs(3));
    assert!(!book.view(secs(4)).usable("a"));
    assert_eq!(book.state("a", secs(4)), BreakerState::Open);
}

#[test]
fn a_success_clears_the_count_of_failures() {
    let mut book = book();
    fail(&mut book, "a", secs(1));
    fail(&mut book, "a", secs(2));
    book.record("a", true, secs(3));
    fail(&mut book, "a", secs(4));
    fail(&mut book, "a", secs(5));
    assert!(book.view(secs(6)).usable("a"));
}

#[test]
fn after_the_pause_the_route_may_be_tried_again_and_only_once() {
    let mut book = book();
    for at in 1..=3 {
        fail(&mut book, "a", secs(at));
    }
    assert!(!book.view(secs(62)).usable("a"));
    // The pause ends 60 s after the third failure.
    assert!(book.view(secs(63)).usable("a"));
    // Asking whether it is usable never spends the trial...
    assert!(book.view(secs(63)).usable("a"));
    assert_eq!(book.state("a", secs(63)), BreakerState::HalfOpen);
    // ...only the call that is really going to be made does.
    assert!(book.allow("a", secs(63)));
    assert!(!book.allow("a", secs(63)));
}

#[test]
fn a_failed_trial_opens_the_route_again_with_a_new_pause() {
    let mut book = book();
    for at in 1..=3 {
        fail(&mut book, "a", secs(at));
    }
    assert!(book.allow("a", secs(70)));
    fail(&mut book, "a", secs(70));
    assert!(!book.view(secs(100)).usable("a"));
    assert!(book.view(secs(130)).usable("a"));
}

#[test]
fn a_successful_trial_closes_the_route() {
    let mut book = book();
    for at in 1..=3 {
        fail(&mut book, "a", secs(at));
    }
    assert!(book.allow("a", secs(70)));
    book.record("a", true, secs(70));
    assert_eq!(book.state("a", secs(71)), BreakerState::Closed);
    assert!(book.allow("a", secs(71)));
    assert!(book.allow("a", secs(71)));
}

#[test]
fn routes_do_not_affect_each_other() {
    let mut book = book();
    for at in 1..=3 {
        fail(&mut book, "a", secs(at));
    }
    assert!(!book.view(secs(4)).usable("a"));
    assert!(book.view(secs(4)).usable("b"));
}

// ---------------------------------------------------------------- what a reading says

fn ok_result() -> ReadResult {
    ReadResult {
        path: "/ok".into(),
        outcome: Ok(Outcome {
            readings: vec![("n".into(), Reading::Number(0.0))],
            missing: vec!["other".into()],
            ..Outcome::default()
        }),
    }
}

/// The server answered, but none of the fields asked for was there.
fn empty_result() -> ReadResult {
    ReadResult {
        path: "/empty".into(),
        outcome: Ok(Outcome {
            readings: Vec::new(),
            missing: vec!["n".into()],
            ..Outcome::default()
        }),
    }
}

fn bad_result(error: FetchError) -> ReadResult {
    ReadResult {
        path: "/bad".into(),
        outcome: Err(error),
    }
}

fn reading(results: Vec<ReadResult>) -> RouteReading {
    RouteReading {
        route_id: "a".into(),
        results,
    }
}

#[test]
fn a_reading_with_every_read_failed_counts_as_one_failure() {
    let mut book = book();
    let timeout = FetchError::Egress(EgressError::Transport(TransportError::Timeout));
    let all_bad = reading(vec![
        bad_result(timeout),
        bad_result(FetchError::Status(503)),
    ]);
    for at in 1..=3 {
        book.record_reading(&all_bad, secs(at));
    }
    assert!(!book.view(secs(4)).usable("a"));
}

#[test]
fn a_reading_with_at_least_one_good_read_counts_as_a_success() {
    let mut book = book();
    fail(&mut book, "a", secs(1));
    fail(&mut book, "a", secs(2));
    let mixed = reading(vec![bad_result(FetchError::NotJson), ok_result()]);
    book.record_reading(&mixed, secs(3));
    fail(&mut book, "a", secs(4));
    assert!(book.view(secs(5)).usable("a"));
}

#[test]
fn answers_without_any_usable_value_put_a_route_out_of_use() {
    let mut book = book();
    let empty = reading(vec![empty_result()]);
    for at in 1..=3 {
        book.record_reading(&empty, secs(at));
    }
    assert!(!book.view(secs(4)).usable("a"));
}

#[test]
fn an_empty_answer_next_to_a_failed_read_is_still_a_failure() {
    let mut book = book();
    let useless = reading(vec![empty_result(), bad_result(FetchError::Status(503))]);
    for at in 1..=3 {
        book.record_reading(&useless, secs(at));
    }
    assert!(!book.view(secs(4)).usable("a"));
}

#[test]
fn an_empty_trial_opens_the_route_again() {
    let mut book = book();
    for at in 1..=3 {
        fail(&mut book, "a", secs(at));
    }
    assert!(book.allow("a", secs(70)));
    book.record_reading(&reading(vec![empty_result()]), secs(70));
    assert_eq!(book.state("a", secs(71)), BreakerState::Open);
}

#[test]
fn a_reading_without_any_read_says_nothing() {
    let mut book = book();
    fail(&mut book, "a", secs(1));
    fail(&mut book, "a", secs(2));
    book.record_reading(&reading(vec![]), secs(3));
    // Nothing recorded: a third failure still opens the route.
    fail(&mut book, "a", secs(4));
    assert!(!book.view(secs(5)).usable("a"));
}

// ---------------------------------------------------------------- with the planner

struct Nobody;

impl Consents for Nobody {
    fn granted(&self, _route_id: &str) -> bool {
        false
    }
}

fn route(id: &str, effort: &str) -> RouteSpec {
    route_from_json(&json!({
        "id": id, "effort": effort, "auth": "none", "consent_required": false,
        "hosts": ["127.0.0.1"], "port": 1, "endpoints": ["GET /x"],
        "reads": [{"endpoint": "GET /x", "recipe": {"id": "r", "fields": [
            {"name": "n", "json": "/n", "transform": "number"}]}}],
        "source_level": "L2", "terms_risk": "none", "official": true,
        "provenance": "measured", "confidence": "high", "status": "first_round"
    }))
    .unwrap()
}

#[test]
fn the_planner_moves_to_the_next_route_while_the_first_one_is_resting() {
    let routes = [route("best", "A"), route("next", "C")];
    let presence = Presence {
        evidence: vec![Evidence {
            kind: EvidenceKind::Process,
            label: "x".into(),
        }],
    };
    let mut book = book();
    for at in 1..=3 {
        fail(&mut book, "best", secs(at));
    }
    let choices = HashMap::new();
    let plan_at = |now: u64, book: &HealthBook| {
        let view = book.view(secs(now));
        let context = Context {
            consents: &Nobody,
            health: &view,
            choices: &choices,
        };
        plan_ai(
            &AiInput {
                id: "demo",
                routes: &routes,
                presence: &presence,
            },
            &context,
        )
    };
    let resting = plan_at(10, &book);
    assert_eq!(resting.state, State::Chosen);
    assert_eq!(resting.chosen.as_deref(), Some("next"));
    assert!(resting
        .notes
        .iter()
        .any(|note| note.route == "best" && note.reason == Reason::Unhealthy));
    let later = plan_at(70, &book);
    assert_eq!(later.chosen.as_deref(), Some("best"));
    assert_eq!(later.fallbacks, vec!["next".to_string()]);
}
