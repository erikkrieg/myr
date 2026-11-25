use crate::{
    input::TextInput,
    selection::{Motion, Rows},
};
use std::collections::BTreeMap;

#[derive(Clone, Debug)]
pub struct Item<Id> {
    pub id: Id,
    pub label: String,
    pub preview: String,
    search_terms: String,
}
impl<Id> Item<Id> {
    pub fn new(id: Id, label: impl Into<String>, preview: impl Into<String>) -> Self {
        Self {
            id,
            label: label.into(),
            preview: preview.into(),
            search_terms: String::new(),
        }
    }
    pub fn search_terms(mut self, terms: impl Into<String>) -> Self {
        self.search_terms = terms.into();
        self
    }
}

#[derive(Debug)]
struct SearchText {
    label: Vec<char>,
    terms: Vec<char>,
    combined: Vec<char>,
}
impl SearchText {
    fn rank(&self, query: &[char]) -> Option<(bool, i64)> {
        [&self.label, &self.terms, &self.combined]
            .into_iter()
            .filter_map(|candidate| score(query, candidate))
            .max()
            .map(|score| (query == self.label, score))
    }
}

/// Matching is independent of rendering. Adapters can supply their own ranking
/// by setting visible IDs on Rows instead of using this small subsequence matcher.
#[derive(Debug)]
pub struct Picker<Id: Ord> {
    items: Vec<Item<Id>>,
    search: Vec<SearchText>,
    indices: BTreeMap<Id, usize>,
    pub query: TextInput,
    pub rows: Rows<Id>,
}
impl<Id: Ord + Clone> Picker<Id> {
    pub fn new(items: Vec<Item<Id>>) -> Result<Self, &'static str> {
        let search = items
            .iter()
            .map(|i| {
                let label = i.label.to_lowercase();
                let terms = i.search_terms.to_lowercase();
                let combined = if terms.is_empty() {
                    vec![]
                } else {
                    format!("{label} {terms}").chars().collect()
                };
                SearchText {
                    label: label.chars().collect(),
                    terms: terms.chars().collect(),
                    combined,
                }
            })
            .collect();
        let rows = Rows::new(items.iter().map(|i| i.id.clone()).collect())?;
        let indices = items
            .iter()
            .enumerate()
            .map(|(i, item)| (item.id.clone(), i))
            .collect();
        Ok(Self {
            items,
            search,
            indices,
            query: TextInput::default(),
            rows,
        })
    }
    pub fn items(&self) -> &[Item<Id>] {
        &self.items
    }
    pub fn item(&self, id: &Id) -> Option<&Item<Id>> {
        self.indices.get(id).map(|i| &self.items[*i])
    }
    pub fn current(&self) -> Option<&Item<Id>> {
        self.item(self.rows.current()?)
    }
    pub fn refresh(&mut self) {
        let query: Vec<_> = self
            .query
            .value()
            .to_lowercase()
            .chars()
            .filter(|c| !c.is_whitespace())
            .collect();
        let mut matches: Vec<_> = self
            .search
            .iter()
            .enumerate()
            .filter_map(|(i, search)| search.rank(&query).map(|rank| (i, rank)))
            .collect();
        matches.sort_by_key(|(i, score)| (std::cmp::Reverse(*score), *i));
        self.rows
            .set_visible(
                matches
                    .iter()
                    .map(|(i, _)| self.items[*i].id.clone())
                    .collect(),
            )
            .expect("Picker IDs validated on construction");
        self.rows.move_cursor(Motion::First);
    }
}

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
