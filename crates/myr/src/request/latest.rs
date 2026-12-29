use crate::terminal::{capture_background_unwind, wake};
use std::{
    io,
    panic::AssertUnwindSafe,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, SyncSender, TryRecvError},
    },
    thread,
};

/// Cooperative cancellation for a read submitted to a [`LatestWorker`].
pub struct Cancellation(Arc<AtomicBool>);

impl Cancellation {
    /// Check between expensive operations. Blocking calls must return on their own.
    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }

    /// Return [`io::ErrorKind::Interrupted`] when the result is no longer wanted.
    /// Use `cancel.check()?` before starting the next stage of an expensive read.
    pub fn check(&self) -> io::Result<()> {
        if self.is_cancelled() {
            Err(io::ErrorKind::Interrupted.into())
        } else {
            Ok(())
        }
    }
}

type Read<T> = Box<dyn FnOnce(&Cancellation) -> io::Result<T> + Send>;

struct Job<T> {
    read: Read<T>,
    cancel: Cancellation,
    wake: wake::OnCompletion,
}

/// Runs one replaceable read at a time on a dedicated thread.
///
/// [`submit`](Self::submit) replaces the queued read and cancels interest in any
/// running read. Call [`poll`](Self::poll) on each tick to start the latest read
/// and collect its result. Only the read closure and its result cross threads.
/// Context `C` stays with the caller and may change while the read runs.
///
/// Use one worker per independent selection. Saves and shared queries need their
/// own lifetimes, since superseded work can still finish but loses its result.
/// Dropping the worker requests cancellation and never waits for I/O.
///
/// ```no_run
/// use myr::request::{LatestWorker, Resource};
/// # fn main() -> std::io::Result<()> {
/// let mut preview = Resource::<String>::default();
/// let mut reader = LatestWorker::new("preview")?;
/// reader.submit(preview.begin(), |_| std::fs::read_to_string("notes.txt"));
///
/// // In the application's tick, redraw when the resource accepts a reply.
/// if let Some((id, result)) = reader.poll() {
///     preview.complete(id, result.map_err(|e| e.to_string()));
/// }
/// # Ok(())
/// # }
/// ```
pub struct LatestWorker<C, T> {
    jobs: SyncSender<Job<T>>,
    results: Receiver<io::Result<T>>,
    running: Option<Cancellation>,
    queued: Option<Read<T>>,
    context: Option<C>,
}

impl<C, T> LatestWorker<C, T> {
    /// Start a named worker. Fails if the operating system cannot create the thread.
    pub fn new(name: impl Into<String>) -> io::Result<Self>
    where
        T: Send + 'static,
    {
        let (jobs, inbox) = mpsc::sync_channel::<Job<T>>(1);
        let (outbox, results) = mpsc::sync_channel(1);
        thread::Builder::new().name(name.into()).spawn(move || {
            while let Ok(Job { read, cancel, wake }) = inbox.recv() {
                // Each job consumes its closure. A panic never reuses the failed job.
                let outcome = capture_background_unwind(AssertUnwindSafe(|| {
                    cancel.check()?;
                    read(&cancel)
                }));
                let result = outcome
                    .result
                    .unwrap_or_else(|_| Err(io::Error::other("Read panicked")));
                if outbox.send(result).is_err() {
                    break;
                }
                wake.notify();
            }
        })?;
        Ok(Self {
            jobs,
            results,
            running: None,
            queued: None,
            context: None,
        })
    }

    /// Schedule a read for the next poll. A burst of submissions before then
    /// starts only the last read. Superseded values and errors are discarded.
    pub fn submit(
        &mut self,
        context: C,
        read: impl FnOnce(&Cancellation) -> io::Result<T> + Send + 'static,
    ) {
        self.cancel();
        self.context = Some(context);
        self.queued = Some(Box::new(read));
        wake::request_tick();
    }

    /// The context awaiting a result, including work queued for the next tick.
    pub fn pending(&self) -> Option<&C> {
        self.context.as_ref()
    }

    /// Change how the app will handle a result without restarting the read.
    pub fn pending_mut(&mut self) -> Option<&mut C> {
        self.context.as_mut()
    }

    /// Stop waiting, discard queued work and signal the running read.
    pub fn cancel(&mut self) {
        if let Some(running) = &self.running {
            running.0.store(true, Ordering::Relaxed);
        }
        self.context = None;
        self.queued = None;
    }

    /// Advance the worker without waiting. Returns each wanted result once.
    /// A panic in a read becomes an I/O error and leaves the worker available.
    pub fn poll(&mut self) -> Option<(C, io::Result<T>)> {
        if let Some(running) = &self.running {
            let result = match self.results.try_recv() {
                Ok(result) => result,
                Err(TryRecvError::Empty) => {
                    wake::waiting();
                    return None;
                }
                Err(TryRecvError::Disconnected) => Err(stopped()),
            };
            let cancelled = running.is_cancelled();
            self.running = None;
            if !cancelled {
                return Some((self.context.take()?, result));
            }
        }

        // Only dispatch after collecting the previous reply, so neither
        // channel can build up a backlog of jobs or decoded values.
        if let Some(read) = self.queued.take() {
            let cancel = Arc::new(AtomicBool::new(false));
            let job = Job {
                read,
                cancel: Cancellation(cancel.clone()),
                wake: wake::OnCompletion::current(),
            };
            if self.jobs.try_send(job).is_err() {
                return Some((self.context.take()?, Err(stopped())));
            }
            self.running = Some(Cancellation(cancel));
            wake::waiting();
        }
        None
    }
}

fn stopped() -> io::Error {
    io::Error::other("Reader stopped")
}

impl<C, T> Drop for LatestWorker<C, T> {
    fn drop(&mut self) {
        self.cancel();
    }
}

#[cfg(test)]
mod tests;
