use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Query {
    All,
    Priority,
}
impl Query {
    pub fn title(self) -> &'static str {
        match self {
            Self::All => "All projects",
            Self::Priority => "Priority projects",
        }
    }
    pub fn includes(self, record: &Record) -> bool {
        self == Self::All || record.priority
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Record {
    pub id: u16,
    pub name: String,
    pub hours: u32,
    pub priority: bool,
    pub revision: u64,
}
#[derive(Clone, Debug)]
pub struct Report {
    pub revision: u64,
    pub records: Vec<Record>,
}
#[derive(Clone, Debug)]
pub struct Saved {
    pub revision: u64,
    pub record: Record,
}

pub struct Repository {
    records: BTreeMap<u16, Record>,
    revision: u64,
}
impl Default for Repository {
    fn default() -> Self {
        Self {
            records: (1..=40)
                .map(|id| {
                    (
                        id,
                        Record {
                            id,
                            name: format!("Project {id:02}"),
                            hours: u32::from(id) * 2,
                            priority: id % 2 == 1,
                            revision: 1,
                        },
                    )
                })
                .collect(),
            revision: 1,
        }
    }
}
impl Repository {
    pub fn report(&self, query: Query) -> Report {
        Report {
            revision: self.revision,
            records: self
                .records
                .values()
                .filter(|r| query.includes(r))
                .cloned()
                .collect(),
        }
    }
    pub fn save(&mut self, mut record: Record) -> Result<Saved, String> {
        if record.name.trim().is_empty() {
            return Err("Name is required. Draft retained.".into());
        }
        if self
            .records
            .get(&record.id)
            .is_none_or(|r| r.revision != record.revision)
        {
            return Err(
                "Revision conflict. Draft retained; reopen after discarding to use current data."
                    .into(),
            );
        }
        record.name = record.name.trim().to_owned();
        record.revision += 1;
        self.revision += 1;
        self.records.insert(record.id, record.clone());
        Ok(Saved {
            revision: self.revision,
            record,
        })
    }
}
