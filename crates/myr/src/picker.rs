use crate::{
    input::TextInput,
    selection::{Motion, Rows},
};
use std::{collections::BTreeMap, sync::Arc};

/// A searchable choice with a stable ID and optional preview text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item<Id> {
    /// Unique key shared by the picker and its results table.
    pub id: Id,
    /// Display text searched alongside any extra terms.
    pub label: String,
    /// Details shown for the current item. The picker excludes this text from matching.
    pub preview: String,
    search_terms: String,
}
impl<Id> Item<Id> {
    /// Creates an item with no extra search terms. Pass an empty string to omit preview text.
    pub fn new(id: Id, label: impl Into<String>, preview: impl Into<String>) -> Self {
        Self {
            id,
            label: label.into(),
            preview: preview.into(),
            search_terms: String::new(),
        }
    }
    /// Replaces the extra text searched alongside the label, such as aliases or keywords.
    pub fn search_terms(mut self, terms: impl Into<String>) -> Self {
        self.search_terms = terms.into();
        self
    }
}

#[derive(Debug)]
struct SearchText {
    chars: Vec<char>,
    label_len: usize,
}
impl SearchText {
    fn new<Id>(item: &Item<Id>) -> Self {
        #[cfg(test)]
        tests::INDEXED_ITEMS.set(tests::INDEXED_ITEMS.get() + 1);

        fn append_lowercase(chars: &mut Vec<char>, value: &str) {
            if value.is_ascii() {
                chars.extend(
                    value
                        .bytes()
                        .map(|byte| char::from(byte.to_ascii_lowercase())),
                );
            } else {
                chars.extend(value.to_lowercase().chars());
            }
        }
        let mut chars = Vec::with_capacity(item.label.len() + item.search_terms.len() + 1);
        append_lowercase(&mut chars, &item.label);
        let label_len = chars.len();
        if !item.search_terms.is_empty() {
            chars.push(' ');
            append_lowercase(&mut chars, &item.search_terms);
        }
        Self { chars, label_len }
    }
    fn rank(&self, query: &[char]) -> Option<(bool, i64)> {
        let (label, suffix) = self.chars.split_at(self.label_len);
        let exact = query == label;
        let Some((_, terms)) = suffix.split_first() else {
            return score(query, label).map(|rank| (exact, rank));
        };
        [label, terms, self.chars.as_slice()]
            .into_iter()
            .filter_map(|candidate| score(query, candidate))
            .max()
            .map(|rank| (exact, rank))
    }
}

#[derive(Debug)]
pub(crate) struct Index<Id> {
    items: Vec<Item<Id>>,
    search: Vec<SearchText>,
    indices: BTreeMap<Id, usize>,
}

impl<Id: Ord + Clone> Index<Id> {
    pub(crate) fn new(items: Vec<Item<Id>>) -> Result<Arc<Self>, &'static str> {
        let indices: BTreeMap<_, _> = items
            .iter()
            .enumerate()
            .map(|(i, item)| (item.id.clone(), i))
            .collect();
        if indices.len() != items.len() {
            return Err("Duplicate row identity");
        }
        let search = items.iter().map(SearchText::new).collect();
        Ok(Arc::new(Self {
            items,
            search,
            indices,
        }))
    }
}

/// Matching is independent of rendering. Adapters can supply their own ranking
/// by setting visible IDs on Rows instead of using this small subsequence matcher.
#[derive(Debug)]
pub struct Picker<Id: Ord> {
    index: Arc<Index<Id>>,
    /// Editable search text. Call `refresh` after changing it to update the results.
    pub query: TextInput,
    /// Result IDs in display order, with the cursor and marks tracked by ID.
    pub rows: Rows<Id>,
}
impl<Id: Ord + Clone> Picker<Id> {
    /// Takes ownership of the items and shows them in input order with an empty query.
    /// Returns an error if two items share an ID.
    pub fn new(items: Vec<Item<Id>>) -> Result<Self, &'static str> {
        Ok(Self::indexed(items)?.all())
    }
    pub(crate) fn all(mut self) -> Self {
        self.rows
            .set_visible(
                self.index
                    .items
                    .iter()
                    .map(|item| item.id.clone())
                    .collect(),
            )
            .expect("Unique indexed item IDs");
        self
    }
    pub(crate) fn indexed(items: Vec<Item<Id>>) -> Result<Self, &'static str> {
        Ok(Self::from_index(Index::new(items)?))
    }
    pub(crate) fn from_index(index: Arc<Index<Id>>) -> Self {
        Self {
            index,
            query: TextInput::default(),
            rows: Rows::default(),
        }
    }
    /// Borrows all items in input order, including those hidden by the query.
    pub fn items(&self) -> &[Item<Id>] {
        &self.index.items
    }
    /// Looks up `id` even when filtered out. Returns `None` for an unknown ID.
    pub fn item(&self, id: &Id) -> Option<&Item<Id>> {
        self.index.indices.get(id).map(|i| &self.index.items[*i])
    }
    /// Borrows the item under the cursor, or returns `None` if there is no matching item.
    pub fn current(&self) -> Option<&Item<Id>> {
        self.item(self.rows.current()?)
    }
    /// Ranks matches and moves the cursor to the first result. Exact label matches
    /// rank first after lowercasing both strings and removing whitespace from the query.
    /// Ties keep input order. Explicit marks survive and any visual range ends.
    pub fn refresh(&mut self) {
        let ids = self.matching_ids(self.query.value());
        self.rows
            .set_visible(ids)
            .expect("Picker IDs validated on construction");
        self.rows.move_cursor(Motion::First);
    }
    pub(crate) fn matching_ids(&self, query: &str) -> Vec<Id> {
        let query: Vec<_> = query
            .to_lowercase()
            .chars()
            .filter(|c| !c.is_whitespace())
            .collect();
        // An empty label still ranks as an exact match for an empty query.
        if query.is_empty() && self.index.search.iter().all(|text| text.label_len > 0) {
            return self
                .index
                .items
                .iter()
                .map(|item| item.id.clone())
                .collect();
        }
        let mut matches: Vec<_> = self
            .index
            .search
            .iter()
            .enumerate()
            .filter_map(|(i, search)| search.rank(&query).map(|rank| (i, rank)))
            .collect();
        matches.sort_by_key(|(i, score)| (std::cmp::Reverse(*score), *i));
        matches
            .into_iter()
            .map(|(i, _)| self.index.items[i].id.clone())
            .collect()
    }
}

/// Returns whether the query characters occur in order, allowing gaps.
/// Both strings are lowercased and query whitespace is ignored. An empty query always matches.
pub fn fuzzy_matches(query: &str, candidate: &str) -> bool {
    let query: Vec<_> = query
        .to_lowercase()
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();
    let candidate: Vec<_> = candidate.to_lowercase().chars().collect();
    score(&query, &candidate).is_some()
}
fn score(query: &[char], candidate: &[char]) -> Option<i64> {
    let mut at = 0;
    let mut previous = None;
    let mut score = 0;
    for q in query {
        let relative = candidate.get(at..)?.iter().position(|c| c == q)?;
        let i = at + relative;
        score += 10;
        if i == 0 || !candidate[i - 1].is_alphanumeric() {
            score += 12;
        }
        if previous == Some(i.saturating_sub(1)) {
            score += 8;
        }
        score -= relative as i64;
        previous = Some(i);
        at = i + 1;
    }
    Some(score)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Widget,
        table::{Column, Table, TableSession},
        widget::Event,
    };
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    use std::{cell::Cell, time::Instant};

    thread_local! {
        pub(super) static INDEXED_ITEMS: Cell<usize> = const { Cell::new(0) };
    }

    #[test]
    fn draft_refresh_indexes_each_item_once_and_edits_reuse_it() {
        let table = Table::new(
            vec![Column::text("Row", |i: &u8| i.to_string().into()).unsortable()],
            vec![(1, 1), (2, 2), (3, 3)],
            None,
        )
        .unwrap();
        let items = vec![
            Item::new(1, "Café", "").search_terms("North"),
            Item::new(2, "", "").search_terms("Café"),
            Item::new(3, "South", ""),
        ];
        let picker = Picker::new(items.clone()).unwrap();
        let mut s = TableSession::new(table.clone(), picker).unwrap();
        s.begin_filter();
        s.event(Event::Paste("CAFÉ".into()), Instant::now());
        assert_eq!(s.picker.rows.ids(), &[1, 2]);
        INDEXED_ITEMS.set(0);
        s.replace_items(table.clone(), items.clone()).unwrap();
        assert_eq!(INDEXED_ITEMS.get(), 0);
        let mut items = items;
        items[2].label = "East".to_owned();
        s.replace_items(table, items).unwrap();
        assert_eq!(s.picker.item(&3).unwrap().label, "East");
        for c in ['n', 'o'] {
            let key = KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE);
            s.event(Event::Key(key), Instant::now());
            assert_eq!(s.picker.rows.ids(), &[1]);
        }
        s.cancel_filter();
        assert_eq!(s.picker.rows.ids(), &[2, 1, 3]);
        assert_eq!(INDEXED_ITEMS.get(), 3);
    }
}
