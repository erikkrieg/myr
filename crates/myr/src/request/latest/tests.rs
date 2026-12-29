use super::*;
use std::{
    rc::Rc,
    time::{Duration, Instant},
};

const TIMEOUT: Duration = Duration::from_secs(5);

fn finish<C, T>(reader: &mut LatestWorker<C, T>) -> (C, io::Result<T>) {
    let deadline = Instant::now() + TIMEOUT;
    loop {
        if let Some(result) = reader.poll() {
            return result;
        }
        assert!(Instant::now() < deadline, "worker stalled");
        thread::yield_now();
    }
}

#[test]
fn burst_keeps_one_queued_read_and_rejects_a_late_error() {
    let mut reader = LatestWorker::new("preview").unwrap();
    let (started, running) = mpsc::channel();
    let (release, wait) = mpsc::channel();
    let (record, reads) = mpsc::channel();
    let (observed, cancelled) = mpsc::channel();
    reader.submit(0, move |cancel| {
        started.send(()).unwrap();
        wait.recv_timeout(TIMEOUT).unwrap();
        observed.send(cancel.check().unwrap_err().kind()).unwrap();
        Err(io::Error::other("obsolete"))
    });
    assert!(reader.poll().is_none());
    running.recv_timeout(TIMEOUT).unwrap();
    for index in 1..=100 {
        let record = record.clone();
        reader.submit(index, move |_| {
            record.send(index).unwrap();
            Ok(index)
        });
        assert!(reader.poll().is_none());
    }
    assert!(reads.try_recv().is_err());
    release.send(()).unwrap();
    let (context, reply) = finish(&mut reader);
    assert_eq!(
        cancelled.recv_timeout(TIMEOUT).unwrap(),
        io::ErrorKind::Interrupted
    );
    assert_eq!((context, reply.unwrap()), (100, 100));
    assert_eq!(reads.try_iter().collect::<Vec<_>>(), [100]);
    assert!(reader.pending().is_none());
    assert!(reader.poll().is_none());
}

#[test]
fn promote_a_preview_without_restarting_the_read_or_sending_context() {
    let mut reader = LatestWorker::new("open").unwrap();
    reader.submit(Rc::new("preview"), |_| Ok(42));
    assert!(reader.poll().is_none());
    *reader.pending_mut().unwrap() = Rc::new("open");
    let (action, reply) = finish(&mut reader);
    assert_eq!(*action, "open");
    assert_eq!(reply.unwrap(), 42);
}

#[test]
fn cancellation_rejects_a_late_success_and_discards_queued_work() {
    let mut reader = LatestWorker::new("cancel").unwrap();
    let (release, wait) = mpsc::channel();
    let (started, running) = mpsc::channel();
    reader.submit(1, move |_| {
        started.send(()).unwrap();
        wait.recv_timeout(TIMEOUT).unwrap();
        Ok(1)
    });
    reader.poll();
    running.recv_timeout(TIMEOUT).unwrap();
    let (unused, queued) = mpsc::channel();
    reader.submit(2, move |_| {
        unused.send(()).unwrap();
        Ok(2)
    });
    reader.cancel();
    assert!(reader.pending().is_none());
    assert_eq!(queued.try_recv(), Err(TryRecvError::Disconnected));
    release.send(()).unwrap();
    reader.submit(3, |_| Err(io::ErrorKind::NotFound.into()));
    let (context, reply) = finish(&mut reader);
    assert_eq!(context, 3);
    assert_eq!(reply.unwrap_err().kind(), io::ErrorKind::NotFound);
}

#[test]
fn dropping_does_not_wait_for_a_blocked_read() {
    let mut reader = LatestWorker::new("close").unwrap();
    let (started, running) = mpsc::channel();
    let (release, wait) = mpsc::channel();
    let (observed, cancelled) = mpsc::channel();
    reader.submit((), move |token| {
        started.send(()).unwrap();
        wait.recv_timeout(TIMEOUT).unwrap();
        observed.send(token.is_cancelled()).unwrap();
        Ok(())
    });
    reader.poll();
    running.recv_timeout(TIMEOUT).unwrap();
    drop(reader);
    release.send(()).unwrap();
    assert!(cancelled.recv_timeout(TIMEOUT).unwrap());
}

#[test]
fn panics_do_not_break_the_next_read() {
    let mut reader = LatestWorker::new("fail").unwrap();
    reader.submit((), |_| panic!("read failed"));
    assert_eq!(
        finish(&mut reader).1.unwrap_err().kind(),
        io::ErrorKind::Other
    );
    reader.submit((), |_| Ok("ok"));
    assert_eq!(finish(&mut reader).1.unwrap(), "ok");
}
