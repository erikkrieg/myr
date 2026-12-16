//! Typed confirmation choices; the application owns consequences and persistence.
use crate::{
    Widget,
    focus::{Context, PaneId},
    keys::{Action, Binding},
    picker::{Item, Picker},
    table::{
        Column, SelectionEvent, SelectionTable, Table, TableOptions, TableSession, TableWidget,
    },
    theme::Role,
    widget::{Event, Outcome, View},
};
use crossterm::event::{KeyCode, KeyEventKind};
use ratatui::{
    Frame,
    layout::Rect,
    widgets::{Paragraph, Wrap},
};
use std::time::Instant;

/// A single-choice prompt that emits the activated ID for the host to handle.
/// `Escape` and `Parent` always return the cancellation ID, regardless of focus.
pub struct Confirmation<Id: Ord> {
    table: SelectionTable<Id>,
    message: String,
    cancel: Id,
}
impl<Id: Ord + Clone> Confirmation<Id> {
    /// Cancellation must be a visible choice and is selected initially.
    pub fn new(
        message: impl Into<String>,
        choices: Vec<(Id, String)>,
        cancel: Id,
    ) -> Result<Self, String> {
        if !choices.iter().any(|(id, _)| id == &cancel) {
            return Err("Confirmation needs its cancellation choice".into());
        }
        let picker = Picker::new(
            choices
                .iter()
                .map(|(id, label)| Item::new(id.clone(), label, ""))
                .collect(),
        )?;
        let table = Table::new(
            vec![Column::text("", |s: &String| s.clone().into()).unsortable()],
            choices,
            None,
        )?
        .without_header();
        let mut table = TableWidget::new(TableSession::new(table, picker)?)
            .with_selection_events()
            .with_click_activation(true);
        table.configure(&TableOptions {
            filtering: false,
            sorting: false,
            multi_select: false,
            activate: true,
            ..Default::default()
        });
        table.session.picker.rows.select(&cancel);
        Ok(Self {
            table,
            message: message.into(),
            cancel,
        })
    }
    /// Choose a different initial action explicitly, without changing Escape's result.
    pub fn with_initial(mut self, id: &Id) -> Result<Self, String> {
        if !self.table.session.picker.rows.ids().contains(id) {
            return Err("Unknown confirmation choice".into());
        }
        self.table.session.picker.rows.select(id);
        Ok(self)
    }
}
impl<Id: Ord + Clone> Widget for Confirmation<Id> {
    type Settings = ();
    type Message = Id;
    fn configure(&mut self, _: &()) {}
    fn context(&self, pane: PaneId) -> Option<Context> {
        self.table.context(pane)
    }
    fn bindings(&self, pane: PaneId) -> Vec<Binding> {
        let mut bindings = self.table.bindings(pane);
        for binding in &mut bindings {
            if binding.action == Action::Escape {
                binding.label = "Cancel confirmation".into();
            }
        }
        bindings
    }
    fn render(&mut self, frame: &mut Frame, view: View) {
        let paragraph = Paragraph::new(view.theme.line(&self.message, Role::Warning))
            .wrap(Wrap { trim: false });
        let height = (paragraph.line_count(view.area.width).saturating_add(1))
            .min(usize::from(view.area.height.saturating_sub(1))) as u16;
        let heading = Rect {
            height,
            ..view.area
        };
        frame.render_widget(paragraph, heading);
        let area = Rect {
            y: heading.bottom(),
            height: view.area.height - height,
            ..view.area
        };
        self.table.render(frame, View { area, ..view });
    }
    fn event(&mut self, event: Event, now: Instant) -> Outcome<Id> {
        if matches!(&event, Event::Action(Action::Escape | Action::Parent, _))
            || matches!(&event,Event::Key(key) if key.kind!=KeyEventKind::Release && key.code==KeyCode::Esc)
        {
            return Outcome::Message(self.cancel.clone());
        }
        match self.table.event(event, now) {
            Outcome::Message(SelectionEvent::Activated(id)) => Outcome::Message(id),
            Outcome::Message(SelectionEvent::Changed(_)) | Outcome::Handled => Outcome::Handled,
            Outcome::Ignored => Outcome::Ignored,
        }
    }
}
