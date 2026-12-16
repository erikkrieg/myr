//! Optional period picker composition. Hosts supply calendar context and apply the result.
use crate::{
    button::Button,
    focus::{Mode, PaneId},
    form::{Field, FieldInput, Form, FormSession, SelectInput, SelectOption},
    help::Help,
    interaction::FilterSession,
    keys::{Action, Binding, BindingGroup, Key},
    pane::{Footer, Pane},
    theme::{Role, Theme},
};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseEvent, MouseEventKind};
pub use myr_period::{Context, Range};
use ratatui::{Frame, layout::Rect};
use std::time::Instant;

mod widget;

const EXPRESSION: PaneId = PaneId("period-expression");
const PRESET: PaneId = PaneId("period-presets");
const APPLY: PaneId = PaneId("period-apply");
const PRESET_NAMES: &[&str] = &[
    "This month",
    "Last month",
    "Last 7 days",
    "Last 30 days",
    "Year to date",
    "Last year",
    "All history",
];
/// A named period expression resolved in the picker's calendar context.
#[derive(Clone, Debug)]
pub struct Preset {
    /// Label shown in the preset list.
    pub name: String,
    /// Expression to preview and copy into the input when the user chooses this preset.
    pub expression: String,
}
/// Returns presets for this month, last month, the last 7 and 30 days,
/// year to date, last year and all history.
pub fn calendar_presets() -> Vec<Preset> {
    PRESET_NAMES
        .iter()
        .map(|name| Preset {
            name: (*name).into(),
            expression: (*name).into(),
        })
        .collect()
}
/// The action the host should take after a picker event.
#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Keep the picker open and leave the applied range unchanged.
    Pending,
    /// Apply the validated `range`. Close the picker if `close` is `true`.
    /// For example, `:w` keeps it open and `:wq` closes it.
    Apply {
        /// Validated date range for the host to apply.
        range: Range,
        /// Whether to dismiss the picker after applying the range.
        close: bool,
    },
    /// Dismiss the picker and discard any unapplied edits.
    Cancel,
}

/// A date range editor with a live preview, optional presets and searchable help.
pub struct PeriodPicker {
    context: Context,
    form: FormSession,
    choices: Vec<Preset>,
    resolved: Result<Range, String>,
    help: Option<Help>,
    help_filter: Option<FilterSession<usize>>,
}
impl PeriodPicker {
    /// Opens `current` in insert mode and selects the first preset with matching
    /// bounds in `context`. Pass an empty `choices` list to omit the preset field.
    pub fn new(current: Range, context: Context, choices: Vec<Preset>) -> Self {
        let mut fields = vec![Field::new(EXPRESSION, "expression", current.expression())];
        if !choices.is_empty() {
            fields.push(Field::select(
                PRESET,
                "preset",
                Self::select(&choices, Self::matching_preset(current, context, &choices)),
            ));
        }
        let form = Form::new(fields)
            .unwrap()
            .with_submit(Button::new(APPLY, "apply", 'a').unwrap())
            .unwrap();
        let mut form = FormSession::new(form, APPLY, 'a').unwrap();
        form.focus.set_mode(Mode::Insert);
        Self {
            context,
            form,
            choices,
            resolved: Range::new(current.from, current.to),
            help: None,
            help_filter: None,
        }
    }
    fn matching_preset(current: Range, context: Context, choices: &[Preset]) -> Option<usize> {
        choices
            .iter()
            .position(|p| myr_period::resolve(&p.expression, context).ok() == Some(current))
    }
    fn select(choices: &[Preset], selected: Option<usize>) -> SelectInput {
        let options = choices
            .iter()
            .enumerate()
            .map(|(i, p)| SelectOption::new(i.to_string(), &p.name))
            .collect();
        match selected {
            Some(index) => SelectInput::new(options, &index.to_string()),
            None => SelectInput::unselected(options, "Custom range"),
        }
        .unwrap()
    }
    /// Returns the active input mode, including `Mode::Filter` while searching help.
    pub fn mode(&self) -> Mode {
        if self.help_filter.is_some() {
            Mode::Filter
        } else if self.help.is_some() {
            Mode::Normal
        } else {
            self.form.mode()
        }
    }
    /// Returns the draft range or a borrowed validation message. Browsing presets
    /// previews the highlighted choice before the user accepts it.
    pub fn preview(&self) -> Result<Range, &str> {
        self.resolved.as_ref().copied().map_err(String::as_str)
    }
    fn apply(&self, close: bool) -> Outcome {
        self.preview()
            .map(|range| Outcome::Apply { range, close })
            .unwrap_or(Outcome::Pending)
    }
    fn update(&mut self, expression_before: &str, preset_before: &str) {
        if self.form.form.value(EXPRESSION).unwrap() != expression_before {
            if let Some(input) = self.form.form.field_mut(PRESET) {
                *input = FieldInput::Select(Self::select(&self.choices, None));
            }
        } else if let Some(value) = self.form.form.value(PRESET)
            && value != preset_before
            && let Ok(index) = value.parse::<usize>()
        {
            self.form
                .form
                .input_mut(EXPRESSION)
                .unwrap()
                .set(self.choices[index].expression.clone());
        }
        let expression = if self.form.focus.context().pane == PRESET && self.mode() == Mode::Insert
        {
            match self.form.form.field_mut(PRESET) {
                Some(FieldInput::Select(input)) => input
                    .preview_value()
                    .parse::<usize>()
                    .ok()
                    .map(|index| self.choices[index].expression.as_str()),
                _ => None,
            }
        } else {
            None
        };
        self.resolved = myr_period::resolve(
            expression.unwrap_or(self.form.form.value(EXPRESSION).unwrap()),
            self.context,
        );
    }
    fn before(&self) -> (String, String) {
        (
            self.form.form.value(EXPRESSION).unwrap().into(),
            self.form.form.value(PRESET).unwrap_or("").into(),
        )
    }
    /// Pastes into the active expression, command line or help filter.
    pub fn paste(&mut self, text: &str) {
        if let Some(filter) = &mut self.help_filter {
            filter.input.insert(text);
            self.help
                .as_mut()
                .unwrap()
                .set_query(filter.input.value().into());
        } else if self.help.is_none() {
            let (expression, preset) = self.before();
            self.form.paste(text);
            self.update(&expression, &preset);
        }
    }
    /// Handles a key and returns the requested host action. Submitting an invalid
    /// expression leaves the picker open with `Outcome::Pending`.
    pub fn key(&mut self, key: KeyEvent) -> Outcome {
        if self.help.is_some() {
            return self.help_key(key);
        }
        if key.code == KeyCode::Esc && self.mode() == Mode::Normal {
            return Outcome::Cancel;
        }
        if key.code == KeyCode::Char('?') && self.mode() == Mode::Normal {
            self.open_help();
            return Outcome::Pending;
        }
        let (expression, preset) = self.before();
        if key.modifiers.contains(KeyModifiers::CONTROL)
            && matches!(key.code, KeyCode::Char('j' | 'k'))
            && self.mode() != Mode::Command
            && !self.choices.is_empty()
        {
            self.move_preset(key.code == KeyCode::Char('k'));
            self.update(&expression, &preset);
            return Outcome::Pending;
        }
        if key.code == KeyCode::Enter
            && self.form.focus.context().pane == EXPRESSION
            && self.mode() == Mode::Insert
        {
            return self.apply(true);
        }
        let action = self.form.key(key, Instant::now());
        self.update(&expression, &preset);
        match action {
            Some(Action::Save) => self.apply(false),
            Some(Action::SaveClose | Action::Custom("submit")) => self.apply(true),
            _ => Outcome::Pending,
        }
    }
    fn move_preset(&mut self, previous: bool) {
        let editing = self.form.focus.context().pane == PRESET && self.mode() == Mode::Insert;
        if !editing {
            self.form.form.cancel_edit(self.form.focus.context().pane);
            self.form.focus.focus(PRESET);
            self.form.form.begin_edit(PRESET);
            self.form.focus.set_mode(Mode::Insert);
        } else {
            self.form.form.edit(
                PRESET,
                KeyEvent::new(
                    KeyCode::Char(if previous { 'k' } else { 'j' }),
                    KeyModifiers::NONE,
                ),
            );
        }
    }
    /// Handles a mouse event using the last rendered layout. While help is open,
    /// the wheel scrolls help and the picker stays open.
    pub fn mouse(&mut self, event: MouseEvent) -> Outcome {
        if let Some(help) = &mut self.help {
            match event.kind {
                MouseEventKind::ScrollUp => {
                    help.scroll(-3);
                }
                MouseEventKind::ScrollDown => {
                    help.scroll(3);
                }
                _ => (),
            }
            return Outcome::Pending;
        }
        let (expression, preset) = self.before();
        let action = self.form.mouse(event);
        self.update(&expression, &preset);
        match action {
            Some(Action::Save) => self.apply(false),
            Some(Action::SaveClose | Action::Custom("submit")) => self.apply(true),
            _ => Outcome::Pending,
        }
    }
    /// Shows the preview or validation error above the reference year and `Context::today`.
    pub fn footer(&self, theme: Theme) -> Footer<'static> {
        let preview = match self.preview() {
            Ok(range) => theme.line(range.label(), Role::Strong),
            Err(error) => theme.line(error, Role::Negative),
        };
        Footer::new(vec![
            preview,
            theme.line(
                format!(
                    "Reference year {} · today {}",
                    self.context.reference_year, self.context.today
                ),
                Role::Muted,
            ),
        ])
    }
    /// Draws a focused period pane with its preview footer in `area`.
    pub fn render(&mut self, frame: &mut Frame, area: Rect, theme: Theme) {
        let body = Pane::new("period")
            .focused(true)
            .footer(self.footer(theme))
            .render(frame, area, theme);
        self.render_content(
            frame,
            crate::widget::View {
                area: body,
                outer: area,
                focused: true,
                bordered: true,
                theme,
            },
        );
    }
    /// Draws the form inside a host-provided pane. Open help covers `view.outer`.
    pub fn render_content(&mut self, frame: &mut Frame, view: crate::widget::View) {
        let theme = view.theme;
        let area = view.outer;
        crate::Widget::render(&mut self.form, frame, view);
        if let Some(help) = &mut self.help {
            let area = crate::pane::clear_overlay(frame, area, crate::pane::Placement::Fill);
            let content = Pane::new("period help")
                .focused(true)
                .controls(theme.hint_line(&[("/", &format!("Filter: {}", help.query()))]))
                .render(frame, area, theme);
            help.render(frame, content, theme);
            if let Some(filter) = &self.help_filter {
                crate::input_area::InputLine {
                    title: "filter",
                    prefix: "/ ",
                    presentation: crate::input_area::InputPresentation::BottomBorder,
                    active: true,
                }
                .render_on_border(frame, area, &filter.input, theme);
            }
        }
    }
    fn open_help(&mut self) {
        let mut bindings: Vec<Binding> = self
            .form
            .bindings()
            .into_iter()
            .filter(|b| {
                matches!(
                    b.action,
                    Action::Commands
                        | Action::Insert
                        | Action::Accept
                        | Action::FocusNext
                        | Action::FocusPrevious
                        | Action::NextField
                        | Action::PreviousField
                        | Action::Custom("submit")
                )
            })
            .cloned()
            .collect();
        for binding in &mut bindings {
            if binding.action == Action::Custom("submit") {
                binding.label = "Apply period".into();
            } else if binding.action == Action::Commands {
                binding.label = "Form commands: w save, wq save and close".into();
            }
        }
        bindings.extend(
            [
                Binding::new(
                    vec![Key::ctrl('j')],
                    Action::Custom("next-preset"),
                    "Open / next preset",
                ),
                Binding::new(
                    vec![Key::ctrl('k')],
                    Action::Custom("previous-preset"),
                    "Open / previous preset",
                ),
                Binding::new(
                    vec![Key::char('j')],
                    Action::Down,
                    "Next option in open preset select",
                )
                .modes(&[Mode::Insert]),
                Binding::new(
                    vec![Key::char('k')],
                    Action::Up,
                    "Previous option in open preset select",
                )
                .modes(&[Mode::Insert]),
                Binding::new(
                    vec![Key::code(KeyCode::Esc)],
                    Action::Escape,
                    "Leave input; cancel in Normal mode",
                ),
            ]
            .map(|b| b.group(BindingGroup::Editing)),
        );
        self.help = Some(Help::new(&[("Period", bindings.iter().collect())]));
    }
    fn help_key(&mut self, key: KeyEvent) -> Outcome {
        if let Some(filter) = &mut self.help_filter {
            match key.code {
                KeyCode::Enter => {
                    self.help_filter = None;
                }
                KeyCode::Esc => {
                    let (query, offset) = self.help_filter.take().unwrap().cancel();
                    let help = self.help.as_mut().unwrap();
                    help.set_query(query);
                    help.restore_offset(offset);
                }
                _ => {
                    filter.input.edit(key);
                    self.help
                        .as_mut()
                        .unwrap()
                        .set_query(filter.input.value().into());
                }
            }
        } else {
            match key.code {
                KeyCode::Esc | KeyCode::Char('?') => self.help = None,
                KeyCode::Char('/') => {
                    let help = self.help.as_ref().unwrap();
                    self.help_filter = Some(FilterSession::new(help.query(), help.offset()));
                }
                KeyCode::Char('j') | KeyCode::Down => {
                    self.help.as_mut().unwrap().scroll(1);
                }
                KeyCode::Char('k') | KeyCode::Up => {
                    self.help.as_mut().unwrap().scroll(-1);
                }
                _ => (),
            }
        }
        Outcome::Pending
    }
}

#[cfg(test)]
mod tests;
