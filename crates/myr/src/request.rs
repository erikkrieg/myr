use crate::focus::PaneId;
use std::{
    sync::atomic::{AtomicU64, Ordering},
    time::{Instant, SystemTime},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RefreshTarget {
    Pane(PaneId),
    Screen,
}
impl RefreshTarget {
    pub fn includes(self, pane: PaneId) -> bool {
        matches!(self, Self::Screen) || self == Self::Pane(pane)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RequestId(u64);

#[derive(Clone, Debug)]
pub struct Request<T> {
    pub id: RequestId,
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
    pub fn pending(&self) -> Option<&Request<T>> {
        self.pending.as_ref()
    }
    pub fn finish(&mut self, id: RequestId) -> Option<T> {
        if self.pending.as_ref().is_some_and(|p| p.id == id) {
            self.pending.take().map(|p| p.context)
        } else {
            None
        }
    }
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
    pub fn value(&self) -> Option<&T> {
        self.value.as_ref()
    }
    /// Consume the current value and invalidate any older in-flight request.
    pub fn take(&mut self) -> Option<T> {
        self.cancel();
        self.error = None;
        self.value.take()
    }
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }
    pub fn loading(&self) -> bool {
        self.request.pending().is_some()
    }
    pub fn loading_since(&self) -> Option<Instant> {
        self.loading_since
    }
    /// Successful read completion time, not an assertion about the source's freshness.
    pub fn last_loaded_at(&self) -> Option<SystemTime> {
        self.last_loaded_at
    }
    pub fn begin(&mut self) -> RequestId {
        self.begin_at(Instant::now())
    }
    pub fn begin_at(&mut self, now: Instant) -> RequestId {
        self.error = None;
        self.loading_since = Some(now);
        self.request.begin(())
    }
    pub fn complete(&mut self, id: RequestId, result: Result<T, String>) -> bool {
        self.complete_at(id, result, SystemTime::now())
    }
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
