use super::model::{Query, Record, Report, Saved};
use myr::request::{RequestId, Resource};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct OperationId(u64);
pub enum Job {
    Read {
        query: Query,
        request: RequestId,
    },
    Save {
        operation: OperationId,
        record: Record,
    },
}
pub enum Reply {
    Read {
        query: Query,
        request: RequestId,
        result: Result<Report, String>,
    },
    Saved {
        operation: OperationId,
        result: Result<Saved, String>,
    },
}
pub enum Change {
    Read(Query),
    Saved(OperationId, Result<Saved, String>),
}

/// Application query state. No pane, visit, focus, or draft identities live here.
pub struct Data {
    pub queries: BTreeMap<Query, Resource<Report>>,
    pub reads_started: usize,
    next_operation: u64,
    writes: BTreeMap<OperationId, u16>,
}
impl Default for Data {
    fn default() -> Self {
        Self {
            queries: [Query::All, Query::Priority]
                .into_iter()
                .map(|q| (q, Resource::default()))
                .collect(),
            reads_started: 0,
            next_operation: 0,
            writes: BTreeMap::new(),
        }
    }
}
impl Data {
    pub fn refresh(&mut self, query: Query) -> Option<Job> {
        let resource = self.queries.get_mut(&query).unwrap();
        if resource.loading() {
            return None;
        }
        self.reads_started += 1;
        Some(Job::Read {
            query,
            request: resource.begin(),
        })
    }
    pub fn save(&mut self, record: Record) -> Result<Job, String> {
        if self.writes.values().any(|id| *id == record.id) {
            return Err("This record is already saving.".into());
        }
        self.next_operation += 1;
        let operation = OperationId(self.next_operation);
        self.writes.insert(operation, record.id);
        Ok(Job::Save { operation, record })
    }
    pub fn saving(&self) -> bool {
        !self.writes.is_empty()
    }
    pub fn complete(&mut self, reply: Reply) -> Option<Change> {
        match reply {
            Reply::Read {
                query,
                request,
                result,
            } => self
                .queries
                .get_mut(&query)
                .unwrap()
                .complete(request, result)
                .then_some(Change::Read(query)),
            Reply::Saved { operation, result } => {
                self.writes.remove(&operation)?;
                if let Ok(saved) = &result {
                    for (query, resource) in &mut self.queries {
                        if let Some(report) = resource.value() {
                            let mut report = report.clone();
                            report.records.retain(|r| r.id != saved.record.id);
                            if query.includes(&saved.record) {
                                report.records.push(saved.record.clone());
                            }
                            report.records.sort_by_key(|r| r.id);
                            report.revision = report.revision.max(saved.revision);
                            resource.replace(report);
                        } else {
                            resource.cancel();
                        }
                    }
                }
                Some(Change::Saved(operation, result))
            }
        }
    }
}
