use super::Table;
use crate::{
    Widget,
    keys::Action,
    selection::Rows,
    widget::{Event, Outcome, View},
};
use ratatui::Frame;
use std::time::Instant;

/// Borrowed interactive table content; row identity and selection survive pane reconstruction.
pub struct TableView<'a, Id: Ord> {
    /// Formatted cells to draw and copy by row ID.
    pub table: &'a Table<Id>,
    /// Caller-owned display order, cursor, marks and viewport shared across frames.
    pub rows: &'a mut Rows<Id>,
}
impl<Id: Ord + Clone> Table<Id> {
    /// Borrows the table and row state as a widget. `Action::Accept` sends the focused
    /// ID when present, even if other rows are marked.
    pub fn view<'a>(&'a self, rows: &'a mut Rows<Id>) -> TableView<'a, Id> {
        TableView { table: self, rows }
    }
}
impl<Id: Ord + Clone> Widget for TableView<'_, Id> {
    type Settings = ();
    type Message = Id;
    fn copy_regions(&self) -> Option<Vec<ratatui::layout::Rect>> {
        Some(self.table.copy_regions(self.rows))
    }
    fn copy_text(&self) -> Option<String> {
        Some(self.table.copy_text(self.rows))
    }
    fn render(&mut self, frame: &mut Frame, view: View) {
        let row = self
            .table
            .render(frame, view.area, self.rows, view.focused, view.theme);
        if view.bordered {
            crate::pane::row_marker(frame, view.outer, row, view.theme);
        }
    }
    fn event(&mut self, event: Event, _: Instant) -> Outcome<Id> {
        let Event::Action(action, count) = event else {
            return Outcome::Ignored;
        };
        if action == Action::Accept {
            return self
                .rows
                .current()
                .cloned()
                .map(Outcome::Message)
                .unwrap_or(Outcome::Handled);
        }
        let Some(motion) = crate::widget::motion(action, count, self.rows.scroll_metrics().visible)
        else {
            return Outcome::Ignored;
        };
        self.rows.move_cursor(motion);
        Outcome::Handled
    }
    fn configure(&mut self, _: &()) {}
}
