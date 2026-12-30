use monitor_core::breaker::{BreakerState, CircuitBreaker};
use std::time::Duration;

fn at(seconds: u64) -> Duration {
    Duration::from_secs(seconds)
}

fn breaker() -> CircuitBreaker {
    CircuitBreaker::new(3, at(60))
}

fn open_at(start: u64) -> CircuitBreaker {
    let mut b = breaker();
    for _ in 0..3 {
        b.record_failure(at(start));
    }
    b
}

#[test]
fn it_starts_closed_and_lets_calls_through() {
    let mut b = breaker();
    assert_eq!(b.state(at(0)), BreakerState::Closed);
    assert!(b.allow(at(0)));
}

#[test]
fn it_opens_after_the_threshold_of_consecutive_failures() {
    let mut b = breaker();
    b.record_failure(at(0));
    b.record_failure(at(0));
    assert_eq!(b.state(at(0)), BreakerState::Closed);
    b.record_failure(at(0));
    assert_eq!(b.state(at(0)), BreakerState::Open);
    assert!(!b.allow(at(59)));
}

#[test]
fn a_success_resets_the_count_of_consecutive_failures() {
    let mut b = breaker();
    b.record_failure(at(0));
    b.record_failure(at(0));
    b.record_success();
    b.record_failure(at(0));
    b.record_failure(at(0));
    assert_eq!(b.state(at(0)), BreakerState::Closed);
}

#[test]
fn after_the_pause_it_is_half_open_and_allows_exactly_one_trial() {
    let mut b = open_at(0);
    assert_eq!(b.state(at(60)), BreakerState::HalfOpen);
    assert!(b.allow(at(60)));
    assert!(!b.allow(at(61)));
}

#[test]
fn a_successful_trial_closes_it_and_resets_the_count() {
    let mut b = open_at(0);
    assert!(b.allow(at(60)));
    b.record_success();
    assert_eq!(b.state(at(61)), BreakerState::Closed);
    b.record_failure(at(61));
    b.record_failure(at(61));
    assert_eq!(b.state(at(61)), BreakerState::Closed);
}

#[test]
fn a_failed_trial_opens_it_again_with_a_new_pause() {
    let mut b = open_at(0);
    assert!(b.allow(at(60)));
    b.record_failure(at(60));
    assert_eq!(b.state(at(61)), BreakerState::Open);
    assert!(!b.allow(at(119)));
    assert!(b.allow(at(120)));
}

#[test]
fn a_threshold_of_zero_is_treated_as_one() {
    let mut b = CircuitBreaker::new(0, at(10));
    b.record_failure(at(0));
    assert_eq!(b.state(at(0)), BreakerState::Open);
}
