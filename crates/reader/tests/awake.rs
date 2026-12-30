//! How long something took, without the time the computer was asleep.

use monitor_reader::awake::{awake_while, Awake};
use std::thread::sleep;
use std::time::Duration;

const fn seconds(count: u64) -> Duration {
    Duration::from_secs(count)
}

#[test]
fn a_night_of_sleep_does_not_count_as_work() {
    let mut awake = Awake::new(seconds(1));
    let night = seconds(31_365);
    for gap in [seconds(1), seconds(1), night, seconds(1)] {
        awake.add(gap);
    }
    assert_eq!(awake.total(), seconds(5));
}

#[test]
fn slow_work_on_a_busy_computer_still_counts_whole() {
    let mut awake = Awake::new(seconds(1));
    (0..60).for_each(|_| awake.add(Duration::from_millis(1_900)));
    assert_eq!(awake.total(), seconds(114));
}

#[test]
fn work_is_timed_and_its_answer_comes_back() {
    let step = Duration::from_millis(20);
    let (answer, took) = awake_while(step, || {
        sleep(Duration::from_millis(200));
        7
    });
    assert_eq!(answer, 7);
    assert!(took >= Duration::from_millis(100), "{took:?}");
    let (_, took) = awake_while(seconds(60), || ());
    assert!(
        took < seconds(10),
        "it does not wait for the step: {took:?}"
    );
}
