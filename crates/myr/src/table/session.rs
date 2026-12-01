use super::{Sort, Table};
use crate::{
    Widget,
    focus::Mode,
    input::TextInput,
    interaction::FilterSession,
    keys::Action,
    picker::Picker,
    selection::{Motion, Rows},
    widget::{Event, Outcome, View},
};
use ratatui::Frame;
use std::time::Instant;

/// Choose whether input filters the local picker or requests a host projection.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Filtering {
    #[default]
    Picker,
    Application,
}

/// Retained table interaction, independent of pane placement and domain data.
pub struct TableSession<Id: Ord> {
    pub table: Table<Id>,
    pub picker: Picker<Id>,
    pub filter: Option<FilterSession<Rows<Id>>>,
    pub sort: Option<Sort>,
    pub filtering: Filtering,
}
impl<Id: Ord + Clone> TableSession<Id> {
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
        if picker
            .rows
            .ids()
            .iter()
            .any(|id| !table.rows.contains_key(id))
        {
            return Err("Picker rows must belong to the table");
        }
        Ok(())
    }
    pub fn mode(&self) -> Mode {
        if self.filter.is_some() {
            Mode::Filter
        } else if self.picker.rows.is_visual() {
            Mode::Visual
        } else {
            Mode::Normal
        }
    }
    pub fn set_sort(&mut self, sort: Sort) -> Result<(), &'static str> {
        self.table.sort(&mut self.picker.rows, sort)?;
        self.sort = Some(sort);
        self.picker.rows.cancel_visual();
        Ok(())
    }
    pub fn set_sorting_enabled(&mut self, enabled: bool) -> Result<(), &'static str> {
        let previous = self.table.sorting_enabled;
        self.table.set_sorting_enabled(enabled)?;
        if let Err(error) = self.apply_sort() {
            self.table.sorting_enabled = previous;
            return Err(error);
        }
        Ok(())
    }
    pub(super) fn apply_sort(&mut self) -> Result<(), &'static str> {
        if self.table.sorting_enabled() {
            self.table.sort(&mut self.picker.rows, self.sort)?;
            self.sort = self.sort.or(self.table.default_sort());
        }
        Ok(())
    }
    /// Replace a host projection, keeping cursor, marks, filter draft and sort choice.
    /// `visible` may use application-specific filtering and totals.
    pub fn replace(
        &mut self,
        table: Table<Id>,
        mut picker: Picker<Id>,
        visible: Vec<Id>,
    ) -> Result<(), &'static str> {
        let initial_selection = self.picker.rows.current().is_none();
        let mut rows = self.picker.rows.clone();
        if visible
            .iter()
            .any(|id| picker.item(id).is_none() || !table.rows.contains_key(id))
        {
            return Err("Visible rows must belong to the table and picker");
        }
        rows.retain_marks(|id| picker.item(id).is_some());
        rows.set_visible(visible)?;
        if let Some(sort) = self.sort
            && table
                .sort_ranks
                .get(sort.column)
                .is_none_or(|ranks| ranks.is_none())
        {
            return Err("Retained sort is not available in the replacement table");
        }
        if table.sorting_enabled() {
            table.sort(&mut rows, self.sort)?;
            if initial_selection {
                rows.move_cursor(Motion::First);
            }
        }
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
        picker.query = self.picker.query.clone();
        picker.rows = rows;
        self.sort = self.sort.or(table.default_sort());
        self.table = table;
        self.picker = picker;
        self.picker.rows.cancel_visual();
        Ok(())
    }
    /// Replace locally filtered items, preserving the query, cursor and cancel snapshot.
    /// Use `replace` when the application supplies a filtered projection.
    pub fn replace_items(
        &mut self,
        table: Table<Id>,
        items: Vec<crate::picker::Item<Id>>,
    ) -> Result<(), &'static str> {
        if self.filtering != Filtering::Picker {
            return Err("Application filtering requires an explicit visible projection");
        }
        let snapshot = self
            .filter
            .is_some()
            .then(|| Picker::new(items.clone()))
            .transpose()?;
        let mut picker = Picker::new(items)?;
        Self::validate_rows(&table, &picker)?;
        picker.query = self.picker.query.clone();
        picker.refresh();
        let visible = picker.rows.ids().to_vec();
        self.replace(table, picker, visible)?;
        if let (Some(filter), Some(mut picker)) = (&mut self.filter, snapshot) {
            filter.update_snapshot(|query, rows| {
                picker.query = TextInput::new(query);
                picker.refresh();
                rows.set_visible(picker.rows.ids().to_vec())
                    .expect("Validated item IDs");
                rows.retain_marks(|id| picker.item(id).is_some());
                if self.table.sorting_enabled() {
                    self.table
                        .sort(rows, self.sort)
                        .expect("Retained table sort");
                }
            });
        }
        Ok(())
    }
    pub fn begin_filter(&mut self) {
        if self.filter.is_none() {
            self.picker.rows.cancel_visual();
            self.filter = Some(FilterSession::new(
                self.picker.query.value(),
                self.picker.rows.clone(),
            ));
        }
    }
    pub fn accept_filter(&mut self) {
        self.filter = None;
    }
    pub fn cancel_filter(&mut self) {
        if let Some(filter) = self.filter.take() {
            let (query, rows) = filter.cancel();
            self.picker.query = TextInput::new(query);
            self.picker.rows = rows;
        }
    }
    fn refresh_filter(&mut self) {
        let current = self.picker.rows.current().cloned();
        self.picker.query = self.filter.as_ref().unwrap().input.clone();
        if self.filtering == Filtering::Application {
            return;
        }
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
        Some(self.picker.rows.copy_regions())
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
        self.table.view(&mut self.picker.rows).render(frame, view);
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
