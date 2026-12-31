mod adjustment;
#[cfg(test)]
mod batch_tests;
pub use adjustment::Step;
mod editor;
mod feedback;
pub use editor::{FormOpen, FormSettings};
mod commands;
mod model;
#[cfg(test)]
mod navigation_tests;
mod select;
mod session;
mod submission;
pub use model::{ModelForm, TextField};
pub use select::{SelectInput, SelectOption};
pub use session::FormSession;
pub use submission::{Submission, SubmissionError, SubmissionMode};

/// Request submission using the form's submit button or shortcut.
/// The host validates and persists the draft.
pub const SUBMIT: Action = Action::Custom("submit");
/// Move to the submit button without requesting a save.
pub const FOCUS_SUBMIT: Action = Action::Custom("focusSubmit");
/// Edit the form's fields as JSON in an external editor.
pub const EDIT: Action = Action::Custom("editForm");
/// Discard the retained external editor draft.
pub const DISCARD_EDIT: Action = Action::Custom("discardFormEdit");
/// Clear the focused field when its contract allows it.
pub const CLEAR_FIELD: Action = Action::Custom("clearFormField");
/// Restore the focused field's initial value.
pub const RESET_FIELD: Action = Action::Custom("resetFormField");

/// Default form commands ask the host to validate, persist and close after success.
pub fn commands() -> [crate::commands::Command; 2] {
    [
        crate::commands::Command::new("w", "Save changes", Action::Save),
        crate::commands::Command::new("wq", "Save and close", Action::SaveClose),
    ]
}

use crate::{
    button::{ActionButton, Button},
    focus::{Focus, Kind, Mode, PaneId, Target},
    input::{TextArea, TextInput},
    keys::{Action, Binding, CommandScope, Key},
    pane,
    scroll::ScrollState,
    theme::{Role, Theme},
};
use crossterm::event::{KeyCode, KeyEvent};
use ratatui::{
    Frame,
    layout::{Position, Rect},
    widgets::Paragraph,
};

/// The editor and draft state for one form field.
pub enum FieldInput {
    /// A single line of editable text.
    Text(TextInput),
    /// A multiline editor. `input` holds the draft and cursor, and `rows` sets
    /// the requested height in terminal rows, excluding borders.
    TextArea {
        /// Draft and cursor state retained by the editor.
        input: TextArea,
        /// Requested content height in terminal rows, excluding borders.
        rows: u16,
    },
    /// A list of options with one committed value or no selection.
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
    fn accepts(&self, value: &str) -> bool {
        match self {
            Self::Select(input) => input.accepts_value(value),
            _ => true,
        }
    }
    fn set(&mut self, value: &str) {
        match self {
            Self::Text(input) => input.set(value),
            Self::TextArea { input, .. } => *input = TextArea::new(value),
            Self::Select(input) => input.set_value(value),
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
/// A labeled form control that tracks changes against its opening or last saved value.
pub struct Field {
    /// Unique control ID used for focus, value lookup, and submission.
    pub id: PaneId,
    /// Field heading. The form appends `*` when the value changes.
    pub label: String,
    /// The field’s editor, including its current draft.
    pub input: FieldInput,
    original: String,
    mixed: bool,
    assigned: bool,
    placeholder: Option<String>,
    activation: Option<(Action, String)>,
    adjust: Option<adjustment::Adjust>,
    replace_on_type: bool,
}
impl Field {
    /// Creates a single-line field with the cursor at the end of `value`.
    pub fn new(id: PaneId, label: impl Into<String>, value: impl Into<String>) -> Self {
        Self::with_input(id, label, FieldInput::Text(TextInput::new(value)))
    }
    /// Creates a multiline field with the cursor at the start of `value`.
    /// `rows` sets the height inside the borders. Zero requests one row.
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
    /// Takes ownership of the select and records its committed value as the field’s baseline.
    pub fn select(id: PaneId, label: impl Into<String>, input: SelectInput) -> Self {
        Self::with_input(id, label, FieldInput::Select(input))
    }
    /// Enter or a click requests host work. `i` still edits directly.
    /// `l` also activates unless [`Self::on_adjust`] handles it.
    pub fn on_activate(mut self, intent: &'static str, label: impl Into<String>) -> Self {
        self.activation = Some((Action::Custom(intent), label.into()));
        self
    }
    /// Displays a hint when an empty text field or text area is idle. The hint
    /// leaves the value unchanged. For a select, use `SelectInput::unselected`.
    pub fn placeholder(mut self, text: impl Into<String>) -> Self {
        self.placeholder = Some(text.into());
        self
    }
    /// Start a batch field with different source values. Editing supplies one value for all records.
    /// Untouched mixed fields produce no change; they are not an empty string or a select option.
    pub fn mixed(mut self) -> Self {
        self.input.set("");
        self.original.clear();
        self.mixed = true;
        self
    }
    fn changed(&self) -> bool {
        self.input.value() != self.original || (self.mixed && self.assigned)
    }
    fn unresolved(&self) -> bool {
        self.mixed && !self.changed()
    }
    fn with_input(id: PaneId, label: impl Into<String>, input: FieldInput) -> Self {
        let original = input.value().to_owned();
        Self {
            id,
            label: label.into(),
            input,
            original,
            mixed: false,
            assigned: false,
            placeholder: None,
            activation: None,
            adjust: None,
            replace_on_type: false,
        }
    }
}

/// Independent field drafts. The host validates values and decides when to save.
pub struct Form {
    fields: Vec<Field>,
    submit: Option<Button>,
    cancel: Option<Box<(PaneId, ActionButton)>>,
    arrows: Option<adjustment::Arrows>,
    scroll: ScrollState,
    area: Rect,
    field_areas: Vec<(PaneId, Rect)>,
    last_focused: Option<PaneId>,
    follow_focus: bool,
}
impl Form {
    /// Creates a form in field order with no submit button. Returns an error
    /// if `fields` is empty or two fields share an ID.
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
            cancel: None,
            arrows: None,
            scroll: ScrollState::default(),
            area: Rect::default(),
            field_areas: vec![],
            last_focused: None,
            follow_focus: true,
        })
    }
    /// Adds or replaces the submit button after the fields.
    /// Returns an error if its ID belongs to a field or the cancel button.
    pub fn with_submit(mut self, button: Button) -> Result<Self, &'static str> {
        if self
            .fields
            .iter()
            .any(|field| field.id == button.target().id)
            || self.is_cancel(button.target().id)
        {
            return Err("Duplicate form control identity");
        }
        self.submit = Some(button);
        Ok(self)
    }
    /// Add a compact Cancel button beside the submit button. Activating it
    /// reports [`Action::Escape`] to the host without modifying the draft.
    /// Call after [`Self::with_submit`] with a distinct ID.
    pub fn with_cancel(mut self, id: PaneId) -> Result<Self, &'static str> {
        let Some(submit) = &self.submit else {
            return Err("Cancel needs a submit button");
        };
        if submit.target().id == id || self.fields.iter().any(|f| f.id == id) {
            return Err("Duplicate form control identity");
        }
        self.cancel = Some(Box::new((
            id,
            ActionButton::new("cancel", Action::Escape).shortcut(Key::code(KeyCode::Esc)),
        )));
        Ok(self)
    }
    fn is_cancel(&self, id: PaneId) -> bool {
        self.cancel
            .as_deref()
            .is_some_and(|(cancel, _)| *cancel == id)
    }
    /// Call after saving the current draft to make changed values the new baseline.
    /// Untouched mixed fields stay mixed.
    pub fn mark_saved(&mut self) {
        for field in &mut self.fields {
            if field.changed() {
                field.mixed = false;
                field.assigned = false;
                field.original = field.input.value().to_owned();
            }
        }
    }
    /// Preferred rows for all fields, borders and actions. A submit button on
    /// its own requests three rows, a submit/cancel pair shares one.
    /// An open select shows up to five options. Rendering also works with fewer rows.
    pub fn height(&self) -> u16 {
        self.field_height()
            .saturating_add(match (&self.submit, &self.cancel) {
                (None, _) => 0,
                (_, Some(_)) => 1,
                _ => 3,
            })
    }
    fn field_height(&self) -> u16 {
        self.fields.iter().fold(0u16, |height, field| {
            height.saturating_add(field.input.height())
        })
    }
    /// Returns focus targets in field order, followed by any submit and cancel buttons.
    pub fn targets(&self) -> Vec<Target> {
        self.fields
            .iter()
            .map(|field| Target::new(field.id, Kind::Input))
            .chain(self.submit.iter().map(Button::target))
            .chain(
                self.cancel
                    .as_deref()
                    .map(|(id, _)| Target::new(*id, Kind::Button)),
            )
            .collect()
    }
    /// Returns the next control ID, or the previous one if `backwards` is set.
    /// Returns `current` at the boundary and `None` for an unknown ID.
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
    /// Returns the next control ID in focus order, wrapping at the end. Set
    /// `backwards` to step in reverse. Returns `None` for an unknown ID.
    pub fn cycle_field(&self, current: PaneId, backwards: bool) -> Option<PaneId> {
        let targets = self.targets();
        let index = targets.iter().position(|target| target.id == current)?;
        let step = if backwards { targets.len() - 1 } else { 1 };
        Some(targets[(index + step) % targets.len()].id)
    }
    /// Returns the action and label set by `Field::on_activate`, or `None`
    /// if the field is unknown or has no custom activation.
    pub fn activation(&self, id: PaneId) -> Option<(Action, &str)> {
        self.fields
            .iter()
            .find(|field| field.id == id)?
            .activation
            .as_ref()
            .map(|(action, label)| (*action, label.as_str()))
    }
    fn value_at(&self, pos: Position) -> Option<PaneId> {
        self.field_areas
            .iter()
            .find(|(_, area)| Field::activation_area(*area).contains(pos))
            .map(|(id, _)| *id)
    }
    /// Current value, or `None` for an untouched mixed field (or unknown ID).
    pub fn value(&self, id: PaneId) -> Option<&str> {
        self.fields
            .iter()
            .find(|field| field.id == id)
            .filter(|field| !field.unresolved())
            .map(|field| field.input.value())
    }
    /// Only edited fields. An empty string means an explicit clear, never "keep".
    /// Validate and apply this patch to app-owned records before calling `mark_saved`.
    pub fn changes(&self) -> impl Iterator<Item = (PaneId, &str)> {
        self.fields
            .iter()
            .filter(|field| field.changed())
            .map(|field| (field.id, field.input.value()))
    }
    /// Assign even an empty value to a mixed field. Select values must be available choices.
    pub fn set_value(&mut self, id: PaneId, value: &str) -> Result<(), String> {
        let field = self
            .fields
            .iter_mut()
            .find(|field| field.id == id)
            .ok_or_else(|| format!("Unknown form field {}", id.0))?;
        if !field.input.accepts(value) {
            return Err(format!("{value} is not an available choice for {}", id.0));
        }
        field.input.set(value);
        field.assigned = true;
        Ok(())
    }
    /// Restore the opening value, including an untouched mixed state.
    pub fn reset_field(&mut self, id: PaneId) -> bool {
        let Some(field) = self.fields.iter_mut().find(|field| field.id == id) else {
            return false;
        };
        let changed = field.changed();
        field.input.set(&field.original);
        field.assigned = false;
        changed
    }
    pub(super) fn can_clear(&self, id: PaneId) -> bool {
        self.fields
            .iter()
            .find(|field| field.id == id)
            .is_some_and(|field| field.input.accepts(""))
    }
    /// Borrows the single-line editor for `id`, returning `None` for other field types
    /// or an unknown ID.
    pub fn input_mut(&mut self, id: PaneId) -> Option<&mut TextInput> {
        self.fields
            .iter_mut()
            .find(|field| field.id == id)
            .and_then(|field| match &mut field.input {
                FieldInput::Text(input) => Some(input),
                _ => None,
            })
    }
    /// Borrows the field’s editor by ID, or returns `None` for an unknown field.
    /// Use `set_value` to record an explicit clear on a mixed field.
    pub fn field_mut(&mut self, id: PaneId) -> Option<&mut FieldInput> {
        self.fields
            .iter_mut()
            .find(|field| field.id == id)
            .map(|field| &mut field.input)
    }
    /// Makes the form follow focus again. Selects open at the committed option
    /// or the first choice. Text areas scroll to the cursor on the next render.
    /// The caller controls the focus mode.
    pub fn begin_edit(&mut self, id: PaneId) {
        self.follow_focus = true;
        if let Some(field) = self.fields.iter_mut().find(|field| field.id == id) {
            match &mut field.input {
                FieldInput::Select(input) => input.begin(),
                FieldInput::TextArea { input, .. } => input.focus_cursor(),
                FieldInput::Text(_) => field.replace_on_type = field.adjust.is_some(),
            }
        }
    }
    fn begin_session_edit(&mut self, id: PaneId, traversing: bool) {
        self.begin_edit(id);
        if let Some(field) = self.fields.iter_mut().find(|f| f.id == id) {
            let mixed = field.unresolved();
            if let FieldInput::Select(input) = &mut field.input
                && (mixed || (traversing && !input.has_selection()))
            {
                input.begin_unchanged();
            }
        }
    }
    /// Discards a pending select choice. Text edits remain in the draft.
    pub fn cancel_edit(&mut self, id: PaneId) {
        if let Some(FieldInput::Select(input)) = self.field_mut(id) {
            input.cancel();
        }
    }
    fn accept_selection(&mut self, id: PaneId) {
        if let Some(field) = self.fields.iter_mut().find(|f| f.id == id)
            && let FieldInput::Select(input) = &mut field.input
            && input.is_open()
        {
            input.accept();
            field.assigned = input.has_selection();
        }
    }
    /// Enter commits a text/select field; a textarea stays in Insert and adds a newline.
    pub fn accept(&mut self, id: PaneId) -> bool {
        match self.field_mut(id) {
            Some(FieldInput::TextArea { input, .. }) => {
                input.insert("\n");
                true
            }
            Some(FieldInput::Select(_)) => {
                self.accept_selection(id);
                false
            }
            _ => false,
        }
    }
    /// Applies a key and returns `true` if the text, cursor position, or select
    /// highlight changes. On an empty mixed text field, Backspace or Delete can
    /// record an explicit clear even when this returns `false`.
    pub fn edit(&mut self, id: PaneId, key: KeyEvent) -> bool {
        self.follow_focus = true;
        let Some(field) = self.fields.iter_mut().find(|field| field.id == id) else {
            return false;
        };
        let changed = match &mut field.input {
            FieldInput::Text(input) => {
                if field.replace_on_type && TextInput::is_typing(key) {
                    input.set("");
                }
                field.replace_on_type = false;
                input.edit(key)
            }
            FieldInput::TextArea { input, .. } => input.edit(key),
            FieldInput::Select(input) => return input.edit(key),
        };
        if changed || matches!(key.code, KeyCode::Backspace | KeyCode::Delete) {
            field.assigned = true;
        }
        changed
    }
    /// Inserts text at the cursor, stripping control characters. Text areas keep
    /// line breaks as `\n`. Selects and unknown IDs ignore the insertion.
    pub fn insert(&mut self, id: PaneId, value: &str) {
        self.follow_focus = true;
        if let Some(field) = self.fields.iter_mut().find(|field| field.id == id) {
            let previous_len = field.input.value().len();
            match &mut field.input {
                FieldInput::Text(input) => {
                    if field.replace_on_type && value.chars().any(|c| !c.is_control()) {
                        input.set("");
                        field.replace_on_type = false;
                    }
                    input.insert(value);
                }
                FieldInput::TextArea { input, .. } => input.insert(value),
                _ => return,
            }
            field.assigned |= field.input.value().len() != previous_len;
        }
    }
    pub(super) fn choose_at(&mut self, id: PaneId, position: Position) -> bool {
        let Some(field) = self.fields.iter_mut().find(|field| field.id == id) else {
            return false;
        };
        if let FieldInput::Select(input) = &mut field.input
            && input.choose_at(position)
        {
            field.assigned = input.has_selection();
            return true;
        }
        false
    }
    /// Borrows the opening or last saved value. Unknown IDs return `None`.
    /// A mixed field returns `None` until its assigned value is marked saved.
    pub fn original_value(&self, id: PaneId) -> Option<&str> {
        self.fields
            .iter()
            .find(|field| field.id == id)
            .filter(|field| !field.mixed)
            .map(|field| field.original.as_str())
    }
    /// Returns `true` if `id` appears in `changes`, including an explicit clear
    /// of a mixed field. Unknown IDs return `false`.
    pub fn field_changed(&self, id: PaneId) -> bool {
        self.fields
            .iter()
            .find(|field| field.id == id)
            .is_some_and(Field::changed)
    }
    /// Returns `true` if any field has unsaved changes. A select preview has no
    /// effect until accepted.
    pub fn is_dirty(&self) -> bool {
        self.fields.iter().any(Field::changed)
    }
    fn fitting_fields<'a>(fields: impl Iterator<Item = &'a Field>, height: u16) -> usize {
        if height == 0 {
            return 0;
        }
        let mut remaining = height;
        let mut count = 0;
        for field in fields {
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
    /// Scrolls the text area or open select at a screen position by `amount` rows.
    /// Positive values scroll down. If the control cannot move, the form tries one
    /// field in that direction. Returns `true` if either moved.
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
    fn render_buttons(
        &mut self,
        frame: &mut Frame,
        area: &mut Rect,
        focus: &mut Focus,
        active: bool,
        theme: Theme,
        field_height: u16,
    ) {
        let Some(button) = &mut self.submit else {
            return;
        };
        if area.is_empty() || (area.height == 1 && focus.context().kind != Kind::Button) {
            return;
        }
        let height = if self.cancel.is_some() {
            1
        } else {
            button.submit_height(*area, field_height)
        };
        area.height -= height;
        let row = Rect::new(area.x, area.bottom(), area.width, height);
        if let Some((id, cancel)) = self.cancel.as_deref_mut() {
            let focused = focus.is_focused(*id);
            let both = button.compact_width() + 1 + cancel.width() <= usize::from(row.width);
            if both || focused {
                let offset = if both {
                    button.compact_width() as u16 + 1
                } else {
                    0
                };
                let space = Rect::new(row.x + offset, row.y, row.width - offset, 1);
                let hit = cancel.render(frame, space, active && focused, theme);
                if active {
                    focus.set_area(*id, hit);
                }
                if !both {
                    return;
                }
            }
        }
        button.render_submit(frame, row, focus, active, theme);
    }
    /// Draws visible fields and keeps the buttons at the bottom. A single
    /// row shows only the focused control.
    /// When `active`, registers visible controls with `focus` and highlights the
    /// focused control. Call `Focus::clear_areas` before each layout pass.
    pub fn render(
        &mut self,
        frame: &mut Frame,
        area: Rect,
        focus: &mut Focus,
        active: bool,
        theme: Theme,
    ) {
        let mut area = area.intersection(frame.area());
        let field_height = self.field_height();
        self.render_buttons(frame, &mut area, focus, active, theme, field_height);
        self.area = area;
        self.arrows = None;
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
        if field_height <= area.height {
            start = 0;
        } else if self.follow_focus
            && let Some(index) = self.fields.iter().position(|f| f.id == focused)
        {
            let count = Self::fitting_fields(self.fields[..=index].iter().rev(), area.height);
            start = start.clamp(index + 1 - count, index);
        }
        let mut visible = Self::fitting_fields(self.fields[start..].iter(), area.height);
        if start > 0 && start + visible == self.fields.len() {
            visible = Self::fitting_fields(self.fields.iter().rev(), area.height);
            start = self.fields.len() - visible;
        }
        self.scroll.restore_offset(start);
        self.scroll.update(self.fields.len(), visible);
        start = self.scroll.offset();
        let content = self.scroll.metrics().content_area(area);
        let mut y = content.y;
        for field in self.fields.iter_mut().skip(start).take(visible) {
            let height = field.input.height().min(content.bottom().saturating_sub(y));
            let area = Rect::new(content.x, y, content.width, height);
            y += height;
            self.field_areas.push((field.id, area));
            if active {
                focus.set_area(field.id, area);
            }
            let focused = active && focus.is_focused(field.id);
            let editing = focused && focus.context().mode == Mode::Insert;
            let input = field.render_frame(frame, area, theme, focused, editing);
            if !editing && field.unresolved() {
                frame.render_widget(
                    Paragraph::new(theme.line("Mixed values — unchanged", Role::Muted)),
                    input,
                );
                continue;
            }
            if !editing
                && field.input.value().is_empty()
                && !matches!(field.input, FieldInput::Select(_))
                && let Some(placeholder) = &field.placeholder
            {
                frame.render_widget(Paragraph::new(theme.line(placeholder, Role::Muted)), input);
                continue;
            }
            if focused
                && !editing
                && let Some(arrows) = field.render_adjustment(frame, input, theme)
            {
                self.arrows = Some(arrows);
                continue;
            }
            match &mut field.input {
                FieldInput::Text(value) => {
                    pane::input(frame, input, value, editing, theme);
                    if editing && field.replace_on_type {
                        adjustment::underline(frame, input, value);
                    }
                }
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
