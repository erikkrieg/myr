use crate::scroll::{ScrollMetrics, ScrollState};
use ratatui::layout::{Position, Rect};
use std::collections::{BTreeMap, BTreeSet};

/// A relative move or absolute destination within an ordered list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Motion {
    /// Move toward the start by this many rows.
    Up(usize),
    /// Move toward the end by this many rows.
    Down(usize),
    /// Move to the first row.
    First,
    /// Move to the last row.
    Last,
    /// Move to a one-based line number. Zero also selects the first line.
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
    /// Takes IDs in display order and starts on the first row with no marks.
    /// An empty list is valid. Duplicate IDs return an error.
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
    /// Replaces the visible IDs in display order. The cursor follows its ID if present
    /// and otherwise moves to the first row. Explicit marks survive even when hidden,
    /// and any visual range ends. Duplicate IDs return an error without changing state.
    pub fn set_visible(&mut self, ids: Vec<Id>) -> Result<(), &'static str> {
        if ids != self.ids {
            let indices: BTreeMap<_, _> = ids
                .iter()
                .cloned()
                .enumerate()
                .map(|(i, id)| (id, i))
                .collect();
            if indices.len() != ids.len() {
                return Err("Duplicate row identity");
            }
            self.cursor = self
                .current()
                .and_then(|id| indices.get(id))
                .copied()
                .unwrap_or(0);
            self.indices = indices;
        }
        self.rendered_rows.clear();
        self.ids = ids;
        self.view
            .restore_offset(self.view.offset().min(self.cursor));
        self.anchor = None;
        Ok(())
    }
    pub(crate) fn projected(
        &self,
        ids: Vec<Id>,
        reorder: impl FnOnce(Vec<Id>) -> Result<Vec<Id>, &'static str>,
    ) -> Result<Self, &'static str> {
        // A missing cursor falls back to the first match before sorting.
        // An initially empty view starts at the first row after sorting.
        let position = self
            .current()
            .and_then(|id| ids.iter().position(|item| item == id))
            .unwrap_or(0);
        let focus = self.current().and(ids.get(position)).cloned();
        let mut rows = Self::new(reorder(ids)?)?;
        if let Some(id) = focus {
            rows.select(&id);
        }
        rows.view = self.view.clone();
        rows.view
            .restore_offset(self.view.offset().min(position).min(rows.cursor));
        rows.marked = self.marked.clone();
        Ok(rows)
    }
    pub(crate) fn restore_offset(&mut self, offset: usize) {
        self.view.restore_offset(offset.min(self.cursor));
    }
    pub(crate) fn visual_endpoints(&self) -> Option<(Id, Id)> {
        Some((self.ids.get(self.anchor?)?.clone(), self.current()?.clone()))
    }
    pub(crate) fn restore_visual(&mut self, anchor: &Id, cursor: &Id) {
        self.anchor = self
            .indices
            .get(anchor)
            .copied()
            .filter(|_| self.current() == Some(cursor));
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
    /// Yanks use the current row unless there are marks or a visual range.
    /// Visible targets come first in display order, followed by hidden marks in ID order.
    pub fn copy_targets(&self) -> impl Iterator<Item = &Id> {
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
    /// Borrows the visible IDs in display order, including rows outside the viewport.
    pub fn ids(&self) -> &[Id] {
        &self.ids
    }
    /// Returns the ID under the cursor, or `None` when no rows are visible.
    pub fn current(&self) -> Option<&Id> {
        self.ids.get(self.cursor)
    }
    /// Returns the zero-based index into `ids`, or zero for an empty list.
    pub fn cursor(&self) -> usize {
        self.cursor
    }
    /// Borrows explicit marks, including hidden IDs. A visual range adds marks only on commit.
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
    /// Counts marks whose IDs are absent from `ids`. Scrolling alone leaves this count unchanged.
    pub fn hidden_marks(&self) -> usize {
        self.marked
            .iter()
            .filter(|id| !self.indices.contains_key(*id))
            .count()
    }
    /// Moves the cursor to `id` and returns `true` if visible. Otherwise returns `false`.
    pub fn select(&mut self, id: &Id) -> bool {
        if let Some(i) = self.indices.get(id) {
            self.cursor = *i;
            true
        } else {
            false
        }
    }
    /// Applies `motion` in display order, stopping at the first or last visible row.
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
    /// Marks `id` even if it is absent from the visible list. Repeated calls keep one mark.
    pub fn mark(&mut self, id: Id) {
        self.marked.insert(id);
    }
    /// Toggles the explicit mark under the cursor. An empty list is unchanged.
    pub fn toggle(&mut self) {
        if let Some(id) = self.current().cloned()
            && !self.marked.remove(&id)
        {
            self.marked.insert(id);
        }
    }
    /// Starts or restarts an inclusive range at the cursor if a row is visible.
    pub fn begin_visual(&mut self) {
        if self.current().is_some() {
            self.anchor = Some(self.cursor);
        }
    }
    /// Returns whether a visual range is anchored and follows the cursor.
    pub fn is_visual(&self) -> bool {
        self.anchor.is_some()
    }
    /// Discards the visual range while keeping all explicit marks.
    pub fn cancel_visual(&mut self) {
        self.anchor = None;
    }
    /// Adds every ID from the anchor through the cursor to the marks and ends the range.
    pub fn commit_visual(&mut self) {
        if let Some(start) = self.anchor.take() {
            self.marked.extend(
                self.ids[start.min(self.cursor)..=start.max(self.cursor)]
                    .iter()
                    .cloned(),
            );
        }
    }
    /// Returns whether `id` has an explicit mark or lies in the active visual range.
    pub fn is_marked(&self, id: &Id) -> bool {
        self.marked.contains(id)
            || self
                .anchor
                .zip(self.indices.get(id))
                .is_some_and(|(start, i)| {
                    (start.min(self.cursor)..=start.max(self.cursor)).contains(i)
                })
    }
    /// Clears all explicit marks, including hidden ones, and cancels the visual range.
    pub fn clear_marks(&mut self) {
        self.marked.clear();
        self.anchor = None;
    }
    /// Keeps only explicit marks for which `exists` returns `true`. Check the full dataset
    /// to preserve marks hidden by a filter.
    pub fn retain_marks(&mut self, mut exists: impl FnMut(&Id) -> bool) {
        self.marked.retain(|id| exists(id));
    }
    /// Scrolls by a signed row count, down for positive values and up for negative ones.
    /// Keeps the cursor in view and returns whether the viewport moved.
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
    /// Returns the scroll offset, viewport height and total row count measured by `viewport`.
    pub fn scroll_metrics(&self) -> ScrollMetrics {
        self.view.metrics()
    }
    /// Updates the viewport to fit `height` body rows and follow the cursor.
    /// Returns the index range to draw from `ids`, or `0..0` for zero height.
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
