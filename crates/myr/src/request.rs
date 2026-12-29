use crate::focus::PaneId;
use std::{
    sync::atomic::{AtomicU64, Ordering},
    time::{Instant, SystemTime},
};

mod latest;
pub use latest::{Cancellation, LatestWorker};

/// Scope of a refresh action. The application decides which resources to reload.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RefreshTarget {
    /// Refresh only the pane with this ID.
    Pane(PaneId),
    /// Refresh all loadable panes on the current screen.
    Screen,
}
impl RefreshTarget {
    /// Returns `true` for the named pane or for any pane when the target is `Screen`.
    pub fn includes(self, pane: PaneId) -> bool {
        matches!(self, Self::Screen) || self == Self::Pane(pane)
    }
}

/// Identifies one request so its owner can reject late or duplicate results.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RequestId(u64);

/// A pending request paired with the application data needed to handle its result.
#[derive(Clone, Debug)]
pub struct Request<T> {
    /// ID to send with the work and return with its result.
    pub id: RequestId,
    /// Application data retained for this request, such as the originating visit ID.
    pub context: T,
}

/// Tracks relevance only. Cancellation does not stop a worker or roll back a write.
pub struct RequestSlot<T> {
    pending: Option<Request<T>>,
}
impl<T> Default for RequestSlot<T> {
    fn default() -> Self {
        Self { pending: None }
    }
}
impl<T> RequestSlot<T> {
    /// Stores `context` and returns a fresh ID to send with the work. Replaces any
    /// pending request and drops its context. Panics if request IDs are exhausted.
    pub fn begin(&mut self, context: T) -> RequestId {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        #[allow(deprecated, reason = "try_update is unstable on the minimum Rust 1.90")]
        let id = RequestId(
            NEXT.fetch_update(Ordering::Relaxed, Ordering::Relaxed, |n| n.checked_add(1))
                .expect("Request identity exhausted"),
        );
        self.pending = Some(Request { id, context });
        id
    }
    /// Borrows the pending request, or returns `None` when the slot is empty.
    pub fn pending(&self) -> Option<&Request<T>> {
        self.pending.as_ref()
    }
    /// Takes the context only if `id` matches the pending request. Otherwise returns
    /// `None` without disturbing any newer request.
    pub fn finish(&mut self, id: RequestId) -> Option<T> {
        if self.pending.as_ref().is_some_and(|p| p.id == id) {
            self.pending.take().map(|p| p.context)
        } else {
            None
        }
    }
    /// Invalidates the pending ID and returns its context, or `None` if the slot was empty.
    /// Work already dispatched may still complete.
    pub fn cancel(&mut self) -> Option<T> {
        self.pending.take().map(|p| p.context)
    }
}

/// Optional result and request state, owned wherever the application needs it.
///
/// A resource may serve several views. Its lifetime and query identity need not match
/// any pane or history visit. The host owns I/O, freshness, and revision policy;
/// request IDs only reject completions that no longer belong to this resource.
pub struct Resource<T> {
    value: Option<T>,
    error: Option<String>,
    request: RequestSlot<()>,
    loading_since: Option<Instant>,
    last_loaded_at: Option<SystemTime>,
}
impl<T> Default for Resource<T> {
    fn default() -> Self {
        Self {
            value: None,
            error: None,
            request: RequestSlot::default(),
            loading_since: None,
            last_loaded_at: None,
        }
    }
}
impl<T> Resource<T> {
    /// Borrows the stored value, if any. A pending or failed refresh keeps it available.
    pub fn value(&self) -> Option<&T> {
        self.value.as_ref()
    }
    /// Consume the current value and invalidate any older in-flight request.
    pub fn take(&mut self) -> Option<T> {
        self.cancel();
        self.error = None;
        self.value.take()
    }
    /// Borrows the last accepted error, if any. Starting a new request clears it.
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }
    /// Returns `true` while the resource is waiting for a matching result.
    pub fn loading(&self) -> bool {
        self.request.pending().is_some()
    }
    /// Returns the pending request's start time, or `None` when idle.
    pub fn loading_since(&self) -> Option<Instant> {
        self.loading_since
    }
    /// Successful read completion time, not an assertion about the source's freshness.
    pub fn last_loaded_at(&self) -> Option<SystemTime> {
        self.last_loaded_at
    }
    /// Returns a fresh ID for work the application starts now. Clears the error and
    /// supersedes any pending request while keeping the stored value.
    pub fn begin(&mut self) -> RequestId {
        self.begin_at(Instant::now())
    }
    /// Records `now` as the start time and returns a fresh request ID. Supersedes any
    /// pending request and clears the error while keeping the stored value.
    pub fn begin_at(&mut self, now: Instant) -> RequestId {
        self.error = None;
        self.loading_since = Some(now);
        self.request.begin(())
    }
    /// Returns `true` if the pending ID matched, even on failure. Success records the
    /// current system time. An unmatched ID returns `false` and leaves the resource unchanged.
    pub fn complete(&mut self, id: RequestId, result: Result<T, String>) -> bool {
        self.complete_at(id, result, SystemTime::now())
    }
    /// Accepts `result` only for the pending ID. Success replaces the value and records
    /// `now` as the completion time. Failure stores the error and preserves the last value
    /// and successful load time. Returns `true` for either outcome and `false` for a stale ID.
    pub fn complete_at(
        &mut self,
        id: RequestId,
        result: Result<T, String>,
        now: SystemTime,
    ) -> bool {
        if self.request.finish(id).is_none() {
            return false;
        }
        self.loading_since = None;
        match result {
            Ok(value) => {
                self.last_loaded_at = Some(now);
                self.value = Some(value);
                self.error = None;
            }
            Err(error) => self.error = Some(error),
        }
        true
    }
    /// Stops waiting and rejects late results while preserving the value, error, and
    /// last successful load time. The application controls worker cancellation.
    pub fn cancel(&mut self) {
        self.request.cancel();
        self.loading_since = None;
    }
    /// Replace a result and invalidate older reads of this resource.
    pub fn replace(&mut self, value: T) {
        self.cancel();
        self.error = None;
        self.value = Some(value);
        self.last_loaded_at = None;
    }
}

#[cfg(test)]
mod tests {
    use super::Resource;
    #[test]
    fn consumed_previews_cannot_be_replaced_by_an_older_completion() {
        let mut resource = Resource::default();
        let first = resource.begin();
        assert!(resource.complete(first, Ok("prepared")));
        let pending = resource.begin();
        assert_eq!(resource.take(), Some("prepared"));
        assert!(!resource.complete(pending, Ok("obsolete")));
        assert!(resource.value().is_none());
        assert!(!resource.loading());
    }
}
