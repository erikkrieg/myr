use super::{Sort, Table, TableSession, sort_binding};
use crate::{
    Widget,
    choice::{ChoiceDialog, ChoiceResult},
    focus::{Context, Kind, Mode, PaneId},
    input_area::{InputArea, InputPlacement, InputPresentation, InputScope},
    keys::{Action, Binding, CommandScope, Dispatch, Key, Keymap, KeymapOptions, Keys},
    pane::{self, Placement},
    picker::{Item, Picker},
    theme::Role,
    widget::{Event, Outcome, View},
};
use crossterm::event::{KeyCode, KeyEventKind, MouseButton, MouseEventKind};
use ratatui::{
    Frame,
    layout::{Margin, Position, Rect},
    widgets::Paragraph,
};
use std::time::Instant;
use unicode_width::UnicodeWidthStr;

/// Interaction policy, independent of the app's optional configuration schema.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TableOptions {
    pub filtering: bool,
    pub sorting: bool,
    pub multi_select: bool,
    pub activate: bool,
    pub filter_input: InputPresentation,
}
impl Default for TableOptions {
    fn default() -> Self {
        Self {
            filtering: true,
            sorting: true,
            multi_select: false,
            activate: false,
            filter_input: InputPresentation::BottomBorder,
        }
    }
}

/// Retained table controls, filter input and sort selection. Domain records stay in the app.
pub struct TableWidget<Id: Ord> {
    pub session: TableSession<Id>,
    options: TableOptions,
    sort: Option<(ChoiceDialog<usize>, Vec<Sort>)>,
    keys: Keys,
    body: Rect,
    filter_control: Rect,
    sort_control: Rect,
    sort_area: Rect,
    empty: String,
}
impl<Id: Ord + Clone> TableWidget<Id> {
    pub fn new(session: TableSession<Id>) -> Self {
        Self {
            session,
            options: TableOptions::default(),
            sort: None,
            keys: Keys::default(),
            body: Rect::default(),
            filter_control: Rect::default(),
            sort_control: Rect::default(),
            sort_area: Rect::default(),
            empty: "No rows".into(),
        }
    }
    pub fn with_empty_message(mut self, text: impl Into<String>) -> Self {
        self.empty = text.into();
        self
    }
    pub fn options(&self) -> TableOptions {
        self.options
    }
    pub fn sorting_enabled(&self) -> bool {
        self.options.sorting && self.session.table.sorting_enabled()
    }
    pub fn sort_is_open(&self) -> bool {
        self.sort.is_some()
    }
    pub fn is_editing(&self) -> bool {
        self.sort.is_some() || self.session.filter.is_some()
    }
    pub fn replace_items(
        &mut self,
        table: Table<Id>,
        items: Vec<Item<Id>>,
    ) -> Result<(), &'static str> {
        self.session.replace_items(table, items)?;
        self.cancel_stale_sort();
        Ok(())
    }
    fn cancel_stale_sort(&mut self) -> bool {
        let Some((dialog, sorts)) = &self.sort else {
            return false;
        };
        let choices = self.session.table.sort_choices();
        let current = self.sorting_enabled()
            && choices.len() == sorts.len()
            && choices.iter().enumerate().all(|(i, choice)| {
                choice.sort == sorts[i]
                    && dialog
                        .picker
                        .item(&i)
                        .is_some_and(|item| item.label == choice.label)
            });
        if current {
            return false;
        }
        self.sort = None;
        self.keys.reset();
        true
    }
    fn open_sort(&mut self) {
        if !self.sorting_enabled() {
            return;
        }
        let choices = self.session.table.sort_choices();
        let mut picker = Picker::new(
            choices
                .iter()
                .enumerate()
                .map(|(i, c)| Item::new(i, &c.label, ""))
                .collect(),
        )
        .expect("Enumerated choices");
        if let Some(i) = choices
            .iter()
            .position(|c| Some(c.sort) == self.session.sort)
        {
            picker.rows.select(&i);
        }
        let table = Table::new(
            vec![super::Column::text("", |label: &String| label.clone().into()).unsortable()],
            choices
                .iter()
                .enumerate()
                .map(|(i, c)| (i, c.label.clone()))
                .collect(),
            None,
        )
        .expect("Enumerated choices")
        .without_header();
        self.sort = Some((
            ChoiceDialog::new(PaneId("table-sort"), "sort", picker, table),
            choices.into_iter().map(|c| c.sort).collect(),
        ));
        self.keys.reset();
    }
    fn sort_event(&mut self, event: Event, now: Instant) -> Outcome<Id> {
        let (dialog, sorts) = self.sort.as_mut().expect("Active sort picker");
        let result = match event {
            Event::Key(key) if key.kind == KeyEventKind::Release => return Outcome::Handled,
            Event::Key(key) if key.code == KeyCode::Enter => dialog.action(Action::Accept),
            Event::Key(key) if key.code == KeyCode::Esc => dialog.action(Action::Escape),
            Event::Key(key) if dialog.context().mode == Mode::Filter => {
                dialog.text(key);
                ChoiceResult::None
            }
            Event::Key(key) => {
                let keymap = Keymap::with_options(
                    Keymap::standard(),
                    KeymapOptions {
                        counted_motions: false,
                    },
                )
                .expect("Standard bindings");
                match self.keys.feed(&keymap, dialog.context(), key, now) {
                    Dispatch::Action(action, _) => dialog.action(action),
                    _ => ChoiceResult::None,
                }
            }
            Event::Action(action, _) => dialog.action(action),
            Event::Paste(text) => {
                dialog.paste(&text);
                ChoiceResult::None
            }
            Event::Mouse(mouse) => {
                if self
                    .sort_area
                    .contains(Position::new(mouse.column, mouse.row))
                {
                    if let Some(delta) = crate::scroll::wheel_delta(mouse) {
                        dialog.picker.rows.scroll(delta);
                    } else if mouse.kind == MouseEventKind::Down(MouseButton::Left) {
                        dialog.focus_at(Position::new(mouse.column, mouse.row));
                    }
                }
                ChoiceResult::None
            }
        };
        match result {
            ChoiceResult::Accept(index) => {
                if let Some(sort) = sorts.get(index) {
                    self.session
                        .set_sort(*sort)
                        .expect("Choices belong to the current schema");
                }
                self.sort = None;
                self.keys.reset();
            }
            ChoiceResult::Close => {
                self.sort = None;
                self.keys.reset();
            }
            ChoiceResult::None => (),
        }
        Outcome::Handled
    }
}
impl<Id: Ord + Clone> Widget for TableWidget<Id> {
    type Settings = TableOptions;
    type Message = Id;
    fn configure(&mut self, options: &TableOptions) {
        if self.options == *options {
            return;
        }
        if self.options.filtering && !options.filtering {
            self.session.cancel_filter();
            self.session.picker.query = crate::input::TextInput::default();
            if self.session.filtering == super::Filtering::Picker {
                self.session.picker.refresh();
                self.session.apply_sort().expect("Retained table sort");
            }
        }
        if !options.sorting {
            self.sort = None;
        }
        if !options.multi_select {
            self.session.picker.rows.clear_marks();
            self.session.picker.rows.cancel_visual();
        }
        self.options = *options;
        self.keys.reset();
    }
    fn context(&self, pane: PaneId) -> Option<Context> {
        if let Some((dialog, _)) = &self.sort {
            return Some(Context {
                pane,
                ..dialog.context()
            });
        }
        self.session.context(pane)
    }
    fn bindings(&self, pane: PaneId) -> Vec<Binding> {
        if let Some((dialog, _)) = &self.sort {
            return Keymap::standard()
                .into_iter()
                .filter(|b| b.kind == Some(Kind::List) || b.action == Action::Escape)
                .filter(|b| b.modes.contains(&dialog.context().mode))
                .map(|b| b.pane(pane))
                .collect();
        }
        let mut bindings: Vec<_> = Keymap::standard()
            .into_iter()
            .filter(|b| b.kind == Some(Kind::Rows))
            .filter(|b| match b.action {
                Action::Filter => self.options.filtering,
                Action::Toggle | Action::Visual => self.options.multi_select,
                Action::Accept => self.options.activate,
                _ => true,
            })
            .map(|b| b.pane(pane))
            .collect();
        if self.sorting_enabled() {
            bindings.push(sort_binding(pane));
        }
        bindings.push(
            Binding::new(
                vec![Key::code(KeyCode::Esc)],
                Action::Escape,
                "Cancel table interaction",
            )
            .pane(pane)
            .command_scope(CommandScope::Pane)
            .modes(&[Mode::Normal, Mode::Visual, Mode::Filter]),
        );
        for binding in &mut bindings {
            if binding.action == Action::Accept {
                binding.modes.retain(|mode| *mode != Mode::Filter);
            }
        }
        if self.options.filtering {
            bindings.push(
                Binding::new(
                    vec![Key::code(KeyCode::Enter)],
                    Action::Accept,
                    "Accept filter",
                )
                .pane(pane)
                .command_scope(CommandScope::Pane)
                .modes(&[Mode::Filter]),
            );
        }
        bindings
    }
    fn render(&mut self, frame: &mut Frame, mut view: View) {
        self.cancel_stale_sort();
        self.filter_control = Rect::default();
        self.sort_control = Rect::default();
        let input = self.session.filter.as_ref().map(|_| {
            InputArea::new(
                InputPlacement {
                    scope: InputScope::Pane,
                    presentation: self.options.filter_input,
                },
                view.outer,
                view.area,
                view.bordered,
                frame.area(),
            )
        });
        if let Some(input) = &input {
            view.area = input.body;
        }
        let query = self.session.picker.query.value();
        let filter_label = format!("Filter: {}", if query.is_empty() { "—" } else { query });
        let sort_label = format!(
            "Sort: {}",
            self.session
                .table
                .sort_label(self.session.sort)
                .unwrap_or_default()
        );
        let mut controls = Vec::new();
        let mut x = view.area.x;
        for (enabled, key, label, rect) in [
            (
                self.options.filtering,
                "/",
                filter_label.as_str(),
                &mut self.filter_control,
            ),
            (
                self.options.sorting && self.session.table.sorting_enabled(),
                "s",
                sort_label.as_str(),
                &mut self.sort_control,
            ),
        ] {
            if enabled && view.area.height > 0 {
                if !controls.is_empty() {
                    x = x.saturating_add(3);
                }
                let width = (key.width() + 1 + label.width())
                    .min(view.area.right().saturating_sub(x) as usize)
                    as u16;
                *rect = Rect::new(x, view.area.y, width, 1);
                x = x.saturating_add(width);
                controls.push((key, label));
            }
        }
        if !controls.is_empty() {
            frame.render_widget(
                Paragraph::new(view.theme.hint_line(&controls)),
                Rect::new(view.area.x, view.area.y, view.area.width, 1),
            );
            view.area.y += 1;
            view.area.height = view.area.height.saturating_sub(1);
        }
        self.body = view.area;
        if self.session.picker.rows.ids().is_empty() {
            frame.render_widget(
                Paragraph::new(view.theme.line(
                    if query.is_empty() {
                        &self.empty
                    } else {
                        "No matching rows"
                    },
                    Role::Muted,
                )),
                view.area,
            );
        } else {
            self.session.render(
                frame,
                View {
                    focused: view.focused && self.sort.is_none(),
                    ..view
                },
            );
        }
        if let (Some(input), Some(filter)) = (input, &self.session.filter) {
            input.render(frame, &filter.input, "/ ", view.focused, view.theme);
        }
        if let Some((dialog, sorts)) = &mut self.sort {
            self.sort_area = pane::clear_overlay(
                frame,
                view.outer.inner(Margin::new(1, 1)),
                Placement::Center {
                    width: 64,
                    height: (sorts.len() + 5).min(24) as u16,
                },
            );
            dialog.render(frame, self.sort_area, view.theme);
        }
    }
    fn event(&mut self, event: Event, now: Instant) -> Outcome<Id> {
        if self.cancel_stale_sort() {
            return Outcome::Handled;
        }
        if self.sort.is_some() {
            return self.sort_event(event, now);
        }
        let event = match event {
            Event::Key(key) if key.kind == KeyEventKind::Release => return Outcome::Ignored,
            Event::Key(key) if self.session.filter.is_some() => match key.code {
                KeyCode::Enter => Event::Action(Action::Accept, 1),
                KeyCode::Esc => Event::Action(Action::Escape, 1),
                _ => Event::Key(key),
            },
            Event::Key(key) => {
                let pane = PaneId("table-widget");
                let keymap = Keymap::with_options(
                    self.bindings(pane),
                    KeymapOptions {
                        counted_motions: false,
                    },
                )
                .expect("Table bindings");
                match self
                    .keys
                    .feed(&keymap, self.context(pane).unwrap(), key, now)
                {
                    Dispatch::Action(action, count) => Event::Action(action, count.unwrap_or(1)),
                    Dispatch::Pending => return Outcome::Handled,
                    _ => return Outcome::Ignored,
                }
            }
            event => event,
        };
        match event {
            Event::Action(Action::Sort, _)
                if self.sorting_enabled() && self.session.filter.is_none() =>
            {
                self.open_sort();
                Outcome::Handled
            }
            Event::Action(Action::Sort, _) => Outcome::Ignored,
            Event::Action(Action::Filter, _) if !self.options.filtering => Outcome::Ignored,
            Event::Action(Action::Toggle | Action::Visual, _) if !self.options.multi_select => {
                Outcome::Ignored
            }
            Event::Action(Action::Accept, _)
                if !self.options.activate && self.session.filter.is_none() =>
            {
                Outcome::Ignored
            }
            Event::Mouse(mouse) if self.session.filter.is_none() => {
                let point = Position::new(mouse.column, mouse.row);
                if mouse.kind == MouseEventKind::Down(MouseButton::Left) {
                    if self.filter_control.contains(point) {
                        self.session.begin_filter();
                        return Outcome::Handled;
                    }
                    if self.sort_control.contains(point) {
                        self.open_sort();
                        return Outcome::Handled;
                    }
                    if let Some(id) = self.session.picker.rows.row_at(point).cloned() {
                        self.session.picker.rows.select(&id);
                        return Outcome::Handled;
                    }
                }
                if self.body.contains(point)
                    && let Some(delta) = crate::scroll::wheel_delta(mouse)
                {
                    self.session.picker.rows.scroll(delta);
                    return Outcome::Handled;
                }
                Outcome::Ignored
            }
            event => self.session.event(event, now),
        }
    }
}
