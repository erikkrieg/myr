use crossterm::event;
use std::{cell::Cell, io, time::Duration};

#[derive(Clone, Copy)]
enum Next {
    Input,
    Completion,
    Immediate,
}

thread_local! {
    static NEXT: Cell<Next> = const { Cell::new(Next::Input) };
}

pub(super) fn begin_tick() {
    // Requests from the input batch are served by this tick. Only work
    // which still needs attention should change the next wait.
    NEXT.set(Next::Input);
}

pub(crate) fn request_tick() {
    NEXT.set(Next::Immediate);
}

pub(crate) fn waiting() {
    if matches!(NEXT.get(), Next::Input) {
        NEXT.set(Next::Completion);
    }
}

pub(crate) struct OnCompletion {
    #[cfg(unix)]
    waker: Option<std::sync::Arc<mio::Waker>>,
}

impl OnCompletion {
    pub(crate) fn current() -> Self {
        Self {
            #[cfg(unix)]
            waker: unix::waker(),
        }
    }

    pub(crate) fn notify(self) {
        #[cfg(unix)]
        if let Some(waker) = self.waker {
            let _ = waker.wake();
        }
    }
}

pub(super) fn poll(timeout: Duration) -> io::Result<bool> {
    match NEXT.get() {
        Next::Input => event::poll(timeout),
        Next::Immediate => event::poll(Duration::ZERO),
        Next::Completion => {
            #[cfg(unix)]
            if let Some(ready) = unix::poll(timeout) {
                return ready;
            }
            // A backend without a pollable input descriptor only needs
            // a shorter timeout while a read is outstanding.
            event::poll(timeout.min(Duration::from_millis(8)))
        }
    }
}

pub(super) fn reset() {
    NEXT.set(Next::Input);
    #[cfg(unix)]
    unix::INPUT.take();
}

#[cfg(unix)]
mod unix {
    use super::*;
    use mio::{Events, Interest, Poll, Token, Waker, unix::SourceFd};
    use std::{cell::RefCell, os::fd::AsRawFd, sync::Arc};

    thread_local! {
        pub(super) static INPUT: RefCell<Option<Input>> = const { RefCell::new(None) };
    }

    pub(super) struct Input {
        poll: Poll,
        events: Events,
        waker: Arc<Waker>,
    }

    impl Input {
        fn new(source: &impl AsRawFd) -> io::Result<Self> {
            let poll = Poll::new()?;
            poll.registry().register(
                &mut SourceFd(&source.as_raw_fd()),
                Token(0),
                Interest::READABLE,
            )?;
            let waker = Arc::new(Waker::new(poll.registry(), Token(1))?);
            Ok(Self {
                poll,
                events: Events::with_capacity(2),
                waker,
            })
        }

        fn wait(&mut self, timeout: Duration) -> io::Result<bool> {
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

    pub(super) fn waker() -> Option<Arc<Waker>> {
        if !super::super::ACTIVE.load(std::sync::atomic::Ordering::Relaxed) {
            return None;
        }
        INPUT.with_borrow_mut(|input| {
            if input.is_none() {
                *input = Input::new(&io::stdin()).ok();
            }
            input.as_ref().map(|input| input.waker.clone())
        })
    }

    pub(super) fn poll(timeout: Duration) -> Option<io::Result<bool>> {
        INPUT.with_borrow_mut(|input| input.as_mut().map(|input| input.wait(timeout)))
    }

    #[test]
    fn both_input_and_a_completion_before_the_wait_are_observable() {
        use std::{
            io::{Read, Write},
            os::unix::net::UnixStream,
        };

        let (mut reader, mut writer) = UnixStream::pair().unwrap();
        let mut input = Input::new(&reader).unwrap();
        OnCompletion {
            waker: Some(input.waker.clone()),
        }
        .notify();
        input
            .poll
            .poll(&mut input.events, Some(Duration::ZERO))
            .unwrap();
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
fn queued_work_takes_priority_and_does_not_keep_the_runner_awake() {
    request_tick();
    waiting();
    assert!(matches!(NEXT.get(), Next::Immediate));
    begin_tick();
    waiting();
    assert!(matches!(NEXT.get(), Next::Completion));
    begin_tick();
    assert!(matches!(NEXT.get(), Next::Input));
}
