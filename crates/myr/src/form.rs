mod editor;
pub use editor::{FormOpen, FormSettings};
mod commands;
mod select;
mod session;
pub use select::{SelectInput, SelectOption};
pub use session::FormSession;

/// Default form commands emit intent; hosts validate, persist and close after success.
pub fn commands() -> [crate::commands::Command; 2] {
    [
        crate::commands::Command::new("w", "Save changes", Action::Save),
        crate::commands::Command::new("wq", "Save and close", Action::SaveClose),
    ]
}

use crate::{
    button::Button,
    focus::{Focus, Kind, Mode, PaneId, Target},
    input::{TextArea, TextInput},
    keys::{Action, Binding, CommandScope, Key},
    pane::{self, Pane},
    scroll::ScrollState,
    theme::{Role, Theme},
};
use crossterm::event::{KeyCode, KeyEvent};
use ratatui::{
    Frame,
    layout::{Position, Rect},
    widgets::Paragraph,
};

pub enum FieldInput {
    Text(TextInput),
    TextArea { input: TextArea, rows: u16 },
    Select(SelectInput),
}
impl FieldInput {
    fn value(&self) -> &str {
        match self {
            Self::Text(input) => input.value(),
            Self::TextArea { input, .. } => input.value(),
            Self::Select(input) => input.value(),
        }
    }
    fn height(&self) -> u16 {
        match self {
            Self::Text(_) => 3,
            Self::TextArea { rows, .. } => rows.saturating_add(2),
            Self::Select(input) => input.height() + 2,
        }
    }
}
pub struct Field {
    pub id: PaneId,
    pub label: String,
    pub input: FieldInput,
    original: String,
    placeholder: Option<String>,
    activation: Option<(Action, String)>,
}
impl Field {
    pub fn new(id: PaneId, label: impl Into<String>, value: impl Into<String>) -> Self {
        Self::with_input(id, label, FieldInput::Text(TextInput::new(value)))
    }
    pub fn textarea(
        id: PaneId,
        label: impl Into<String>,
        value: impl Into<String>,
        rows: u16,
    ) -> Self {
        Self::with_input(
            id,
            label,
            FieldInput::TextArea {
                input: TextArea::new(value),
                rows: rows.max(1),
            },
        )
    }
    pub fn select(id: PaneId, label: impl Into<String>, input: SelectInput) -> Self {
        Self::with_input(id, label, FieldInput::Select(input))
    }
    /// Enter/l or a click requests host work; `i` still edits the stored value directly.
    pub fn on_activate(mut self, intent: &'static str, label: impl Into<String>) -> Self {
        self.activation = Some((Action::Custom(intent), label.into()));
        self
    }
    pub fn placeholder(mut self, text: impl Into<String>) -> Self {
        self.placeholder = Some(text.into());
        self
    }
    fn with_input(id: PaneId, label: impl Into<String>, input: FieldInput) -> Self {
        let original = input.value().to_owned();
        Self {
            id,
            label: label.into(),
            input,
            original,
            placeholder: None,
            activation: None,
        }
    }
}

/// Independent field drafts. The host validates values and decides when to save.
pub struct Form {
    fields: Vec<Field>,
    submit: Option<Button>,
    scroll: ScrollState,
    area: Rect,
    field_areas: Vec<(PaneId, Rect)>,
    last_focused: Option<PaneId>,
    follow_focus: bool,
}
impl Form {
    pub fn new(fields: Vec<Field>) -> Result<Self, &'static str> {
        if fields.is_empty() {
            return Err("A form needs at least one field");
        }
        if fields
            .iter()
            .enumerate()
            .any(|(i, f)| fields[..i].iter().any(|p| p.id == f.id))
        {
            return Err("Duplicate form field identity");
        }
        Ok(Self {
            fields,
            submit: None,
            scroll: ScrollState::default(),
            area: Rect::default(),
            field_areas: vec![],
            last_focused: None,
            follow_focus: true,
        })
    }
    pub fn with_submit(mut self, button: Button) -> Result<Self, &'static str> {
        if self
            .fields
            .iter()
            .any(|field| field.id == button.target().id)
        {
            return Err("Duplicate form control identity");
        }
        self.submit = Some(button);
        Ok(self)
    }
    pub fn mark_saved(&mut self) {
        for field in &mut self.fields {
            field.original = field.input.value().to_owned();
        }
    }
    pub fn height(&self) -> u16 {
        self.fields.iter().fold(
            if self.submit.is_some() { 2u16 } else { 0 },
            |height, field| height.saturating_add(field.input.height()),
        )
    }
    pub fn targets(&self) -> Vec<Target> {
        self.fields
            .iter()
            .map(|field| Target::new(field.id, Kind::Input))
            .chain(self.submit.iter().map(Button::target))
            .collect()
    }
    pub fn adjacent_field(&self, current: PaneId, backwards: bool) -> Option<PaneId> {
        let targets = self.targets();
        let index = targets.iter().position(|target| target.id == current)?;
        let next = if backwards {
            index.saturating_sub(1)
        } else {
            (index + 1).min(targets.len() - 1)
        };
        Some(targets[next].id)
    }
    pub fn cycle_field(&self, current: PaneId, backwards: bool) -> Option<PaneId> {
        let targets = self.targets();
        let index = targets.iter().position(|target| target.id == current)?;
        let step = if backwards { targets.len() - 1 } else { 1 };
        Some(targets[(index + step) % targets.len()].id)
    }
    pub fn activation(&self, id: PaneId) -> Option<(Action, &str)> {
        self.fields
            .iter()
            .find(|field| field.id == id)?
            .activation
            .as_ref()
            .map(|(action, label)| (*action, label.as_str()))
    }
    fn activation_at(&self, pos: Position) -> Option<Action> {
        self.field_areas
            .iter()
            .find(|(_, area)| area.inner(ratatui::layout::Margin::new(1, 1)).contains(pos))
            .and_then(|(id, _)| self.activation(*id).map(|(action, _)| action))
    }
    pub fn value(&self, id: PaneId) -> Option<&str> {
        self.fields
            .iter()
            .find(|field| field.id == id)
            .map(|field| field.input.value())
    }
    pub fn input_mut(&mut self, id: PaneId) -> Option<&mut TextInput> {
        self.fields
            .iter_mut()
            .find(|field| field.id == id)
            .and_then(|field| match &mut field.input {
                FieldInput::Text(input) => Some(input),
                _ => None,
            })
    }
    pub fn field_mut(&mut self, id: PaneId) -> Option<&mut FieldInput> {
        self.fields
            .iter_mut()
            .find(|field| field.id == id)
            .map(|field| &mut field.input)
    }
    pub fn begin_edit(&mut self, id: PaneId) {
        self.follow_focus = true;
        match self.field_mut(id) {
            Some(FieldInput::Select(input)) => input.begin(),
            Some(FieldInput::TextArea { input, .. }) => input.focus_cursor(),
            _ => {}
        }
    }
    pub fn cancel_edit(&mut self, id: PaneId) {
        if let Some(FieldInput::Select(input)) = self.field_mut(id) {
            input.cancel();
        }
    }
    /// Enter commits a text/select field; a textarea stays in Insert and adds a newline.
    pub fn accept(&mut self, id: PaneId) -> bool {
        match self.field_mut(id) {
            Some(FieldInput::TextArea { input, .. }) => {
                input.insert("\n");
                true
            }
            Some(FieldInput::Select(input)) => {
                input.accept();
                false
            }
            _ => false,
        }
    }
    pub fn edit(&mut self, id: PaneId, key: KeyEvent) -> bool {
        self.follow_focus = true;
        match self.field_mut(id) {
            Some(FieldInput::Text(input)) => input.edit(key),
            Some(FieldInput::TextArea { input, .. }) => input.edit(key),
            Some(FieldInput::Select(input)) => input.edit(key),
            None => false,
        }
    }
    pub fn insert(&mut self, id: PaneId, value: &str) {
        self.follow_focus = true;
        match self.field_mut(id) {
            Some(FieldInput::Text(input)) => input.insert(value),
            Some(FieldInput::TextArea { input, .. }) => input.insert(value),
            _ => {}
        }
    }
    pub fn original_value(&self, id: PaneId) -> Option<&str> {
        self.fields
            .iter()
            .find(|field| field.id == id)
            .map(|field| field.original.as_str())
    }
    pub fn field_changed(&self, id: PaneId) -> bool {
        self.fields
            .iter()
            .find(|field| field.id == id)
            .is_some_and(|field| field.input.value() != field.original)
    }
    pub fn is_dirty(&self) -> bool {
        self.fields
            .iter()
            .any(|field| field.input.value() != field.original)
    }
    fn visible_fields(&self, start: usize, height: u16) -> usize {
        if height == 0 {
            return 0;
        }
        let mut remaining = height;
        let mut count = 0;
        for field in &self.fields[start..] {
            let height = field.input.height();
            if height > remaining && count > 0 {
                break;
            }
            count += 1;
            remaining = remaining.saturating_sub(height);
            if remaining == 0 {
                break;
            }
        }
        count
    }
    pub fn scroll_at(&mut self, position: Position, amount: i32) -> bool {
        if !self.area.contains(position) {
            return false;
        }
        let target = self
            .field_areas
            .iter()
            .find(|(_, area)| area.contains(position))
            .map(|(id, _)| *id);
        let changed = match target.and_then(|id| self.field_mut(id)) {
            Some(FieldInput::TextArea { input, .. }) => input.scroll(amount),
            Some(FieldInput::Select(input)) => input.scroll(amount),
            _ => false,
        };
        if changed {
            return true;
        }
        let changed = self.scroll.scroll(amount.signum());
        if changed {
            self.follow_focus = false;
        }
        changed
    }
    pub fn render(
        &mut self,
        frame: &mut Frame,
        area: Rect,
        focus: &mut Focus,
        active: bool,
        theme: Theme,
    ) {
        let area = if let Some(button) = &self.submit {
            let row = Rect {
                y: area.bottom().saturating_sub(1).max(area.y),
                height: area.height.min(1),
                ..area
            };
            button.render(frame, row, focus, active, theme);
            Rect {
                height: area.height.saturating_sub(2),
                ..area
            }
        } else {
            area
        };
        self.area = area;
        self.field_areas.clear();
        if area.is_empty() {
            return;
        }
        let focused = focus.context().pane;
        if self.last_focused != Some(focused) {
            self.follow_focus = true;
            self.last_focused = Some(focused);
        }
        let mut start = self.scroll.offset().min(self.fields.len() - 1);
        if self.follow_focus
            && let Some(index) = self.fields.iter().position(|f| f.id == focused)
        {
            start = start.min(index);
            while index >= start + self.visible_fields(start, area.height) {
                start += 1;
            }
        }
        let visible = self.visible_fields(start, area.height);
        self.scroll.restore_offset(start);
        self.scroll.update(self.fields.len(), visible);
        start = self.scroll.offset();
        let content = self.scroll.metrics().content_area(area);
        let mut y = content.y;
        let areas: Vec<_> = self
            .fields
            .iter()
            .skip(start)
            .take(visible)
            .map(|field| {
                let height = field.input.height().min(content.bottom().saturating_sub(y));
                let area = Rect::new(content.x, y, content.width, height);
                y += height;
                area
            })
            .collect();
        for (field, area) in self.fields.iter_mut().skip(start).zip(areas.iter()) {
            self.field_areas.push((field.id, *area));
            if active {
                focus.set_area(field.id, *area);
            }
            let focused = active && focus.is_focused(field.id);
            let input = Pane::new(&field.label)
                .focused(focused)
                .render(frame, *area, theme);
            let editing = focused && focus.context().mode == Mode::Insert;
            if !editing
                && field.input.value().is_empty()
                && !matches!(field.input, FieldInput::Select(_))
                && let Some(placeholder) = &field.placeholder
            {
                frame.render_widget(Paragraph::new(theme.line(placeholder, Role::Muted)), input);
                continue;
            }
            match &mut field.input {
                FieldInput::Text(value) => pane::input(frame, input, value, editing, theme),
                FieldInput::TextArea { input: value, .. } => {
                    let view = value.viewport(input.width, input.height);
                    let lines = view
                        .lines
                        .into_iter()
                        .map(ratatui::text::Line::from)
                        .collect::<Vec<_>>();
                    frame.render_widget(Paragraph::new(lines), view.scroll.content_area(input));
                    view.scroll.render(frame, input, theme);
                    if editing && view.cursor_visible && !input.is_empty() {
                        frame.set_cursor_position((
                            input.x + view.cursor.0,
                            input.y + view.cursor.1,
                        ));
                    }
                }
                FieldInput::Select(value) => value.render(frame, input, theme),
            }
        }
        self.scroll.metrics().render(frame, area, theme);
    }
}

/// Form motions are scoped to these fields; Insert mode continues to receive text.
pub fn bindings(fields: &[PaneId]) -> Vec<Binding> {
    fields
        .iter()
        .flat_map(|id| {
            [
                (Key::char('j'), Action::NextField, "Next field"),
                (Key::char('k'), Action::PreviousField, "Previous field"),
                (Key::code(KeyCode::Down), Action::NextField, "Next field"),
                (
                    Key::code(KeyCode::Up),
                    Action::PreviousField,
                    "Previous field",
                ),
            ]
            .into_iter()
            .flat_map(|(key, action, label)| {
                [Kind::Input, Kind::Button].map(|kind| {
                    Binding::new(vec![key], action, label)
                        .pane(*id)
                        .kind(kind)
                        .command_scope(CommandScope::Pane)
                })
            })
        })
        .collect()
}
