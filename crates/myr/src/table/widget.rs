use super::{Table, TableCursor};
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
impl<Id: Ord + Clone> TableView<'_, Id> {
    pub(super) fn render_sorted(
        &mut self,
        frame: &mut Frame,
        view: View,
        sort: Option<super::Sort>,
    ) {
        let cursor = if view.focused {
            TableCursor::Active
        } else if view.theme.interface_style() == crate::theme::InterfaceStyle::Classic {
            TableCursor::Hidden
        } else {
            TableCursor::Inactive
        };
        let row = self
            .table
            .render_sorted(frame, view.area, self.rows, cursor, view.theme, sort);
        if view.bordered {
            crate::pane::table_row_marker(frame, view.outer, row, view.theme, view.focused);
        }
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
        self.render_sorted(frame, view, None);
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        pane::Pane,
        render::Surface,
        table::Column,
        theme::{InterfaceStyle, Theme},
    };

    #[test]
    fn leaving_a_table_keeps_a_quiet_selection_in_the_alternate_styles() {
        let table = Table::new(
            vec![Column::text("Name", |s: &&str| (*s).into()).unsortable()],
            vec![(1, "first"), (2, "second")],
            None,
        )
        .unwrap()
        .without_header();
        let mut rows = Rows::new(vec![1, 2]).unwrap();
        rows.select(&2);
        let mut surface = Surface::new(32, 6);
        for style in InterfaceStyle::ALL {
            let theme = Theme::new(true).with_interface_style(style);
            let mut draw = |focused| {
                let buffer = surface.draw(|frame| {
                    Pane::new("Items")
                        .focused(focused)
                        .with_widget(table.view(&mut rows))
                        .draw(frame, frame.area(), theme);
                });
                if style == InterfaceStyle::Desktop {
                    assert_eq!(buffer[(9, 2)].bg, buffer[(9, 1)].bg);
                }
                let row = |y: u16| (1..10).map(|x| buffer[(x, y)].style()).collect::<Vec<_>>();
                (row(1), row(2))
            };
            let (plain, inactive) = draw(false);
            assert_eq!(
                plain == inactive,
                style == InterfaceStyle::Classic,
                "{style:?}"
            );
            let (_, active) = draw(true);
            assert_ne!(active, inactive, "{style:?}");
            assert_eq!(rows.current(), Some(&2));
        }
    }
}
