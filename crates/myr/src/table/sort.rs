use crate::{
    focus::PaneId,
    keys::{Action, Binding, CommandScope, Key, SORT_KEY},
};

/// Order in which to display a column's sort keys.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    /// Show the smallest key first.
    Ascending,
    /// Show the largest key first.
    Descending,
}
impl Direction {
    /// Returns `↑` for ascending order or `↓` for descending order.
    pub fn symbol(self) -> &'static str {
        match self {
            Self::Ascending => "↑",
            Self::Descending => "↓",
        }
    }
    /// Returns the lowercase direction name used in sort choices.
    pub fn label(self) -> &'static str {
        match self {
            Self::Ascending => "ascending",
            Self::Descending => "descending",
        }
    }
}
/// A sort request for one column in the table's current layout.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sort {
    /// Zero-based column index after applying the configured column order.
    pub column: usize,
    /// Order to apply to the column's keys.
    pub direction: Direction,
}
impl Sort {
    /// Requests ascending order for the zero-based `column` index.
    pub const fn ascending(column: usize) -> Self {
        Self {
            column,
            direction: Direction::Ascending,
        }
    }
}
/// One column and direction offered by the sort picker.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SortChoice {
    /// Request to apply when the user accepts this choice.
    pub sort: Sort,
    /// Column title without a direction indicator.
    pub column_name: String,
    /// Picker text combining the title, arrow and direction name.
    pub label: String,
}
/// Binds `s` to `Action::Sort` in normal mode for the given pane.
pub fn sort_binding(pane: PaneId) -> Binding {
    Binding::new(vec![Key::char(SORT_KEY)], Action::Sort, "Sort by column")
        .pane(pane)
        .command_scope(CommandScope::Pane)
}

pub(super) fn ranks<K: Ord>(keys: impl Iterator<Item = K>) -> Vec<usize> {
    let mut values: Vec<_> = keys.enumerate().collect();
    // Equal keys share a rank. The stable sort happens later, in display order.
    values.sort_unstable_by(|a, b| a.1.cmp(&b.1));
    let mut ranks = vec![0; values.len()];
    let mut rank = 0;
    let mut previous = None;
    for (index, key) in values {
        if previous.as_ref().is_some_and(|before| before != &key) {
            rank += 1;
        }
        previous = Some(key);
        ranks[index] = rank;
    }
    ranks
}
