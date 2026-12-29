use crossterm::event;
use std::{
    cell::RefCell,
    io,
    sync::{
        Arc, Weak,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

thread_local! {
    static WAIT: RefCell<Option<Wait>> = const { RefCell::new(None) };
}

/// Request a tick from an application-owned worker.
///
/// Obtain a handle on the thread that runs [`run`](super::run), before starting
/// the runner or in one of its callbacks. Clone it for each producer. Publish
/// the data first, then call [`wake`](Self::wake). Several calls may share a tick,
/// so drain available results in [`Application::tick`](super::Application::tick)
/// and return `true` only when a redraw is needed.
///
/// ```no_run
/// use myr::terminal::WakeHandle;
/// use std::sync::mpsc;
///
/// let (tx, rx) = mpsc::channel();
/// let ui = WakeHandle::current();
/// std::thread::spawn(move || {
///     if tx.send("finished").is_ok() {
///         ui.wake();
///     }
/// });
/// // Store rx in the app and collect messages with rx.try_iter() in tick.
/// ```
///
/// The handle carries no data and becomes inert when the runner exits.
/// [`LatestWorker`](crate::request::LatestWorker) already wakes the runner.
#[derive(Clone, Debug)]
pub struct WakeHandle(Weak<Signal>);

impl WakeHandle {
    /// Capture this thread's terminal runner. Pass the handle to the worker.
    pub fn current() -> Self {
        WAIT.with_borrow_mut(|slot| slot.get_or_insert_with(Wait::new).handle())
    }

    /// Request a tick without forcing a redraw or waiting for the UI thread.
    pub fn wake(&self) {
        let Some(signal) = self.0.upgrade() else {
            return;
        };
        if signal.pending.swap(true, Ordering::Release) {
            return;
        }
        #[cfg(unix)]
        if let Some(waker) = &signal.waker {
            let _ = waker.wake();
        }
    }
}

#[derive(Default)]
struct Signal {
    pending: AtomicBool,
    #[cfg(unix)]
    waker: Option<mio::Waker>,
}

#[derive(Default)]
struct Wait {
    signal: Arc<Signal>,
    #[cfg(unix)]
    input: Option<unix::Input>,
}

impl Wait {
    fn new() -> Self {
        #[cfg(unix)]
        if io::IsTerminal::is_terminal(&io::stdin())
            && let Ok(wait) = Self::with_input(&io::stdin())
        {
            return wait;
        }
        Self::default()
    }

    fn handle(&self) -> WakeHandle {
        WakeHandle(Arc::downgrade(&self.signal))
    }

    fn timeout(&self, timeout: Duration) -> Option<Duration> {
        // A one-shot worker can finish and drop its last handle before we wait.
        let listening = Arc::weak_count(&self.signal) != 0;
        if self.signal.pending.load(Ordering::Acquire) {
            return Some(Duration::ZERO);
        }
        if !listening {
            return None;
        }
        #[cfg(unix)]
        if self.input.is_some() {
            return Some(timeout);
        }
        // Backends without a pollable input descriptor use a bounded wait.
        Some(timeout.min(Duration::from_millis(8)))
    }

    fn poll(&mut self, timeout: Duration) -> io::Result<bool> {
        let Some(timeout) = self.timeout(timeout) else {
            return event::poll(timeout);
        };
        #[cfg(unix)]
        if let Some(input) = &mut self.input {
            return input.wait(timeout);
        }
        event::poll(timeout)
    }
}

pub(super) fn begin_tick() {
    // Re-arm before the app checks its queues. Results published during
    // the tick must still wake the next wait.
    WAIT.with_borrow(|slot| {
        if let Some(wait) = slot {
            wait.signal.pending.swap(false, Ordering::Acquire);
        }
    });
}

pub(crate) fn request_tick() {
    // The UI thread is already awake. Only skip its next blocking wait.
    WAIT.with_borrow_mut(|slot| {
        let wait = slot.get_or_insert_with(Wait::new);
        wait.signal.pending.store(true, Ordering::Release);
    });
}

pub(super) fn poll(timeout: Duration) -> io::Result<bool> {
    WAIT.with_borrow_mut(|slot| match slot {
        Some(wait) => wait.poll(timeout),
        None => event::poll(timeout),
    })
}

pub(super) fn reset() {
    WAIT.take();
}

#[cfg(unix)]
mod unix {
    use super::*;
    use mio::{Events, Interest, Poll, Token, Waker, unix::SourceFd};
    use std::os::fd::AsRawFd;

    pub(super) struct Input {
        poll: Poll,
        events: Events,
    }

    impl Wait {
        pub(super) fn with_input(source: &impl AsRawFd) -> io::Result<Self> {
            let poll = Poll::new()?;
            poll.registry().register(
                &mut SourceFd(&source.as_raw_fd()),
                Token(0),
                Interest::READABLE,
            )?;
            let waker = Waker::new(poll.registry(), Token(1))?;
            Ok(Self {
                signal: Arc::new(Signal {
                    waker: Some(waker),
                    ..Signal::default()
                }),
                input: Some(Input {
                    poll,
                    events: Events::with_capacity(2),
                }),
            })
        }
    }

    impl Input {
        pub(super) fn wait(&mut self, timeout: Duration) -> io::Result<bool> {
            // Crossterm can have buffered keys even when stdin is empty.
            // It remains the only reader, including for resize events.
            if event::poll(Duration::ZERO)? {
                return Ok(true);
            }
            match self.poll.poll(&mut self.events, Some(timeout)) {
                Err(e) if e.kind() != io::ErrorKind::Interrupted => return Err(e),
                _ => (),
            }
            event::poll(Duration::ZERO)
        }
    }

    #[test]
    fn input_and_a_cross_thread_wake_are_both_observable() {
        use std::{
            io::{Read, Write},
            os::unix::net::UnixStream,
        };

        let (mut reader, mut writer) = UnixStream::pair().unwrap();
        let mut wait = Wait::with_input(&reader).unwrap();
        let handle = wait.handle();
        let limit = Duration::from_secs(5);
        assert_eq!(wait.timeout(limit), Some(limit));
        let worker = std::thread::spawn(move || handle.wake());
        let input = wait.input.as_mut().unwrap();
        input.poll.poll(&mut input.events, Some(limit)).unwrap();
        worker.join().unwrap();
        assert!(input.events.iter().any(|event| event.token() == Token(1)));
        writer.write_all(b"j").unwrap();
        input
            .poll
            .poll(&mut input.events, Some(Duration::ZERO))
            .unwrap();
        assert!(input.events.iter().any(|event| event.token() == Token(0)));
        let mut key = [0];
        reader.read_exact(&mut key).unwrap();
        assert_eq!(&key, b"j");
    }
}

#[test]
fn wakes_coalesce_and_a_wake_during_a_tick_schedules_another() {
    WAIT.set(Some(Wait::default()));
    let ui = WakeHandle::current();
    let other = ui.clone();
    let pending = || ui.0.upgrade().unwrap().pending.load(Ordering::Acquire);
    std::thread::spawn(move || {
        other.wake();
        other.wake();
    })
    .join()
    .unwrap();
    assert!(pending());
    begin_tick();
    assert!(!pending());
    ui.wake();
    assert!(pending());
    begin_tick();
    assert!(!pending());
    reset();
}

#[test]
fn last_wake_survives_worker_exit_but_cannot_reach_another_run() {
    WAIT.set(Some(Wait::default()));
    let timeout = |limit| WAIT.with_borrow(|slot| slot.as_ref().unwrap().timeout(limit));
    let idle = Duration::from_millis(100);
    let worker = WakeHandle::current();
    assert_eq!(timeout(idle), Some(Duration::from_millis(8)));
    let earlier = Duration::from_millis(2);
    assert_eq!(timeout(earlier), Some(earlier));
    worker.wake();
    drop(worker);
    assert_eq!(timeout(idle), Some(Duration::ZERO));
    begin_tick();
    assert_eq!(timeout(idle), None);
    request_tick();
    assert_eq!(timeout(idle), Some(Duration::ZERO));
    begin_tick();
    assert_eq!(timeout(idle), None);

    let old = WakeHandle::current();
    reset();
    WAIT.set(Some(Wait::default()));
    let next = WakeHandle::current();
    old.wake();
    assert!(old.0.upgrade().is_none());
    assert!(!next.0.upgrade().unwrap().pending.load(Ordering::Acquire));
    reset();
}
