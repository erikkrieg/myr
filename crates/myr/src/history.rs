//! Optional history presentation; applications supply entries and perform navigation.
mod settings;
use crate::{
    Widget,
    choice::{ChoiceDialog, ChoiceResult},
    focus::{Kind, Mode, PaneId},
    input::TextInput,
    input_area::{InputArea, InputPlacement},
    keys::{Action, Binding, CommandScope, Key, Keymap},
    layout::{Error, PanePatch, PaneSettings, PaneSpec},
    pane::Presentation,
    picker::{Item, Picker},
    table::{Column, Table},
    theme::{Role, Theme},
    widget::{Draw, Event, Outcome, View},
};
use crossterm::event::{KeyCode, KeyEventKind, MouseButton, MouseEventKind};
use ratatui::{
    Frame,
    layout::{Position, Rect, Size},
    text::Line,
};
pub use settings::HistorySettings;
use std::time::Instant;

/// Host-supplied presentation data. Identity refers to a visit, not its row index or title.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HistoryEntry<Id> {
    /// Unique visit ID to return on activation. Keep it stable across updates.
    pub id: Id,
    /// Searchable screen title. Several visits can share a title.
    pub title: String,
    /// Searchable detail that distinguishes visits, shown when space permits.
    pub context: String,
    /// Shows the `Current` marker. The first marked visit gets the initial selection.
    pub is_current: bool,
}
/// A request from the history pane for the application to handle.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HistoryResult<Id> {
    /// Restore the selected visit by ID.
    Jump(Id),
    /// Dismiss history without changing visits.
    Close,
}

/// A filterable list of visits supplied by the application. Accepting a row emits
/// `HistoryResult::Jump` so the application can restore that visit.
pub struct HistoryPane<Id: Ord> {
    entries: Vec<HistoryEntry<Id>>,
    dialog: ChoiceDialog<Id>,
    settings: HistorySettings,
}
impl<Id: Ord + Clone> HistoryPane<Id> {
    /// Takes entries in display order and rejects duplicate IDs. Selects the first visit
    /// marked current, or the first row if none is marked. Empty lists have no selection.
    /// The theme supplied at draw time determines the colors.
    pub fn new(entries: Vec<HistoryEntry<Id>>, theme: Theme) -> Result<Self, &'static str> {
        let (picker, table) = choices(&entries, theme)?;
        Ok(Self {
            entries,
            dialog: ChoiceDialog::new(PaneId("history"), "History", picker, table),
            settings: HistorySettings::default(),
        })
    }
    /// Builds a list pane specification with layout name `name`, focus ID `id`,
    /// title `History`, and a minimum size of 16 columns by 4 rows.
    pub fn spec(name: impl Into<String>, id: PaneId) -> PaneSpec {
        PaneSpec {
            name: name.into().into(),
            id,
            kind: Kind::List,
            minimum: Size::new(16, 4),
            widget: HistorySettings::registration(),
            defaults: PanePatch {
                title: Some("History".to_owned().into()),
                ..PanePatch::default()
            },
        }
    }
    /// Replace the entries and clear the filter, scroll and selection state.
    /// Start on the current entry, keeping the pane's configured settings.
    /// Invalid entries leave the pane unchanged.
    pub fn reset(
        &mut self,
        entries: Vec<HistoryEntry<Id>>,
        theme: Theme,
    ) -> Result<(), &'static str> {
        *self = Self {
            settings: self.settings,
            ..Self::new(entries, theme)?
        };
        Ok(())
    }
    /// Preserve selection by identity, including when an active filter is cancelled later.
    pub fn update(
        &mut self,
        entries: Vec<HistoryEntry<Id>>,
        theme: Theme,
    ) -> Result<bool, &'static str> {
        if self.entries == entries {
            return Ok(false);
        }
        let (picker, table) = choices(&entries, theme)?;
        self.dialog.update(picker, table);
        self.entries = entries;
        Ok(true)
    }
    /// Borrows the ID under the cursor, or returns `None` if no rows match.
    pub fn selected(&self) -> Option<&Id> {
        self.dialog.picker.rows.current()
    }
    /// Borrows the ID of the rendered row at terminal cell `position`, or returns
    /// `None` if the cell lies outside the rows.
    pub fn row_at(&self, position: Position) -> Option<&Id> {
        self.dialog.picker.rows.row_at(position)
    }
    /// Focus immediately; hosts may defer activation using their click-navigation policy.
    pub fn focus_at(&mut self, position: Position) -> Option<Id> {
        self.dialog.focus_at(position)
    }
    /// Scrolls by rows, down for positive values and up for negative values.
    /// Keeps the cursor in view and returns `true` if the offset changed.
    pub fn scroll(&mut self, amount: i32) -> bool {
        self.dialog.picker.rows.scroll(amount)
    }
    /// Returns the number of matching rows above the viewport.
    pub fn offset(&self) -> usize {
        self.dialog.picker.rows.scroll_metrics().offset
    }
    /// Borrows the filter text currently applied to the list, including edits in progress.
    pub fn query(&self) -> &str {
        self.dialog.picker.query.value()
    }
    /// Returns `Mode::Filter` while editing the query and `Mode::Normal` otherwise.
    pub fn mode(&self) -> Mode {
        self.dialog.context().mode
    }
    /// Borrows the filter editor only while a query is being edited.
    pub fn filter_input(&self) -> Option<&TextInput> {
        self.dialog.filter_input()
    }
    /// Returns the configured scope and placement of the filter editor.
    pub fn input_placement(&self) -> InputPlacement {
        self.settings.input
    }
    /// Returns the filter hint and current query, or `None` when filtering is disabled.
    pub fn controls(&self, theme: Theme) -> Option<Line<'static>> {
        self.settings
            .filter_enabled
            .then(|| self.dialog.controls(theme))
    }
    /// Applies the resolved settings and draws the pane in the supplied presentation area.
    /// Returns an error before drawing if the widget settings have the wrong type.
    pub fn draw(
        &mut self,
        frame: &mut Frame,
        settings: &PaneSettings,
        presentation: Presentation,
    ) -> Result<(), Error> {
        settings.widget.configure(self)?;
        let mut pane = presentation.pane(settings);
        pane.controls = self.controls(presentation.theme);
        pane.with_widget(Draw(|frame: &mut Frame, mut view: View| {
            view.focused = presentation.active;
            self.render_content(frame, view, presentation.screen);
        }))
        .draw(frame, presentation.area, presentation.theme);
        Ok(())
    }
    fn render_content(&mut self, frame: &mut Frame, mut view: View, screen: Rect) {
        let input = (view.focused && self.filter_input().is_some()).then(|| {
            InputArea::new(
                self.settings.input,
                view.outer,
                view.area,
                view.bordered,
                screen,
            )
        });
        if let Some(input) = &input {
            view.area = input.body;
        }
        self.dialog.render_content(frame, view);
        if let (Some(area), Some(filter)) = (input, self.filter_input()) {
            area.render(frame, filter, "/ ", view.focused, view.theme);
        }
    }
}
impl<Id: Ord + Clone> Widget for HistoryPane<Id> {
    fn context(&self, pane: crate::focus::PaneId) -> Option<crate::focus::Context> {
        Some(crate::focus::Context {
            pane,
            kind: crate::focus::Kind::List,
            mode: self.mode(),
        })
    }
    type Settings = HistorySettings;
    type Message = HistoryResult<Id>;
    fn configure(&mut self, settings: &HistorySettings) {
        self.settings = *settings;
    }
    fn render(&mut self, frame: &mut Frame, view: View) {
        self.render_content(frame, view, frame.area());
    }
    fn event(&mut self, event: Event, _now: Instant) -> Outcome<Self::Message> {
        match event {
            Event::Action(Action::Filter, _) => {
                if !self.settings.filter_enabled || self.filter_input().is_some() {
                    return Outcome::Ignored;
                }
                self.dialog.begin_filter();
            }
            Event::Action(action @ (Action::Escape | Action::Accept | Action::Parent), _) => {
                match self.dialog.action(action) {
                    ChoiceResult::Accept(id) => return Outcome::Message(HistoryResult::Jump(id)),
                    ChoiceResult::Close => return Outcome::Message(HistoryResult::Close),
                    ChoiceResult::None => (),
                }
            }
            Event::Action(action, count) => {
                let Some(motion) = crate::widget::motion(
                    action,
                    count,
                    self.dialog.picker.rows.scroll_metrics().visible,
                ) else {
                    return Outcome::Ignored;
                };
                self.dialog.picker.rows.move_cursor(motion);
            }
            Event::Key(key) if self.filter_input().is_some() => {
                if key.kind == KeyEventKind::Release {
                    return Outcome::Ignored;
                }
                match key.code {
                    KeyCode::Esc => return self.event(Event::Action(Action::Escape, 1), _now),
                    KeyCode::Enter => return self.event(Event::Action(Action::Accept, 1), _now),
                    _ => self.dialog.text(key),
                }
            }
            Event::Paste(text) if self.filter_input().is_some() => self.dialog.paste(&text),
            Event::Mouse(mouse) => {
                if let Some(delta) = crate::scroll::wheel_delta(mouse) {
                    self.scroll(delta);
                } else if mouse.kind == MouseEventKind::Down(MouseButton::Left) {
                    self.focus_at(Position::new(mouse.column, mouse.row));
                } else {
                    return Outcome::Ignored;
                }
            }
            _ => return Outcome::Ignored,
        }
        Outcome::Handled
    }
    fn bindings(&self, pane: PaneId) -> Vec<Binding> {
        Keymap::standard()
            .into_iter()
            .filter(|b| b.kind == Some(Kind::Rows))
            .filter(|b| {
                matches!(
                    b.action,
                    Action::Up
                        | Action::Down
                        | Action::First
                        | Action::Last
                        | Action::HalfUp
                        | Action::HalfDown
                ) || (b.action == Action::Filter && self.settings.filter_enabled)
            })
            .map(|b| b.kind(Kind::List).pane(pane).modes(&[Mode::Normal]))
            .chain(
                [
                    Binding::new(
                        vec![Key::code(KeyCode::Esc)],
                        Action::Escape,
                        "Cancel filter / close history",
                    )
                    .modes(&[Mode::Normal, Mode::Filter]),
                    Binding::new(
                        vec![Key::code(KeyCode::Enter)],
                        Action::Accept,
                        "Keep filter",
                    )
                    .modes(&[Mode::Filter]),
                    Binding::new(
                        vec![Key::code(KeyCode::Enter)],
                        Action::Accept,
                        "Jump to visit",
                    )
                    .modes(&[Mode::Normal]),
                    Binding::new(vec![Key::char('l')], Action::Accept, "Jump to visit")
                        .modes(&[Mode::Normal]),
                ]
                .into_iter()
                .map(|b| b.pane(pane).command_scope(CommandScope::Pane)),
            )
            .collect()
    }
}

pub(crate) fn choices<Id: Ord + Clone>(
    entries: &[HistoryEntry<Id>],
    _theme: Theme,
) -> Result<(Picker<Id>, Table<Id>), &'static str> {
    let mut picker = Picker::new(
        entries
            .iter()
            .map(|e| {
                Item::new(e.id.clone(), &e.title, "").search_terms(format!(
                    "{} {}",
                    e.context,
                    if e.is_current { "Current" } else { "" }
                ))
            })
            .collect(),
    )?;
    if let Some(current) = entries.iter().find(|e| e.is_current) {
        picker.rows.select(&current.id);
    }
    let mut columns = vec![
        Column::text("Screen", |e: &HistoryEntry<Id>| e.title.clone().into())
            .role(Role::Text)
            .unsortable()
            .width(crate::table::Width::Flexible { min: 1 }),
    ];
    if entries.iter().any(|entry| !entry.context.is_empty()) {
        columns.push(
            Column::text("Context", |e: &HistoryEntry<Id>| e.context.clone().into())
                .role(Role::Muted)
                .unsortable()
                .optional(),
        );
    }
    columns.push(
        Column::content("Status", |e: &HistoryEntry<Id>| {
            if e.is_current { "Current" } else { "" }.into()
        })
        .role(Role::Muted)
        .unsortable(),
    );
    let table = Table::new(
        columns,
        entries.iter().map(|e| (e.id.clone(), e.clone())).collect(),
        None,
    )
    .expect("History IDs are validated")
    .without_header();
    Ok((picker, table))
}
