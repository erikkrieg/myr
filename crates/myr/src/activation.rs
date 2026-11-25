use std::time::{Duration, Instant};

/// A replaceable delayed action, polled by the host's event loop without blocking input.
pub struct DelayedActivation<T> {
    delay: Duration,
    pending: Option<(Instant, T)>,
}

impl<T> DelayedActivation<T> {
    pub fn new(delay: Duration) -> Self {
        Self {
            delay,
            pending: None,
        }
    }

    pub fn schedule(&mut self, target: T, now: Instant) {
        self.pending = Some((now + self.delay, target));
    }

    pub fn cancel(&mut self) {
        self.pending = None;
    }

    pub fn take_due(&mut self, now: Instant) -> Option<T> {
        if self.pending.as_ref().is_some_and(|(due, _)| now >= *due) {
            self.pending.take().map(|(_, target)| target)
        } else {
            None
        }
    }
}
