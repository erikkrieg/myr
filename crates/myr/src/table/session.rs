use super::{ColumnSizing, Sort, Table};
use crate::{
    Widget,
    focus::Mode,
    input::TextInput,
    interaction::FilterSession,
    keys::Action,
    picker::{Item, Picker},
    selection::{Motion, Rows},
    widget::{Event, Outcome, View},
};
use ratatui::Frame;
use std::{collections::BTreeSet, sync::Arc, time::Instant};

/// Choose whether input filters the local picker or requests a host projection.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Filtering {
    /// Match local items and reapply the enabled sort. This is the default.
    #[default]
    Picker,
    /// The host must call [`TableSession::replace`] after each query change,
    /// including cancellation, before rendering or sorting.
    Application,
}

/// Retained table interaction, independent of pane placement and domain data.
pub struct TableSession<Id: Ord> {
    /// Formatted cells and sort ranks for the rows the session can display.
    pub table: Table<Id>,
    /// Searchable items, query and selection. Every visible ID needs a formatted table row.
    pub picker: Picker<Id>,
    /// Filter draft and saved state for cancellation, present only while editing.
    pub filter: Option<FilterSession<Rows<Id>>>,
    /// Sort choice retained while sorting is disabled. Use `set_sort` to reorder visible rows.
    pub sort: Option<Sort>,
    /// Determines who supplies matching rows when the query changes.
    pub filtering: Filtering,
}
impl<Id: Ord + Clone> TableSession<Id> {
    /// Take ownership of the formatted table and picker, apply the enabled
    /// default sort and focus the first visible ID. An empty view has no cursor.
    ///
    /// Use stable IDs across both inputs. Construction checks **visible** IDs.
    /// With the default [`Filtering::Picker`], supply cells for every searchable
    /// item since clearing the query can reveal hidden items. For a partial
    /// projection, set `session.filtering` to [`Filtering::Application`] and
    /// call [`Self::replace`] with the host's matches when the query changes.
    ///
    /// [`Table::new`] formats all supplied rows and ranks sortable columns.
    /// Keep the session between frames. [`Self::replace_items`] refreshes local
    /// data while retaining the query and surviving marks. Wrap the session in
    /// [`TableWidget`](super::TableWidget) for controls and key bindings.
    ///
    /// # Errors
    ///
    /// Returns a diagnostic if a visible ID lacks a table row or the initial
    /// sort cannot be applied. The table and picker are consumed even on error.
    ///
    /// # Examples
    ///
    /// ```
    /// use myr::{picker::{Item, Picker}, table::{Column, Direction, Table, TableSession}};
    ///
    /// let table = || Table::new(
    ///     vec![Column::text("Rank", |n: &u32| n.to_string().into())
    ///         .sort_by(|n| *n).default_sort(Direction::Ascending)],
    ///     vec![(10, 2), (20, 1)], None,
    /// );
    /// let missing = Picker::new(vec![Item::new(30, "Other", "")])?;
    /// assert!(TableSession::new(table()?, missing).is_err());
    ///
    /// let mut picker = Picker::new(vec![
    ///     Item::new(10, "Beta", ""), Item::new(20, "Alpha", ""),
    /// ])?;
    /// picker.rows.mark(10);
    /// let session = TableSession::new(table()?, picker)?;
    /// assert_eq!(session.picker.rows.current(), Some(&20));
    /// assert_eq!(session.picker.rows.action_targets(), [10]);
    /// # Ok::<(), &'static str>(())
    /// ```
    pub fn new(table: Table<Id>, mut picker: Picker<Id>) -> Result<Self, &'static str> {
        Self::validate_rows(&table, &picker)?;
        table.sort(&mut picker.rows, None)?;
        picker.rows.move_cursor(Motion::First);
        let sort = table.default_sort();
        Ok(Self {
            table,
            picker,
            filter: None,
            sort,
            filtering: Filtering::Picker,
        })
    }
    fn validate_rows(table: &Table<Id>, picker: &Picker<Id>) -> Result<(), &'static str> {
        if !Self::contains_rows(table, picker.rows.ids().iter()) {
            return Err("Picker rows must belong to the table");
        }
        Ok(())
    }
    pub(super) fn contains_rows<'a>(
        table: &Table<Id>,
        mut ids: impl Iterator<Item = &'a Id> + Clone,
    ) -> bool
    where
        Id: 'a,
    {
        ids.clone().eq(table.rows.keys()) || ids.all(|id| table.rows.contains_key(id))
    }
    /// Returns `Filter` while editing, `Visual` during range selection and `Normal` otherwise.
    pub fn mode(&self) -> Mode {
        if self.filter.is_some() {
            Mode::Filter
        } else if self.picker.rows.is_visual() {
            Mode::Visual
        } else {
            Mode::Normal
        }
    }
    /// Sorts visible rows and saves the choice, including the rows restored by Escape
    /// during local filtering. The cursor follows its ID, explicit marks survive and
    /// any visual range ends. Returns an error if sorting is disabled, the column is
    /// unknown or unsortable, or a required ID is missing from the table.
    pub fn set_sort(&mut self, sort: Sort) -> Result<(), &'static str> {
        let filter = self
            .filter
            .as_mut()
            .filter(|_| self.filtering == Filtering::Picker);
        Self::sort_views(&self.table, &mut self.picker.rows, filter, sort)?;
        self.sort = Some(sort);
        Ok(())
    }
    fn sort_views(
        table: &Table<Id>,
        rows: &mut Rows<Id>,
        filter: Option<&mut FilterSession<Rows<Id>>>,
        sort: Sort,
    ) -> Result<(), &'static str> {
        // Validate both orders before publishing either. Reordering unique IDs preserves uniqueness.
        let ids = table.sorted_ids(rows.ids(), sort)?;
        if let Some(filter) = filter {
            filter.update_snapshot(|_, saved| table.sort(saved, sort))?;
        }
        rows.set_visible(ids)
    }
    /// Disabling sorting preserves the row order and sort choice. Enabling it reapplies
    /// the saved choice or default. If a sortable table lacks a default or the sort
    /// fails, the method returns an error and keeps the previous setting.
    pub fn set_sorting_enabled(&mut self, enabled: bool) -> Result<(), &'static str> {
        let previous = self.table.sorting_enabled;
        self.table.set_sorting_enabled(enabled)?;
        if let Some(default) = self.table.default_sort()
            && let Err(error) = self.set_sort(self.sort.unwrap_or(default))
        {
            self.table.sorting_enabled = previous;
            return Err(error);
        }
        Ok(())
    }
    fn apply_sort(&mut self) -> Result<(), &'static str> {
        if self.table.sorting_enabled() {
            self.table.sort(&mut self.picker.rows, self.sort)?;
            self.sort = self.sort.or(self.table.default_sort());
        }
        Ok(())
    }
    /// Replace a host projection, keeping cursor, marks, filter draft and sort choice.
    /// `visible` may use application-specific filtering and totals. Include all records
    /// in the picker. Marked rows and rows saved for filter cancellation may be
    /// omitted only if their cached cells, picker items and ordered column titles
    /// are unchanged. Supply fresh cells for changes, even outside the search index.
    /// Missing or incompatible cells for these rows leave the session unchanged.
    pub fn replace(
        &mut self,
        mut table: Table<Id>,
        mut picker: Picker<Id>,
        visible: Vec<Id>,
    ) -> Result<(), &'static str> {
        if visible
            .iter()
            .any(|id| picker.item(id).is_none() || !table.rows.contains_key(id))
        {
            return Err("Visible rows must belong to the table and picker");
        }
        picker.rows = self.projected_rows(&table, &picker, visible)?;
        picker.query = self.picker.query.clone();
        self.retain_cells(&mut table, &picker)?;
        if let Some(filter) = &mut self.filter {
            filter.update_snapshot(|_, snapshot| {
                let ids = snapshot
                    .ids()
                    .iter()
                    .filter(|id| picker.item(id).is_some())
                    .cloned()
                    .collect();
                snapshot.retain_marks(|id| picker.item(id).is_some());
                snapshot.set_visible(ids).expect("retained IDs stay unique");
            });
        }
        self.picker = picker;
        self.install_table(Some(table));
        Ok(())
    }
    fn projected_rows(
        &self,
        table: &Table<Id>,
        picker: &Picker<Id>,
        visible: Vec<Id>,
    ) -> Result<Rows<Id>, &'static str> {
        Self::validate_sort(self.sort, table)?;
        let mut rows = self
            .picker
            .rows
            .projected(visible, |ids| match table.default_sort() {
                Some(default) => table.sorted_ids(&ids, self.sort.unwrap_or(default)),
                None => Ok(ids),
            })?;
        rows.retain_marks(|id| picker.item(id).is_some());
        Ok(rows)
    }
    pub(super) fn validate_sort(
        choice: Option<Sort>,
        table: &Table<Id>,
    ) -> Result<(), &'static str> {
        if let Some(sort) = choice
            && table
                .sort_ranks
                .get(sort.column)
                .is_none_or(Option::is_none)
        {
            return Err("Retained sort is not available in the replacement table");
        }
        Ok(())
    }
    fn retain_cells(
        &mut self,
        table: &mut Table<Id>,
        picker: &Picker<Id>,
    ) -> Result<(), &'static str> {
        let omitted = |id: &Id| {
            if table.rows.contains_key(id) {
                return None;
            }
            picker.item(id).map(|item| &item.id)
        };
        let mut required: BTreeSet<_> = picker.rows.marked().iter().filter_map(omitted).collect();
        if let Some(filter) = &mut self.filter {
            filter.update_snapshot(|_, snapshot| {
                required.extend(
                    snapshot
                        .marked()
                        .iter()
                        .chain(snapshot.ids())
                        .filter_map(omitted),
                );
            });
        }
        let same_columns = self
            .table
            .columns
            .iter()
            .map(|column| &column.title)
            .eq(table.columns.iter().map(|column| &column.title));
        let available = |id: &Id| {
            same_columns
                && self.picker.item(id) == picker.item(id)
                && self.table.copy_cells(id).is_some()
        };
        if !required.iter().copied().all(available) {
            return Err("Supply fresh cells for marked or saved rows that cannot be reused");
        }
        // Move only after validation so a failed refresh leaves both selections intact.
        table.copy_only.clear();
        for id in required {
            let (id, cells) = Arc::get_mut(&mut self.table.rows)
                .and_then(|rows| rows.remove_entry(id))
                .or_else(|| self.table.copy_only.remove_entry(id))
                .unwrap_or_else(|| (id.clone(), self.table.rows[id].clone()));
            table.copy_only.insert(id, cells);
        }
        Ok(())
    }
    fn install_table(&mut self, replacement: Option<Table<Id>>) {
        if let Some(table) = replacement {
            self.table = table;
        }
        self.sort = self.sort.or(self.table.default_sort());
    }
    /// Replace locally filtered items, preserving the query, cursor and cancel snapshot.
    /// Use `replace` when the application supplies a filtered projection.
    pub fn replace_items(
        &mut self,
        table: Table<Id>,
        items: Vec<Item<Id>>,
    ) -> Result<(), &'static str> {
        self.update_items(Some(table), items)
    }
    fn validate_index(&self, table: &Table<Id>, picker: &Picker<Id>) -> Result<(), &'static str> {
        if self.filtering != Filtering::Picker {
            return Err("Application filtering requires an explicit visible projection");
        }
        if !Self::contains_rows(table, picker.items().iter().map(|item| &item.id)) {
            return Err("Picker rows must belong to the table");
        }
        Ok(())
    }
    pub(super) fn update_items(
        &mut self,
        replacement: Option<Table<Id>>,
        items: Vec<Item<Id>>,
    ) -> Result<(), &'static str> {
        let changed = (self.picker.items() != items)
            .then(|| Picker::indexed(items))
            .transpose()?;
        self.update_index(replacement, changed)
    }
    pub(super) fn update_index(
        &mut self,
        replacement: Option<Table<Id>>,
        changed: Option<Picker<Id>>,
    ) -> Result<(), &'static str> {
        let table = replacement.as_ref().unwrap_or(&self.table);
        let picker = changed.as_ref().unwrap_or(&self.picker);
        self.validate_index(table, picker)?;
        let query = self.picker.query.value();
        let visible = picker.matching_ids(query);
        let projected = self.projected_rows(table, picker, visible)?;
        if let Some(filter) = &mut self.filter {
            filter.update_snapshot(|saved, rows| {
                rows.retain_marks(|id| picker.item(id).is_some());
                if saved == query {
                    rows.set_visible(projected.ids().to_vec())
                        .expect("Validated item IDs");
                } else {
                    rows.set_visible(picker.matching_ids(saved))
                        .expect("Validated item IDs");
                    if table.sorting_enabled() {
                        table.sort(rows, self.sort).expect("Retained table sort");
                    }
                }
            });
        }
        if let Some(mut updated) = changed {
            updated.query = std::mem::take(&mut self.picker.query);
            self.picker = updated;
        }
        self.picker.rows = projected;
        self.install_table(replacement);
        Ok(())
    }
    pub(super) fn refresh_cells(&mut self, table: Table<Id>) -> Result<(), &'static str> {
        self.validate_index(&table, &self.picker)?;
        Self::validate_sort(self.sort, &table)?;
        let sort = self.sort.or(table.default_sort());
        if table.sorting_enabled()
            && let Some(choice) = sort
            && (!self.table.sorting_enabled()
                || self.sort.is_none()
                || table.rank_ids != self.table.rank_ids
                || table.sort_ranks.get(choice.column) != self.table.sort_ranks.get(choice.column))
        {
            Self::sort_views(&table, &mut self.picker.rows, self.filter.as_mut(), choice)?;
        }
        self.sort = sort;
        self.table = table;
        Ok(())
    }
    pub(super) fn clear_selection(&mut self) {
        self.picker.rows.clear_marks();
        if let Some(filter) = &mut self.filter {
            filter.update_snapshot(|_, rows| rows.clear_marks());
        }
    }
    /// Starts editing the query, cancelling any visual range and saving the query and
    /// row state. Calling this again during editing keeps the original snapshot.
    pub fn begin_filter(&mut self) {
        if self.filter.is_none() {
            self.picker.rows.cancel_visual();
            self.filter = Some(FilterSession::new(
                self.picker.query.value(),
                self.picker.rows.clone(),
            ));
        }
    }
    /// Ends editing and keeps the current query and results without activating a row.
    pub fn accept_filter(&mut self) {
        self.filter = None;
        self.table
            .copy_only
            .retain(|id, _| self.picker.rows.marked().contains(id));
    }
    /// Restores the saved query, visible IDs, cursor, marks and scroll position, then
    /// ends editing. With `replace_items`, cancellation uses the latest records.
    ///
    /// With [`Filtering::Application`], call [`Self::replace`] for the restored query
    /// before rendering or sorting. Cached cells can restore rows, but totals and
    /// sort ranks belong to the last projection. Restoring any omitted row
    /// disables sorting until the host supplies a fresh table.
    pub fn cancel_filter(&mut self) {
        if let Some(filter) = self.filter.take() {
            let (query, rows) = filter.cancel();
            self.restore_cells(&rows);
            self.picker.query = TextInput::new(query);
            self.picker.rows = rows;
        }
    }
    fn restore_cells(&mut self, rows: &Rows<Id>) {
        if self.table.copy_only.is_empty() {
            return;
        }
        for id in rows.ids() {
            let Some((id, cells)) = self.table.copy_only.remove_entry(id) else {
                continue;
            };
            // Cached display cells have no typed ranks in the current projection.
            self.table.sorting_enabled = false;
            if let ColumnSizing::Dataset(widths) = &mut self.table.sizing {
                for (width, cell) in widths.iter_mut().zip(&cells) {
                    *width = (*width).max(cell.width());
                }
            }
            Arc::make_mut(&mut self.table.rows).insert(id, cells);
        }
        self.table.measure_columns();
    }
    pub(super) fn clear_filter(&mut self) {
        self.cancel_filter();
        if !self.picker.query.value().is_empty() {
            self.picker.query = TextInput::default();
            self.apply_query();
        }
    }
    fn refresh_filter(&mut self) {
        let input = &self.filter.as_ref().unwrap().input;
        let changed = self.picker.query.value() != input.value();
        self.picker.query.clone_from(input);
        if changed {
            self.apply_query();
        }
    }
    fn apply_query(&mut self) {
        if self.filtering == Filtering::Application {
            return;
        }
        let current = self.picker.rows.current().cloned();
        self.picker.refresh();
        if let Some(id) = current {
            self.picker.rows.select(&id);
        }
        if self.apply_sort().is_err() {
            self.sort = self.table.default_sort();
            let _ = self.apply_sort();
        }
    }
}
impl<Id: Ord + Clone> Widget for TableSession<Id> {
    fn copy_regions(&self) -> Option<Vec<ratatui::layout::Rect>> {
        Some(self.table.copy_regions(&self.picker.rows))
    }
    fn copy_text(&self) -> Option<String> {
        Some(self.table.copy_text(&self.picker.rows))
    }
    fn context(&self, pane: crate::focus::PaneId) -> Option<crate::focus::Context> {
        Some(crate::focus::Context {
            pane,
            kind: crate::focus::Kind::Rows,
            mode: self.mode(),
        })
    }
    type Settings = ();
    type Message = Id;
    fn render(&mut self, frame: &mut Frame, view: View) {
        self.table.view(&mut self.picker.rows).render_sorted(
            frame,
            view,
            self.sort.or(self.table.default_sort()),
        );
    }
    fn event(&mut self, event: Event, now: Instant) -> Outcome<Id> {
        if self.filter.is_some() {
            match event {
                Event::Action(Action::Escape, _) => self.cancel_filter(),
                Event::Action(Action::Accept, _) => self.accept_filter(),
                Event::Key(key) => {
                    self.filter.as_mut().unwrap().input.edit(key);
                    self.refresh_filter();
                }
                Event::Paste(text) => {
                    self.filter.as_mut().unwrap().input.insert(&text);
                    self.refresh_filter();
                }
                _ => return Outcome::Ignored,
            }
            return Outcome::Handled;
        }
        match event {
            Event::Action(Action::Filter, _) => self.begin_filter(),
            Event::Action(Action::Visual, _) => {
                self.picker.rows.begin_visual();
            }
            Event::Action(Action::Toggle, _) => {
                if self.picker.rows.is_visual() {
                    self.picker.rows.commit_visual();
                    self.picker.rows.cancel_visual();
                } else {
                    self.picker.rows.toggle();
                }
            }
            Event::Action(Action::Escape, _) => {
                if !self.picker.rows.is_visual() && self.picker.rows.marked().is_empty() {
                    return Outcome::Ignored;
                }
                self.picker.rows.clear_marks();
                self.picker.rows.cancel_visual();
            }
            _ => return self.table.view(&mut self.picker.rows).event(event, now),
        }
        Outcome::Handled
    }
    fn configure(&mut self, _: &()) {}
}
