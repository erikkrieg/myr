use crate::scroll::{ScrollMetrics, ScrollState};
use ratatui::layout::{Position, Rect};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Motion {
    Up(usize),
    Down(usize),
    First,
    Last,
    Line(usize),
}

/// Marks survive filtering and reordering because they refer to record IDs.
#[derive(Clone, Debug)]
pub struct Rows<Id: Ord> {
    ids: Vec<Id>,
    indices: BTreeMap<Id, usize>,
    cursor: usize,
    view: ScrollState,
    marked: BTreeSet<Id>,
    anchor: Option<usize>,
    rendered_rows: Vec<(Rect, Id, Vec<Rect>)>,
}
impl<Id: Ord + Clone> Default for Rows<Id> {
    fn default() -> Self {
        Self::new(vec![]).unwrap()
    }
}
impl<Id: Ord + Clone> Rows<Id> {
    pub fn new(ids: Vec<Id>) -> Result<Self, &'static str> {
        let mut state = Self {
            ids: vec![],
            indices: BTreeMap::new(),
            cursor: 0,
            view: ScrollState::default(),
            marked: BTreeSet::new(),
            anchor: None,
            rendered_rows: vec![],
        };
        state.set_visible(ids)?;
        Ok(state)
    }
    pub fn set_visible(&mut self, ids: Vec<Id>) -> Result<(), &'static str> {
        let indices: BTreeMap<_, _> = ids
            .iter()
            .cloned()
            .enumerate()
            .map(|(i, id)| (id, i))
            .collect();
        if indices.len() != ids.len() {
            return Err("Duplicate row identity");
        }
        let cursor = self
            .current()
            .and_then(|id| indices.get(id))
            .copied()
            .unwrap_or(0);
        self.rendered_rows.clear();
        self.ids = ids;
        self.indices = indices;
        self.cursor = cursor;
        self.view
            .restore_offset(self.view.offset().min(self.cursor));
        self.anchor = None;
        Ok(())
    }
    pub(crate) fn projected(&self, ids: Vec<Id>) -> Result<Self, &'static str> {
        let mut rows = Self::new(ids)?;
        if let Some(id) = self.current() {
            rows.select(id);
        }
        rows.view = self.view.clone();
        rows.view
            .restore_offset(self.view.offset().min(rows.cursor));
        rows.marked = self.marked.clone();
        Ok(rows)
    }
    /// The last rendered body rows only; headers, padding, totals and scrollbars are excluded.
    pub fn row_at(&self, position: Position) -> Option<&Id> {
        self.rendered_rows
            .iter()
            .find(|(area, _, _)| area.contains(position))
            .map(|(_, id, _)| id)
    }
    /// Clear stale hit targets before a layout pass that may hide this table.
    pub fn clear_row_areas(&mut self) {
        self.rendered_rows.clear();
    }
    pub(crate) fn set_row_area(&mut self, area: Rect, id: Id, cells: Vec<Rect>) {
        self.rendered_rows.push((area, id, cells));
    }
    pub(crate) fn copy_regions(&self) -> Vec<Rect> {
        self.rendered_rows
            .iter()
            .filter(|(_, id, _)| {
                if self.has_selection() {
                    self.is_marked(id)
                } else {
                    self.current() == Some(id)
                }
            })
            .flat_map(|(_, _, cells)| cells.iter().copied())
            .collect()
    }
    fn has_selection(&self) -> bool {
        self.is_visual() || !self.marked.is_empty()
    }
    pub(crate) fn copy_targets(&self) -> impl Iterator<Item = &Id> {
        let selected = self.has_selection();
        let visible = if selected { self.ids() } else { &[] };
        let hidden = self
            .marked
            .iter()
            .filter(move |id| !self.indices.contains_key(*id));
        self.current()
            .filter(|_| !selected)
            .into_iter()
            .chain(visible.iter().filter(move |id| self.is_marked(id)))
            .chain(hidden)
    }
    pub fn ids(&self) -> &[Id] {
        &self.ids
    }
    pub fn current(&self) -> Option<&Id> {
        self.ids.get(self.cursor)
    }
    pub fn cursor(&self) -> usize {
        self.cursor
    }
    pub fn marked(&self) -> &BTreeSet<Id> {
        &self.marked
    }
    /// Explicit marks and visual ranges take precedence over the cursor, including hidden marks.
    pub fn action_targets(&self) -> Vec<Id> {
        let mut selected = self.marked.clone();
        if let Some(start) = self.anchor {
            selected.extend(
                self.ids[start.min(self.cursor)..=start.max(self.cursor)]
                    .iter()
                    .cloned(),
            );
        }
        if selected.is_empty() {
            self.current().cloned().into_iter().collect()
        } else {
            selected.into_iter().collect()
        }
    }
    pub fn hidden_marks(&self) -> usize {
        self.marked
            .iter()
            .filter(|id| !self.indices.contains_key(*id))
            .count()
    }
    pub fn select(&mut self, id: &Id) -> bool {
        if let Some(i) = self.indices.get(id) {
            self.cursor = *i;
            true
        } else {
            false
        }
    }
    pub fn move_cursor(&mut self, motion: Motion) {
        let last = self.ids.len().saturating_sub(1);
        self.cursor = match motion {
            Motion::Up(n) => self.cursor.saturating_sub(n),
            Motion::Down(n) => self.cursor.saturating_add(n).min(last),
            Motion::First => 0,
            Motion::Last => last,
            Motion::Line(n) => n.saturating_sub(1).min(last),
        };
    }
    pub fn mark(&mut self, id: Id) {
        self.marked.insert(id);
    }
    pub fn toggle(&mut self) {
        if let Some(id) = self.current().cloned()
            && !self.marked.remove(&id)
        {
            self.marked.insert(id);
        }
    }
    pub fn begin_visual(&mut self) {
        if self.current().is_some() {
            self.anchor = Some(self.cursor);
        }
    }
    pub fn is_visual(&self) -> bool {
        self.anchor.is_some()
    }
    pub fn cancel_visual(&mut self) {
        self.anchor = None;
    }
    pub fn commit_visual(&mut self) {
        if let Some(start) = self.anchor.take() {
            self.marked.extend(
                self.ids[start.min(self.cursor)..=start.max(self.cursor)]
                    .iter()
                    .cloned(),
            );
        }
    }
    pub fn is_marked(&self, id: &Id) -> bool {
        self.marked.contains(id)
            || self
                .anchor
                .zip(self.indices.get(id))
                .is_some_and(|(start, i)| {
                    (start.min(self.cursor)..=start.max(self.cursor)).contains(i)
                })
    }
    pub fn clear_marks(&mut self) {
        self.marked.clear();
        self.anchor = None;
    }
    pub fn retain_marks(&mut self, mut exists: impl FnMut(&Id) -> bool) {
        self.marked.retain(|id| exists(id));
    }
    pub fn scroll(&mut self, amount: i32) -> bool {
        if !self.view.scroll(amount) {
            return false;
        }
        let start = self.view.offset();
        let end = start
            .saturating_add(self.view.visible())
            .min(self.ids.len());
        if start < end {
            self.cursor = self.cursor.clamp(start, end - 1);
        }
        true
    }
    pub fn scroll_metrics(&self) -> ScrollMetrics {
        self.view.metrics()
    }
    pub fn viewport(&mut self, height: usize) -> std::ops::Range<usize> {
        self.view.update(self.ids.len(), height);
        if height == 0 {
            return 0..0;
        }
        self.view.follow(self.cursor);
        let start = self.view.offset();
        start..start.saturating_add(height).min(self.ids.len())
    }
}
