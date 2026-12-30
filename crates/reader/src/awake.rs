//! How long something took while the computer was awake. The clock of the system goes on during the
//! sleep, on Windows at least, and a reading begun in the evening would seem to last all night.

use std::sync::mpsc::{channel, RecvTimeoutError};
use std::thread;
use std::time::{Duration, Instant};

/// Adds up the time between looks made at a steady pace. Nothing looks during the sleep, so a gap
/// much longer than the pace is counted only for twice the pace.
#[derive(Debug)]
pub struct Awake {
    pace: Duration,
    total: Duration,
}

impl Awake {
    pub fn new(pace: Duration) -> Self {
        let total = Duration::ZERO;
        Self { pace, total }
    }

    pub fn add(&mut self, gap: Duration) {
        self.total += gap.min(self.pace * 2);
    }

    pub fn total(&self) -> Duration {
        self.total
    }
}

/// Do the work here, while another thread looks at the time.
pub fn awake_while<T>(pace: Duration, work: impl FnOnce() -> T) -> (T, Duration) {
    let (working, done) = channel::<()>();
    thread::scope(|scope| {
        let watch = scope.spawn(move || {
            let mut awake = Awake::new(pace);
            let mut last = Instant::now();
            loop {
                let goes_on = done.recv_timeout(pace) == Err(RecvTimeoutError::Timeout);
                let now = Instant::now();
                awake.add(now - last);
                last = now;
                if !goes_on {
                    return awake.total();
                }
            }
        });
        let answer = work();
        drop(working);
        (answer, watch.join().unwrap_or_default())
    })
}
