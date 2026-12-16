use std::time::{Duration, Instant};

/// A replaceable delayed action, polled by the host's event loop without blocking input.
pub struct DelayedActivation<T> {
    delay: Duration,
    pending: Option<(Instant, T)>,
}

impl<T> DelayedActivation<T> {
    /// Starts with no pending target and uses `delay` for each new activation.
    pub fn new(delay: Duration) -> Self {
        Self {
            delay,
            pending: None,
        }
    }

    /// Replaces any pending target and starts the full delay from `now`.
    /// Panics if the deadline exceeds the range of `Instant`.
    pub fn schedule(&mut self, target: T, now: Instant) {
        self.pending = Some((now + self.delay, target));
    }

    /// Drops any pending target, even if its deadline has passed.
    pub fn cancel(&mut self) {
        self.pending = None;
    }

    /// Takes the target at or after its deadline. Otherwise returns `None` and
    /// leaves any pending target in place.
    pub fn take_due(&mut self, now: Instant) -> Option<T> {
        if self.pending.as_ref().is_some_and(|(due, _)| now >= *due) {
            self.pending.take().map(|(_, target)| target)
        } else {
            None
        }
    }
}
