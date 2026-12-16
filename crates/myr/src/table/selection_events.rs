use super::{TableOptions, TableWidget};
use crate::{
    Widget,
    focus::{Context, Mode, PaneId},
    keys::Binding,
    widget::{Event, Outcome, View},
};
use crossterm::event::{MouseButton, MouseEventKind};
use ratatui::{Frame, layout::Position};
use std::{
    ops::{Deref, DerefMut},
    time::Instant,
};

/// Cursor changes request previews; activation requests opening or committing a row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SelectionEvent<Id> {
    /// The cursor moved to a different ID, or to `None` when no rows remain visible.
    Changed(Option<Id>),
    /// The user accepted this row. Other marked rows keep their marks.
    Activated(Id),
}

/// Opt-in notifications around the ordinary table interaction, including filtering.
/// Programmatic row changes remain under the application's control.
pub struct SelectionTable<Id: Ord> {
    table: TableWidget<Id>,
    hover: bool,
    click: bool,
}
impl<Id: Ord + Clone> TableWidget<Id> {
    /// Wraps the widget to report cursor changes and row activations separately.
    /// Hover selection and click activation both start disabled.
    pub fn with_selection_events(self) -> SelectionTable<Id> {
        SelectionTable {
            table: self,
            hover: false,
            click: false,
        }
    }
}
impl<Id: Ord> SelectionTable<Id> {
    /// Requires the terminal runner's opt-in hover reporting.
    pub fn with_hover_selection(mut self, enabled: bool) -> Self {
        self.hover = enabled;
        self
    }
    /// Activation still requires `TableOptions::activate`.
    pub fn with_click_activation(mut self, enabled: bool) -> Self {
        self.click = enabled;
        self
    }
}
impl<Id: Ord> Deref for SelectionTable<Id> {
    type Target = TableWidget<Id>;
    fn deref(&self) -> &Self::Target {
        &self.table
    }
}
impl<Id: Ord> DerefMut for SelectionTable<Id> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.table
    }
}
impl<Id: Ord + Clone> Widget for SelectionTable<Id> {
    type Settings = TableOptions;
    type Message = SelectionEvent<Id>;
    fn overlay_active(&self) -> bool {
        self.table.overlay_active()
    }
    fn copy_text(&self) -> Option<String> {
        self.table.copy_text()
    }
    fn copy_regions(&self) -> Option<Vec<ratatui::layout::Rect>> {
        self.table.copy_regions()
    }
    fn configure(&mut self, options: &TableOptions) {
        self.table.configure(options);
    }
    fn context(&self, pane: PaneId) -> Option<Context> {
        self.table.context(pane)
    }
    fn bindings(&self, pane: PaneId) -> Vec<Binding> {
        self.table.bindings(pane)
    }
    fn render(&mut self, frame: &mut Frame, view: View) {
        self.table.render(frame, view);
    }
    fn event(&mut self, event: Event, now: Instant) -> Outcome<Self::Message> {
        let before = self.table.session.picker.rows.current().cloned();
        if !self.table.is_editing()
            && self.table.session.mode() == Mode::Normal
            && let Event::Mouse(mouse) = &event
        {
            let position = Position::new(mouse.column, mouse.row);
            if ((self.hover && mouse.kind == MouseEventKind::Moved)
                || (self.click
                    && self.table.options().activate
                    && mouse.kind == MouseEventKind::Down(MouseButton::Left)))
                && let Some(id) = self.table.session.picker.rows.row_at(position).cloned()
            {
                self.table.session.picker.rows.select(&id);
                if mouse.kind == MouseEventKind::Down(MouseButton::Left) {
                    return Outcome::Message(SelectionEvent::Activated(id));
                }
                return if before.as_ref() != Some(&id) {
                    Outcome::Message(SelectionEvent::Changed(Some(id)))
                } else {
                    Outcome::Handled
                };
            }
        }
        let outcome = self.table.event(event, now);
        let after = self.table.session.picker.rows.current().cloned();
        match outcome {
            Outcome::Message(id) => Outcome::Message(SelectionEvent::Activated(id)),
            _ if before != after => Outcome::Message(SelectionEvent::Changed(after)),
            Outcome::Handled => Outcome::Handled,
            Outcome::Ignored => Outcome::Ignored,
        }
    }
}
