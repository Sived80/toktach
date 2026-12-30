//! The health of each route: one circuit breaker per route, so that a route that keeps failing
//! rests for a while and the planner moves to the next one. Time is passed in by the caller.

use crate::breaker::{BreakerState, CircuitBreaker};
use crate::fetch::{DataState, RouteReading};
use crate::plan::Health;
use std::collections::HashMap;
use std::time::Duration;

/// Failures in a row before a route rests, and how long it rests.
pub const DEFAULT_THRESHOLD: u32 = 3;
pub const DEFAULT_PAUSE: Duration = Duration::from_secs(60);

pub struct HealthBook {
    threshold: u32,
    pause: Duration,
    breakers: HashMap<String, CircuitBreaker>,
}

/// The health at one moment, for the planner.
pub struct HealthView<'a> {
    book: &'a HealthBook,
    now: Duration,
}

impl HealthBook {
    pub fn new(threshold: u32, pause: Duration) -> Self {
        Self {
            threshold,
            pause,
            breakers: HashMap::new(),
        }
    }

    fn fresh(&self) -> CircuitBreaker {
        CircuitBreaker::new(self.threshold, self.pause)
    }

    fn breaker(&mut self, route_id: &str) -> &mut CircuitBreaker {
        let fresh = self.fresh();
        self.breakers.entry(route_id.to_string()).or_insert(fresh)
    }

    /// A route never seen counts as closed.
    pub fn state(&self, route_id: &str, now: Duration) -> BreakerState {
        self.breakers
            .get(route_id)
            .map_or(BreakerState::Closed, |breaker| breaker.state(now))
    }

    /// Whether the call about to be made may go ahead; spends the single trial of a resting route.
    pub fn allow(&mut self, route_id: &str, now: Duration) -> bool {
        self.breaker(route_id).allow(now)
    }

    pub fn record(&mut self, route_id: &str, ok: bool, now: Duration) {
        let breaker = self.breaker(route_id);
        if ok {
            breaker.record_success();
        } else {
            breaker.record_failure(now);
        }
    }

    /// A reading with at least one value is a success; one with only failed reads or with answers
    /// that hold no value is a failure; one without reads says nothing.
    pub fn record_reading(&mut self, reading: &RouteReading, now: Duration) {
        let state = reading.data_state();
        if state != DataState::NotRead {
            self.record(&reading.route_id, state.usable(), now);
        }
    }

    pub fn view(&self, now: Duration) -> HealthView<'_> {
        HealthView { book: self, now }
    }
}

impl Health for HealthView<'_> {
    /// Resting routes are not usable; one whose pause is over is, so that a trial can be made.
    /// Asking never spends the trial: only `HealthBook::allow` does.
    fn usable(&self, route_id: &str) -> bool {
        self.book.state(route_id, self.now) != BreakerState::Open
    }
}
