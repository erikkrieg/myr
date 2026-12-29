use myr::{request::RequestId, terminal::WakeHandle};
use std::{
    collections::BTreeMap,
    sync::mpsc::{self, Receiver, Sender},
    thread,
    time::{Duration, Instant},
};

#[derive(Clone, Debug)]
pub struct Record {
    pub id: u8,
    pub name: String,
    pub revision: u64,
}
pub fn records() -> Vec<Record> {
    ["Aster", "Birch (slow load)", "Cedar (first load fails)"]
        .iter()
        .enumerate()
        .map(|(i, name)| Record {
            id: i as u8 + 1,
            name: (*name).into(),
            revision: 1,
        })
        .collect()
}
pub enum Job {
    Context {
        request: RequestId,
        id: u8,
    },
    Load {
        request: RequestId,
        id: u8,
    },
    Save {
        request: RequestId,
        record: Record,
        fail: bool,
    },
    Change(u8),
}
pub enum Reply {
    Context(RequestId, Result<String, String>),
    Loaded(RequestId, Result<Record, String>),
    Saved(RequestId, Result<Record, String>),
    Changed(Record),
}
pub struct Worker {
    pub send: Sender<Job>,
    pub receive: Receiver<Reply>,
}
impl Worker {
    pub fn start() -> Self {
        let (send, incoming) = mpsc::channel();
        let (outgoing, receive) = mpsc::channel();
        let ui = WakeHandle::current();
        thread::spawn(move || {
            let mut records: BTreeMap<_, _> = records().into_iter().map(|r| (r.id, r)).collect();
            let mut pending: Vec<(Instant, Job)> = vec![];
            let mut failed_load = false;
            loop {
                let wait = pending
                    .iter()
                    .map(|(at, _)| at.saturating_duration_since(Instant::now()))
                    .min()
                    .unwrap_or(Duration::from_secs(1));
                match incoming.recv_timeout(wait) {
                    Ok(job) => {
                        let delay = match job {
                            Job::Load { id: 2, .. } => 10_000,
                            Job::Context { .. } => 1200,
                            Job::Change(_) => 20,
                            _ => 350,
                        };
                        pending.push((Instant::now() + Duration::from_millis(delay), job));
                    }
                    Err(mpsc::RecvTimeoutError::Disconnected) => break,
                    Err(mpsc::RecvTimeoutError::Timeout) => {}
                }
                while let Some(index) = pending.iter().position(|(at, _)| *at <= Instant::now()) {
                    let (_, job) = pending.remove(index);
                    let reply = match job {
                        Job::Context { request, id } => Reply::Context(
                            request,
                            Ok(format!("Context for record {id} loaded independently")),
                        ),
                        Job::Load { request, id } => {
                            let result = if id == 3 && !failed_load {
                                failed_load = true;
                                Err("Could not load this record.".into())
                            } else {
                                records.get(&id).cloned().ok_or("Record not found".into())
                            };
                            Reply::Loaded(request, result)
                        }
                        Job::Save {
                            request,
                            mut record,
                            fail,
                        } => {
                            let result = if fail {
                                Err("Simulated save failure. Draft retained; retry Save.".into())
                            } else if records
                                .get(&record.id)
                                .is_none_or(|r| r.revision != record.revision)
                            {
                                Err("Revision conflict. Draft retained; discard to use the newer saved record.".into())
                            } else {
                                record.revision += 1;
                                records.insert(record.id, record.clone());
                                Ok(record)
                            };
                            Reply::Saved(request, result)
                        }
                        Job::Change(id) => {
                            let Some(record) = records.get_mut(&id) else {
                                continue;
                            };
                            record.revision += 1;
                            record.name = format!("Remote revision {}", record.revision);
                            Reply::Changed(record.clone())
                        }
                    };
                    if outgoing.send(reply).is_err() {
                        return;
                    }
                    ui.wake();
                }
            }
        });
        Self { send, receive }
    }
}
