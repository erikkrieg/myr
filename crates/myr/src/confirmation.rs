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

/// The user's response to an [`UnsavedChanges`] prompt.
#[derive(Debug, PartialEq, Eq)]
pub enum UnsavedDecision<T> {
    /// Save the draft first. Continue with the action only after the save succeeds.
    Save(T),
    /// Continue with the action without saving.
    Discard(T),
    /// Drop the action and keep the draft.
    Cancel,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Choice {
    Save,
    Discard,
    Cancel,
}

/// A Save, Discard or Cancel prompt for an action that would leave a dirty draft.
///
/// The host checks for changes, calls [`Self::request`] and opens the pane.
/// The widget returns the action once, without cloning it. The host owns the
/// draft, validation, writes and where to return on cancellation.
///
/// ```
/// use myr::{Widget, confirmation::{UnsavedChanges, UnsavedDecision},
///     keys::Action, widget::{Event, Outcome}};
/// use std::time::Instant;
///
/// let mut prompt = UnsavedChanges::new("Save your changes?");
/// prompt.request(String::from("notes.txt"));
/// let answer = prompt.event(Event::Action(Action::Accept, 1), Instant::now());
/// assert_eq!(answer, Outcome::Message(UnsavedDecision::Save("notes.txt".into())));
/// assert!(!prompt.is_pending());
/// ```
pub struct UnsavedChanges<T> {
    prompt: Confirmation<Choice>,
    pending: Option<T>,
}

impl<T> UnsavedChanges<T> {
    /// Use the labels “Save changes”, “Discard changes” and “Cancel”.
    pub fn new(message: impl Into<String>) -> Self {
        Self::with_labels(message, "Save changes", "Discard changes", "Cancel")
    }

    /// Supply labels in Save, Discard, Cancel order.
    pub fn with_labels(
        message: impl Into<String>,
        save: &str,
        discard: &str,
        cancel: &str,
    ) -> Self {
        let prompt = Confirmation::new(
            message,
            vec![
                (Choice::Save, save.into()),
                (Choice::Discard, discard.into()),
                (Choice::Cancel, cancel.into()),
            ],
            Choice::Cancel,
        )
        .expect("The three choices are distinct and include Cancel");
        Self {
            prompt,
            pending: None,
        }
    }

    /// Replace any previous request and select Save, even after a previous Discard.
    pub fn request(&mut self, action: T) {
        self.pending = Some(action);
        self.prompt.select(&Choice::Save);
    }

    /// Use this to make the prompt pane available only while awaiting a choice.
    pub fn is_pending(&self) -> bool {
        self.pending.is_some()
    }

    /// Abandon the request without emitting a message, for example on a focus change.
    pub fn cancel(&mut self) {
        self.pending = None;
    }
}

impl<T> Widget for UnsavedChanges<T> {
    type Settings = ();
    type Message = UnsavedDecision<T>;

    fn configure(&mut self, _: &()) {}

    fn context(&self, pane: PaneId) -> Option<Context> {
        self.prompt.context(pane)
    }

    fn bindings(&self, pane: PaneId) -> Vec<Binding> {
        self.prompt.bindings(pane)
    }

    fn render(&mut self, frame: &mut Frame, view: View) {
        if self.is_pending() {
            self.prompt.render(frame, view);
        }
    }

    fn event(&mut self, event: Event, now: Instant) -> Outcome<Self::Message> {
        if !self.is_pending() {
            return Outcome::Ignored;
        }
        let choice = match self.prompt.event(event, now) {
            Outcome::Message(choice) => choice,
            Outcome::Handled => return Outcome::Handled,
            Outcome::Ignored => return Outcome::Ignored,
        };
        let action = self.pending.take().expect("A request is pending");
        Outcome::Message(match choice {
            Choice::Save => UnsavedDecision::Save(action),
            Choice::Discard => UnsavedDecision::Discard(action),
            Choice::Cancel => UnsavedDecision::Cancel,
        })
    }
}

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
        self.select(id);
        Ok(self)
    }
    fn select(&mut self, id: &Id) {
        self.table.session.picker.rows.select(id);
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
