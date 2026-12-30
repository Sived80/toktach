use monitor_core::backoff::Backoff;
use std::time::Duration;

fn policy() -> Backoff {
    Backoff {
        base: Duration::from_secs(1),
        cap: Duration::from_secs(60),
        max_attempts: 5,
    }
}

fn seconds(delay: Option<Duration>) -> f64 {
    delay.expect("a delay was expected").as_secs_f64()
}

fn close(value: f64, expected: f64) -> bool {
    (value - expected).abs() < 1e-9
}

#[test]
fn the_first_retry_waits_up_to_the_base() {
    assert!(close(seconds(policy().delay(1, 0.5, None)), 0.5));
}

#[test]
fn the_ceiling_doubles_with_every_attempt() {
    assert!(close(seconds(policy().delay(3, 0.5, None)), 2.0));
}

#[test]
fn the_ceiling_stops_at_the_cap() {
    let long = Backoff {
        max_attempts: 20,
        ..policy()
    };
    assert!(close(seconds(long.delay(10, 0.5, None)), 30.0));
}

#[test]
fn no_randomness_means_no_wait() {
    assert!(close(seconds(policy().delay(2, 0.0, None)), 0.0));
}

#[test]
fn attempts_are_bounded_and_start_at_one() {
    assert!(policy().delay(5, 0.5, None).is_some());
    assert_eq!(policy().delay(6, 0.5, None), None);
    assert_eq!(policy().delay(0, 0.5, None), None);
}

#[test]
fn randomness_outside_the_range_is_made_safe() {
    assert!(seconds(policy().delay(1, 5.0, None)) <= 1.0);
    assert!(close(seconds(policy().delay(1, -1.0, None)), 0.0));
    assert!(close(seconds(policy().delay(1, f64::NAN, None)), 0.0));
}

#[test]
fn the_server_wait_is_a_minimum_plus_a_small_random_part() {
    let wait = policy().delay(1, 0.5, Some(Duration::from_secs(30)));
    assert!(close(seconds(wait), 30.5));
}

#[test]
fn the_server_wait_does_not_extend_the_attempts() {
    assert_eq!(policy().delay(6, 0.5, Some(Duration::from_secs(30))), None);
}

#[test]
fn a_huge_attempt_number_does_not_overflow() {
    let unbounded = Backoff {
        max_attempts: u32::MAX,
        ..policy()
    };
    assert!(close(seconds(unbounded.delay(u32::MAX, 0.5, None)), 30.0));
}
