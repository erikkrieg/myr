use super::{
    data::{Job, Reply},
    model::Repository,
};
use std::{
    sync::mpsc::{self, Receiver, Sender},
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

pub struct Worker {
    send: Option<Sender<Job>>,
    pub receive: Receiver<Reply>,
    thread: Option<JoinHandle<()>>,
}
impl Worker {
    pub fn start() -> Self {
        let (send, incoming) = mpsc::channel();
        let (outgoing, receive) = mpsc::channel();
        let thread = thread::spawn(move || {
            let mut repository = Repository::default();
            let mut pending = Vec::new();
            loop {
                let now = Instant::now();
                let wait = pending
                    .iter()
                    .map(|(at, _): &(Instant, Reply)| at.saturating_duration_since(now))
                    .min()
                    .unwrap_or(Duration::from_secs(1));
                match incoming.recv_timeout(wait) {
                    Ok(job) => {
                        // Snapshot at dispatch so a read can arrive after a newer save.
                        let (delay, reply) = match job {
                            Job::Read { query, request } => (
                                2000,
                                Reply::Read {
                                    query,
                                    request,
                                    result: Ok(repository.report(query)),
                                },
                            ),
                            Job::Save { operation, record } => (
                                900,
                                Reply::Saved {
                                    operation,
                                    result: repository.save(record),
                                },
                            ),
                        };
                        pending.push((Instant::now() + Duration::from_millis(delay), reply));
                    }
                    Err(mpsc::RecvTimeoutError::Disconnected) => break,
                    Err(mpsc::RecvTimeoutError::Timeout) => (),
                }
                while let Some(index) = pending.iter().position(|(at, _)| *at <= Instant::now()) {
                    let (_, reply) = pending.remove(index);
                    if outgoing.send(reply).is_err() {
                        return;
                    }
                }
            }
        });
        Self {
            send: Some(send),
            receive,
            thread: Some(thread),
        }
    }
    pub fn submit(&self, job: Job) -> Result<(), Reply> {
        self.send
            .as_ref()
            .unwrap()
            .send(job)
            .map_err(|error| match error.0 {
                Job::Read { query, request } => Reply::Read {
                    query,
                    request,
                    result: Err("Worker stopped".into()),
                },
                Job::Save { operation, .. } => Reply::Saved {
                    operation,
                    result: Err("Worker stopped. Draft retained.".into()),
                },
            })
    }
}
impl Drop for Worker {
    fn drop(&mut self) {
        self.send.take();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}
