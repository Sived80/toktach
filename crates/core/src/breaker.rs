//! Circuit breaker with three states (closed, open, half-open). Time is passed in by the caller.
//!
//! Closed: calls pass; consecutive failures are counted. After `threshold` failures it opens.
//! Open: calls are refused for `pause`. Then it is half-open and lets exactly one trial through:
//! a success closes it, a failure opens it again with a new pause.

use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BreakerState {
    Closed,
    Open,
    HalfOpen,
}

#[derive(Debug, Clone)]
pub struct CircuitBreaker {
    threshold: u32,
    pause: Duration,
    failures: u32,
    opened_at: Option<Duration>,
    trial_in_flight: bool,
}

impl CircuitBreaker {
    /// A threshold of zero is treated as one.
    pub fn new(threshold: u32, pause: Duration) -> Self {
        Self {
            threshold: threshold.max(1),
            pause,
            failures: 0,
            opened_at: None,
            trial_in_flight: false,
        }
    }

    pub fn state(&self, now: Duration) -> BreakerState {
        match self.opened_at {
            None => BreakerState::Closed,
            Some(opened) if now.saturating_sub(opened) >= self.pause => BreakerState::HalfOpen,
            Some(_) => BreakerState::Open,
        }
    }

    /// Whether a call may go ahead now. In the half-open state only the first caller gets a yes.
    pub fn allow(&mut self, now: Duration) -> bool {
        match self.state(now) {
            BreakerState::Closed => true,
            BreakerState::Open => false,
            BreakerState::HalfOpen if self.trial_in_flight => false,
            BreakerState::HalfOpen => {
                self.trial_in_flight = true;
                true
            }
        }
    }

    pub fn record_success(&mut self) {
        self.failures = 0;
        self.opened_at = None;
        self.trial_in_flight = false;
    }

    pub fn record_failure(&mut self, now: Duration) {
        self.trial_in_flight = false;
        if self.opened_at.is_some() {
            self.opened_at = Some(now);
            return;
        }
        self.failures = self.failures.saturating_add(1);
        if self.failures >= self.threshold {
            self.opened_at = Some(now);
        }
    }
}
