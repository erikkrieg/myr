use super::*;
use crate::{
    input_area::{InputLine, InputPresentation},
    pane::Pane,
    selection::Motion,
};
use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use ratatui::{
    Frame,
    layout::{Constraint, Layout, Position, Rect},
    widgets::{Paragraph, Wrap},
};

pub enum CommandResult<R> {
    None,
    Close,
    Action(Action),
    Invocation(Action, String),
    Destination(R),
}
/// An optional single-pane command composition; catalogs still own destinations and validation.
pub struct CommandDialog<R> {
    title: String,
    menu: CommandMenu<R>,
    input: TextInput,
    picker: Picker<usize>,
    table: Table<usize>,
    error: Option<String>,
    settings: CommandSettings,
}
impl<R: Route> CommandDialog<R> {
    pub fn new(
        commands: Commands,
        catalog: &impl ScreenCatalog<Route = R>,
        current: &R,
        theme: Theme,
    ) -> Self {
        let mut menu = CommandMenu::new(commands);
        let input = TextInput::default();
        let (picker, table) = menu.refresh(&input, catalog, current, theme);
        Self {
            title: "Commands".into(),
            menu,
            input,
            picker,
            table,
            error: None,
            settings: CommandSettings::default(),
        }
    }
    /// Refresh available actions without resetting the input or an unchanged result selection.
    pub fn update_commands(
        &mut self,
        commands: Commands,
        catalog: &impl ScreenCatalog<Route = R>,
        current: &R,
        theme: Theme,
    ) {
        if self.menu.catalog == commands {
            return;
        }
        let selected = self
            .selected()
            .and_then(|i| self.menu.choices.get(i))
            .cloned();
        self.menu.catalog = commands;
        self.refresh(catalog, current, theme);
        if let Some(index) = self
            .menu
            .choices
            .iter()
            .position(|choice| match (&selected, choice) {
                (Some(CommandChoice::Action(a)), CommandChoice::Action(b)) => a == b,
                (Some(CommandChoice::Destination(a)), CommandChoice::Destination(b)) => {
                    a.input == b.input && a.route == b.route
                }
                _ => false,
            })
        {
            self.picker.rows.select(&index);
        }
    }
    pub fn with_title(mut self, title: impl Into<String>) -> Self {
        self.title = title.into();
        self
    }
    pub fn set_error(&mut self, error: impl Into<String>) {
        self.error = Some(error.into());
    }
    pub fn selected(&self) -> Option<usize> {
        self.picker.rows.current().copied()
    }
    pub fn focus_at(&mut self, position: Position) -> Option<usize> {
        let id = self.picker.rows.row_at(position).copied()?;
        self.picker.rows.select(&id);
        Some(id)
    }
    pub fn scroll(&mut self, amount: i32) -> bool {
        self.picker.rows.scroll(amount)
    }
    fn refresh(&mut self, catalog: &impl ScreenCatalog<Route = R>, current: &R, theme: Theme) {
        (self.picker, self.table) = self.menu.refresh(&self.input, catalog, current, theme);
        self.error = None;
    }
    pub fn paste(
        &mut self,
        text: &str,
        catalog: &impl ScreenCatalog<Route = R>,
        current: &R,
        theme: Theme,
    ) {
        self.input.insert(text);
        self.refresh(catalog, current, theme);
    }
    pub fn key(
        &mut self,
        key: KeyEvent,
        catalog: &impl ScreenCatalog<Route = R>,
        current: &R,
        theme: Theme,
    ) -> CommandResult<R> {
        if key.kind == KeyEventKind::Release {
            return CommandResult::None;
        }
        let choice = self
            .picker
            .rows
            .current()
            .and_then(|i| self.menu.choices.get(*i))
            .cloned();
        match key.code {
            KeyCode::Esc => return CommandResult::Close,
            KeyCode::Char('j') if key.modifiers == KeyModifiers::CONTROL => {
                self.picker.rows.move_cursor(Motion::Down(1));
            }
            KeyCode::Char('k') if key.modifiers == KeyModifiers::CONTROL => {
                self.picker.rows.move_cursor(Motion::Up(1));
            }
            KeyCode::Down => self.picker.rows.move_cursor(Motion::Down(1)),
            KeyCode::Up => self.picker.rows.move_cursor(Motion::Up(1)),
            KeyCode::Tab | KeyCode::Enter => match choice {
                Some(CommandChoice::Action(Action::Custom("goto"))) => {
                    self.input.set("goto ");
                    self.refresh(catalog, current, theme);
                }
                Some(CommandChoice::Action(a)) if key.code == KeyCode::Enter => {
                    return match self.menu.action_arguments(self.input.value(), a) {
                        Some(arguments) => CommandResult::Invocation(a, arguments),
                        None => CommandResult::Action(a),
                    };
                }
                Some(CommandChoice::Destination(d)) => {
                    if key.code == KeyCode::Enter
                        && let Some(route) = d.route
                    {
                        return CommandResult::Destination(route);
                    }
                    self.input.set(format!("goto {}", d.input));
                    self.refresh(catalog, current, theme);
                }
                None if key.code == KeyCode::Enter => {
                    if let Some(input) = arguments(self.input.value(), "goto") {
                        match catalog.resolve(input, current) {
                            Ok(route) => return CommandResult::Destination(route),
                            Err(e) => self.error = Some(e),
                        }
                    } else {
                        self.error = Some("No matching command".into());
                    }
                }
                _ => {}
            },
            _ => {
                let previous = self.input.value().to_owned();
                self.input.edit(key);
                if self.input.value() != previous {
                    self.refresh(catalog, current, theme);
                }
            }
        }
        CommandResult::None
    }
    pub fn render(&mut self, frame: &mut Frame, area: Rect, theme: Theme) {
        let content = Pane::new(&self.title)
            .focused(true)
            .render(frame, area, theme);
        self.render_content(
            frame,
            crate::widget::View {
                area: content,
                outer: area,
                focused: true,
                bordered: true,
                theme,
            },
            self.settings.input,
        );
    }
    pub fn render_content(
        &mut self,
        frame: &mut Frame,
        view: crate::widget::View,
        input: InputPresentation,
    ) {
        let theme = view.theme;
        let border_input = input == InputPresentation::BottomBorder && view.bordered;
        let reserve_input = input == InputPresentation::Reserved
            || (input == InputPresentation::BottomBorder && !view.bordered);
        let areas = Layout::vertical([
            Constraint::Min(0),
            Constraint::Length(if self.error.is_some() { 2 } else { 0 }),
            Constraint::Length(u16::from(reserve_input)),
        ])
        .split(view.area);
        let row = self
            .table
            .render(frame, areas[0], &mut self.picker.rows, view.focused, theme);
        if view.bordered {
            crate::pane::row_marker(frame, view.outer, row, theme);
        }
        if let Some(error) = &self.error {
            frame.render_widget(
                Paragraph::new(theme.line(error, Role::Negative)).wrap(Wrap { trim: false }),
                areas[1],
            );
        }
        let line = InputLine {
            title: "Command",
            prefix: ": ",
            presentation: if border_input {
                InputPresentation::BottomBorder
            } else {
                input
            },
            active: view.focused,
        };
        if border_input {
            line.render_on_border(frame, view.outer, &self.input, theme);
        } else {
            line.render(
                frame,
                if reserve_input { areas[2] } else { view.area },
                &self.input,
                theme,
            );
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct CommandSettings {
    pub input: InputPresentation,
}
impl Default for CommandSettings {
    fn default() -> Self {
        Self {
            input: InputPresentation::Reserved,
        }
    }
}
impl CommandSettings {
    pub fn registration() -> crate::layout::WidgetSettings {
        crate::layout::WidgetSettings::new(
            crate::layout::Options::object([("input", "reserved".into())]),
            |values| {
                values.only(&["input"])?;
                Ok(Self {
                    input: crate::input_area::input_presentation(values.get("input")?)?,
                })
            },
        )
    }
}
impl<R: Route> CommandDialog<R> {
    pub fn spec(name: impl Into<String>, id: crate::focus::PaneId) -> crate::layout::PaneSpec {
        crate::layout::PaneSpec {
            name: name.into().into(),
            id,
            kind: crate::focus::Kind::List,
            minimum: ratatui::layout::Size::new(16, 4),
            widget: CommandSettings::registration(),
            defaults: crate::layout::PanePatch {
                title: Some("Commands".to_owned().into()),
                ..Default::default()
            },
        }
    }
    pub fn draw(
        &mut self,
        frame: &mut Frame,
        settings: &crate::layout::PaneSettings,
        presentation: crate::pane::Presentation,
    ) -> Result<(), crate::layout::Error> {
        self.settings = *settings.widget.get::<CommandSettings>().ok_or_else(|| {
            settings
                .widget
                .values
                .error("Command pane settings have a different Rust type")
        })?;
        presentation
            .pane(settings)
            .with_widget(crate::widget::Draw(
                |frame: &mut Frame, mut view: crate::widget::View| {
                    view.focused = presentation.active;
                    self.render_content(frame, view, self.settings.input);
                },
            ))
            .draw(frame, presentation.area, presentation.theme);
        Ok(())
    }
    pub fn context(&self, pane: crate::focus::PaneId) -> crate::focus::Context {
        crate::focus::Context {
            pane,
            kind: crate::focus::Kind::Input,
            mode: crate::focus::Mode::Command,
        }
    }
    pub fn view<'a, C: ScreenCatalog<Route = R>>(
        &'a mut self,
        catalog: &'a C,
        current: &'a R,
        theme: Theme,
    ) -> CommandView<'a, C> {
        CommandView {
            dialog: self,
            catalog,
            current,
            theme,
        }
    }
}

/// Borrows host destination logic for an event; the pane never owns application models.
pub struct CommandView<'a, C: ScreenCatalog> {
    dialog: &'a mut CommandDialog<C::Route>,
    catalog: &'a C,
    current: &'a C::Route,
    theme: Theme,
}
impl<C: ScreenCatalog> crate::Widget for CommandView<'_, C> {
    fn context(&self, pane: crate::focus::PaneId) -> Option<crate::focus::Context> {
        Some(self.dialog.context(pane))
    }
    type Settings = CommandSettings;
    type Message = CommandResult<C::Route>;
    fn configure(&mut self, settings: &CommandSettings) {
        self.dialog.settings = *settings;
    }
    fn render(&mut self, frame: &mut Frame, view: crate::widget::View) {
        self.dialog
            .render_content(frame, view, self.dialog.settings.input);
    }
    fn bindings(&self, pane: crate::focus::PaneId) -> Vec<crate::keys::Binding> {
        use crate::keys::{Binding, BindingGroup, CommandScope, Key};
        [
            (Key::ctrl('j'), Action::Down, "Next command"),
            (Key::ctrl('k'), Action::Up, "Previous command"),
            (Key::code(KeyCode::Down), Action::Down, "Next command"),
            (Key::code(KeyCode::Up), Action::Up, "Previous command"),
            (
                Key::code(KeyCode::Tab),
                Action::Custom("completeCommand"),
                "Complete command",
            ),
            (
                Key::code(KeyCode::Enter),
                Action::Accept,
                "Run command / open destination",
            ),
            (Key::code(KeyCode::Esc), Action::Escape, "Close commands"),
        ]
        .into_iter()
        .map(|(key, action, label)| {
            Binding::new(vec![key], action, label)
                .pane(pane)
                .modes(&[crate::focus::Mode::Command])
                .group(BindingGroup::Search)
                .command_scope(CommandScope::Pane)
        })
        .collect()
    }
    fn event(
        &mut self,
        event: crate::widget::Event,
        _: std::time::Instant,
    ) -> crate::widget::Outcome<Self::Message> {
        use crate::widget::{Event, Outcome};
        let result = match event {
            Event::Key(key) => self.dialog.key(key, self.catalog, self.current, self.theme),
            Event::Paste(text) => {
                self.dialog
                    .paste(&text, self.catalog, self.current, self.theme);
                CommandResult::None
            }
            Event::Action(Action::Custom("completeCommand"), _) => self.dialog.key(
                KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE),
                self.catalog,
                self.current,
                self.theme,
            ),
            Event::Action(Action::Escape, _) => CommandResult::Close,
            Event::Action(Action::Accept, _) => self.dialog.key(
                KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE),
                self.catalog,
                self.current,
                self.theme,
            ),
            Event::Action(action, count) => {
                let Some(motion) = crate::widget::motion(
                    action,
                    count,
                    self.dialog.picker.rows.scroll_metrics().visible,
                ) else {
                    return Outcome::Ignored;
                };
                self.dialog.picker.rows.move_cursor(motion);
                CommandResult::None
            }
            Event::Mouse(mouse) => {
                if let Some(delta) = crate::scroll::wheel_delta(mouse) {
                    self.dialog.scroll(delta);
                } else if mouse.kind
                    == crossterm::event::MouseEventKind::Down(crossterm::event::MouseButton::Left)
                {
                    self.dialog.focus_at(Position::new(mouse.column, mouse.row));
                } else {
                    return Outcome::Ignored;
                }
                CommandResult::None
            }
        };
        if matches!(result, CommandResult::None) {
            Outcome::Handled
        } else {
            Outcome::Message(result)
        }
    }
}
