//! A selectable list with native filter lifecycle, usable in fixed or floating panes.
mod widget;
use crate::{
    focus::{Context, Focus, Kind, Mode, PaneId, Target},
    input::TextInput,
    interaction::FilterSession,
    keys::Action,
    picker::Picker,
    selection::{Motion, Rows},
    table::Table,
    theme::Theme,
};
use crossterm::event::KeyEvent;
use ratatui::{
    Frame,
    layout::{Position, Rect},
};
pub use widget::{ChoiceSettings, MultiChoice};

/// The decision a choice dialog returns to its host after an action.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ChoiceResult<Id> {
    /// Keep the dialog open, including after accepting or canceling a filter.
    None,
    /// The user accepted this selection.
    Accept(Id),
    /// The user requested dismissal without choosing an item.
    Close,
}
/// A filterable list that returns the selected item’s ID to the host.
pub struct ChoiceDialog<Id: Ord> {
    /// The searchable choices, current query, cursor, and marks.
    pub picker: Picker<Id>,
    /// Columns and display rows keyed by the picker’s item IDs.
    pub table: Table<Id>,
    /// Heading used when `render` draws the dialog as a pane.
    pub title: String,
    focus: Focus,
    pane: PaneId,
    filter: Option<FilterSession<Rows<Id>>>,
    keys: crate::keys::Keys,
    area: Rect,
    filter_control: Rect,
    settings: ChoiceSettings,
}
impl<Id: Ord + Clone> ChoiceDialog<Id> {
    /// Start a dialog with its own selection and query over the model's items
    /// in input order. Display-only rows can still be drawn by a custom outline.
    pub fn from_model(
        pane: PaneId,
        title: impl Into<String>,
        model: &crate::table::TableModel<Id>,
    ) -> Self {
        let (picker, table) = model.parts();
        Self::new(pane, title, picker, table)
    }

    /// Creates a dialog in Normal mode for `pane`, retaining the picker’s query
    /// and selection. Supply a table with a display row for each picker ID.
    pub fn new(
        pane: PaneId,
        title: impl Into<String>,
        picker: Picker<Id>,
        table: Table<Id>,
    ) -> Self {
        Self {
            title: title.into(),
            picker,
            table,
            pane,
            focus: Focus::new(vec![Target::new(pane, Kind::List)], pane).expect("One focus target"),
            filter: None,
            keys: Default::default(),
            area: Rect::default(),
            filter_control: Rect::default(),
            settings: ChoiceSettings::default(),
        }
    }
    /// Borrow the same choices as a multi-select widget. Space or a row click toggles
    /// a mark; Enter accepts all marked IDs, including hidden ones, or an empty list.
    pub fn multi_select(&mut self) -> MultiChoice<'_, Id> {
        MultiChoice { dialog: self }
    }
    /// Replace choices while retaining the query, selected identity and viewport.
    pub fn update(&mut self, mut picker: Picker<Id>, table: Table<Id>) {
        if let Some(filter) = &mut self.filter {
            filter.update_snapshot(|query, rows| {
                picker.query = TextInput::new(query);
                picker.refresh();
                rows.set_visible(picker.rows.ids().to_vec())
                    .expect("Validated picker IDs");
                rows.retain_marks(|id| picker.item(id).is_some());
            });
        }
        picker.query = self.picker.query.clone();
        picker.refresh();
        let mut rows = self.picker.rows.clone();
        rows.set_visible(picker.rows.ids().to_vec())
            .expect("Validated picker IDs");
        rows.retain_marks(|id| picker.item(id).is_some());
        picker.rows = rows;
        self.picker = picker;
        self.table = table;
    }
    /// Returns the list’s pane ID and current input mode for key dispatch.
    pub fn context(&self) -> Context {
        self.focus.context()
    }
    /// Moves the cursor to the row at a screen position and returns its ID.
    /// Returns `None` while filtering or outside the last rendered body rows.
    pub fn focus_at(&mut self, position: Position) -> Option<Id> {
        if self.context().mode != Mode::Normal {
            return None;
        }
        let id = self.picker.rows.row_at(position)?.clone();
        self.picker.rows.select(&id);
        Some(id)
    }
    /// Saves the query and row state for cancellation and enters Filter mode.
    /// Calling this again keeps the original snapshot.
    pub fn begin_filter(&mut self) {
        if self.filter.is_some() {
            return;
        }
        self.keys.reset();
        self.filter = Some(FilterSession::new(
            self.picker.query.value(),
            self.picker.rows.clone(),
        ));
        self.focus.set_mode(Mode::Filter);
    }
    /// Applies an editing key to the active filter and moves to the first match.
    /// Does nothing outside Filter mode.
    pub fn text(&mut self, key: KeyEvent) {
        if let Some(f) = &mut self.filter {
            f.input.edit(key);
            self.update_query();
        }
    }
    /// Inserts text at the filter cursor, discarding control characters, and
    /// refreshes the matches. Does nothing outside Filter mode.
    pub fn paste(&mut self, text: &str) {
        if let Some(f) = &mut self.filter {
            f.input.insert(text);
            self.update_query();
        }
    }
    fn update_query(&mut self) {
        if let Some(f) = &self.filter {
            self.picker.query = f.input.clone();
            self.picker.refresh();
        }
    }
    /// Applies a single-choice action. In Filter mode, `Accept` keeps the query
    /// and `Escape` restores the previous query and rows. Both return to Normal mode.
    ///
    /// In Normal mode, `Accept` returns the current ID if any and `Escape` requests
    /// closure. `Parent` requests closure in either mode.
    pub fn action(&mut self, action: Action) -> ChoiceResult<Id> {
        use ChoiceResult::*;
        match action {
            Action::Filter => self.begin_filter(),
            Action::Escape if self.filter.is_some() => {
                let (query, rows) = self.filter.take().unwrap().cancel();
                self.picker.query = TextInput::new(query);
                self.picker.rows = rows;
                self.focus.set_mode(Mode::Normal);
            }
            Action::Escape | Action::Parent => return Close,
            Action::Accept if self.filter.is_some() => {
                self.filter.take();
                self.focus.set_mode(Mode::Normal);
            }
            Action::Accept => {
                if let Some(id) = self.picker.rows.current() {
                    return Accept(id.clone());
                }
            }
            Action::Down => self.picker.rows.move_cursor(Motion::Down(1)),
            Action::Up => self.picker.rows.move_cursor(Motion::Up(1)),
            Action::HalfDown => self.picker.rows.move_cursor(Motion::Down(
                (self.picker.rows.scroll_metrics().visible / 2).max(1),
            )),
            Action::HalfUp => self.picker.rows.move_cursor(Motion::Up(
                (self.picker.rows.scroll_metrics().visible / 2).max(1),
            )),
            Action::First => self.picker.rows.move_cursor(Motion::First),
            Action::Last => self.picker.rows.move_cursor(Motion::Last),
            _ => {}
        }
        None
    }
    /// In Normal mode, Space toggles marks and Enter commits all marks, including hidden ones.
    pub fn multi_action(&mut self, action: Action) -> ChoiceResult<Vec<Id>> {
        if self.context().mode == Mode::Normal {
            match action {
                Action::Toggle => {
                    self.picker.rows.toggle();
                    return ChoiceResult::None;
                }
                Action::Accept => {
                    return ChoiceResult::Accept(
                        self.picker.rows.marked().iter().cloned().collect(),
                    );
                }
                _ => (),
            }
        }
        match self.action(action) {
            ChoiceResult::Close => ChoiceResult::Close,
            _ => ChoiceResult::None,
        }
    }
    /// Borrows the filter editor while a query is being edited.
    pub fn filter_input(&self) -> Option<&TextInput> {
        self.filter.as_ref().map(|filter| &filter.input)
    }
    /// Builds a themed `/` hint showing the current query or a dash if empty.
    pub fn controls(&self, theme: Theme) -> ratatui::text::Line<'static> {
        let query = self.picker.query.value();
        theme.hint_line(&[(
            "/",
            &format!("Filter: {}", if query.is_empty() { "—" } else { query }),
        )])
    }
    /// Draws just the choice table in `view` and records the visible rows for pointer input.
    pub fn render_content(&mut self, frame: &mut Frame, view: crate::widget::View) {
        self.area = view.outer;
        self.focus.set_area(self.pane, view.outer);
        crate::Widget::render(&mut self.table.view(&mut self.picker.rows), frame, view);
    }
    /// Draws a focused pane with the dialog title, choices, and configured filter controls.
    pub fn render(&mut self, frame: &mut Frame, area: Rect, theme: Theme) {
        let title = self.title.clone();
        crate::pane::Pane::new(&title)
            .focused(true)
            .with_widget(self)
            .draw(frame, area, theme);
    }
}
