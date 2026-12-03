use crate::{
    focus::PaneId,
    keys::{Action, Binding, CommandScope, Key, SORT_KEY},
};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Ascending,
    Descending,
}
impl Direction {
    pub fn symbol(self) -> &'static str {
        match self {
            Self::Ascending => "↑",
            Self::Descending => "↓",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Ascending => "ascending",
            Self::Descending => "descending",
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sort {
    pub column: usize,
    pub direction: Direction,
}
impl Sort {
    pub const fn ascending(column: usize) -> Self {
        Self {
            column,
            direction: Direction::Ascending,
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SortChoice {
    pub sort: Sort,
    pub column_name: String,
    pub label: String,
}
pub fn sort_binding(pane: PaneId) -> Binding {
    Binding::new(vec![Key::char(SORT_KEY)], Action::Sort, "Sort by column")
        .pane(pane)
        .command_scope(CommandScope::Pane)
}

pub(super) fn ranks<Id: Ord, K: Ord>(mut values: Vec<(Id, K)>) -> BTreeMap<Id, usize> {
    values.sort_by(|a, b| a.1.cmp(&b.1));
    let mut rank = 0;
    let mut previous = None;
    values
        .into_iter()
        .map(|(id, key)| {
            if previous.as_ref().is_some_and(|before| before != &key) {
                rank += 1;
            }
            previous = Some(key);
            (id, rank)
        })
        .collect()
}
