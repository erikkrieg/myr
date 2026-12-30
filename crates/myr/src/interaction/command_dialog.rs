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

/// What the host should do after the dialog processes input.
pub enum CommandResult<R> {
    /// Keep the dialog open. No host action is needed.
    None,
    /// Close the dialog after cancellation. The input has been cleared.
    Close,
    /// Dispatch the accepted action without arguments.
    Action(Action),
    /// An action and its nonblank argument text for the host to validate.
    Invocation(Action, String),
    /// Navigate to the resolved route. The host still owns screen loading.
    Destination(R),
}
/// An optional single-pane command composition; catalogs still own destinations and validation.
pub struct CommandDialog<R = ()> {
    title: String,
    menu: CommandMenu<R>,
    input: TextInput,
    picker: Picker<usize>,
    table: Table<usize>,
    error: Option<String>,
    exact_name_actions: Vec<Action>,
    settings: CommandSettings,
    theme: Theme,
    area: Rect,
    prompt_area: Rect,
}
impl<R: Clone + PartialEq> CommandDialog<R> {
    fn create(
        commands: Commands,
        destinations: Option<&dyn Destinations<R>>,
        theme: Theme,
    ) -> Self {
        let mut menu = CommandMenu::new(commands);
        let input = TextInput::default();
        let (picker, table) = menu.refresh_with(&input, destinations, theme);
        Self {
            title: "Commands".into(),
            menu,
            input,
            picker,
            table,
            error: None,
            exact_name_actions: Vec::new(),
            settings: CommandSettings::default(),
            theme,
            area: Rect::default(),
            prompt_area: Rect::default(),
        }
    }
    /// Refresh available actions without resetting the input or an unchanged result selection.
    fn update_with(
        &mut self,
        commands: Commands,
        destinations: Option<&dyn Destinations<R>>,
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
        self.refresh(destinations, theme);
        if let Some(index) = self.picker.rows.ids().iter().copied().find(|&id| {
            match (&selected, &self.menu.choices[id]) {
                (Some(CommandChoice::Action(a)), CommandChoice::Action(b)) => a == b,
                (Some(CommandChoice::Destination(a)), CommandChoice::Destination(b)) => {
                    a.input == b.input && a.route == b.route
                }
                _ => false,
            }
        }) {
            self.picker.rows.select(&index);
        }
    }
    /// Sets the title used by `render`. The default is `Commands`.
    pub fn with_title(mut self, title: impl Into<String>) -> Self {
        self.title = title.into();
        self
    }
    /// Require an exact name or alias in the command field before Enter can run
    /// any of these actions. Tab still completes a search result. Declared arguments
    /// are allowed. Replaces the previous list, which starts empty. This can only
    /// add to the protections declared by [`crate::commands::Command::require_exact_name`].
    ///
    /// This only guards palette search. Hosts still own confirmation for actions
    /// dispatched by shortcuts, help or other controls.
    pub fn set_exact_name_actions(&mut self, actions: &[Action]) {
        self.exact_name_actions = actions.to_vec();
    }
    /// Displays host feedback while keeping the current input and selection.
    /// Refreshing the results clears the message.
    pub fn set_error(&mut self, error: impl Into<String>) {
        self.error = Some(error.into());
    }
    /// Clear the query, error and selection while retaining commands and presentation.
    /// The empty query lists commands, so routed palettes need no destination provider here.
    pub fn reset_input(&mut self) {
        self.input = TextInput::default();
        self.refresh(None, self.theme);
    }
    /// Returns the selected command or destination ID, or `None` for an empty list.
    /// The ID indexes the current choices and can change when results refresh.
    pub fn selected(&self) -> Option<usize> {
        self.picker.rows.current().copied()
    }
    /// Selects the result at a terminal cell in the last render and returns its ID.
    /// Returns `None` outside the result rows, leaving the selection unchanged.
    pub fn focus_at(&mut self, position: Position) -> Option<usize> {
        if self.prompt_area.contains(position) {
            return None;
        }
        let id = self.picker.rows.row_at(position).copied()?;
        self.picker.rows.select(&id);
        Some(id)
    }
    /// Scrolls by rows, down for positive amounts and up for negative amounts.
    /// Keeps the selection in view and returns whether the viewport moved.
    pub fn scroll(&mut self, amount: i32) -> bool {
        self.picker.rows.scroll(amount)
    }
    fn refresh(&mut self, destinations: Option<&dyn Destinations<R>>, theme: Theme) {
        (self.picker, self.table) = self.menu.refresh_with(&self.input, destinations, theme);
        self.error = None;
    }
    fn paste_with(&mut self, text: &str, destinations: Option<&dyn Destinations<R>>, theme: Theme) {
        self.input.insert(text);
        self.refresh(destinations, theme);
    }
    fn key_with(
        &mut self,
        key: KeyEvent,
        destinations: Option<&dyn Destinations<R>>,
        theme: Theme,
    ) -> CommandResult<R> {
        if key.kind == KeyEventKind::Release {
            return CommandResult::None;
        }
        let selected = self.selected();
        let choice = selected.and_then(|i| self.menu.choices.get(i)).cloned();
        match key.code {
            KeyCode::Esc => {
                self.reset_input();
                return CommandResult::Close;
            }
            KeyCode::Char('j') if key.modifiers == KeyModifiers::CONTROL => {
                self.picker.rows.move_cursor(Motion::Down(1));
            }
            KeyCode::Char('k') if key.modifiers == KeyModifiers::CONTROL => {
                self.picker.rows.move_cursor(Motion::Up(1));
            }
            KeyCode::Down => self.picker.rows.move_cursor(Motion::Down(1)),
            KeyCode::Up => self.picker.rows.move_cursor(Motion::Up(1)),
            KeyCode::Tab | KeyCode::Enter => match choice {
                Some(CommandChoice::Action(Action::Custom("goto"))) if destinations.is_some() => {
                    self.input.set(format!("{} ", self.menu.destination_name()));
                    self.refresh(destinations, theme);
                }
                Some(CommandChoice::Action(a)) => {
                    let Some(command) = selected.and_then(|i| self.menu.catalog.entries().get(i))
                    else {
                        return CommandResult::None;
                    };
                    if key.code == KeyCode::Tab {
                        self.input.set(command.name);
                        self.refresh(destinations, theme);
                        return CommandResult::None;
                    }
                    if (command.requires_exact_name || self.exact_name_actions.contains(&a))
                        && !command.matches_exactly(self.input.value())
                    {
                        self.set_error("Type the command name or press Tab to complete it");
                        return CommandResult::None;
                    }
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
                    self.input
                        .set(format!("{} {}", self.menu.destination_name(), d.input));
                    self.refresh(destinations, theme);
                }
                None if key.code == KeyCode::Enter => {
                    if let Some(destinations) = destinations
                        && let Some(input) = self.menu.destination_arguments(self.input.value())
                    {
                        match destinations.resolve(input) {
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
                    self.refresh(destinations, theme);
                }
            }
        }
        CommandResult::None
    }
    /// Draws a focused pane with its own title and border in `area`.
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
    /// Draws results, feedback, and input inside a host-provided pane using its focus.
    /// `BottomBorder` reserves a row when the pane has no border.
    pub fn render_content(
        &mut self,
        frame: &mut Frame,
        view: crate::widget::View,
        input: InputPresentation,
    ) {
        self.theme = view.theme;
        self.area = view.outer;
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
        self.prompt_area = if border_input {
            line.render_on_border(frame, view.outer, &self.input, theme)
        } else {
            line.render(
                frame,
                if reserve_input { areas[2] } else { view.area },
                &self.input,
                theme,
            )
        };
    }
}

/// Layout settings for the command prompt within a pane.
#[derive(Clone, Copy, Debug)]
pub struct CommandSettings {
    /// Prompt placement. The default `InputPresentation::Reserved` uses a separate row.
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
    /// Defines the `input` setting for a pane catalog. It defaults to `reserved`
    /// and also accepts `bottomBorder`, `bottomOverlay`, or `floating`.
    pub fn registration() -> crate::layout::WidgetSettings {
        let settings = crate::layout::WidgetSettings::new(
            crate::layout::Options::object([("input", "reserved".into())]),
            |values| {
                values.only(&["input"])?;
                Ok(Self {
                    input: crate::input_area::input_presentation(values.get("input")?)?,
                })
            },
        );
        #[cfg(feature = "layout-config")]
        let settings = settings.with_catalog_settings([crate::input_area::input_descriptor()]);
        settings
    }
}
impl<R: Clone + PartialEq> CommandDialog<R> {
    /// Returns a list pane specification for layout name `name` and runtime ID `id`.
    /// The default title is `Commands`. The minimum size is 16 columns by 4 rows.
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
    /// Draws the configured pane using the host's area, theme, and active state.
    /// Returns a layout error if the widget settings have the wrong type.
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
    /// Returns the `Kind::Input` context for routing keys to `pane` in `Mode::Command`.
    pub fn context(&self, pane: crate::focus::PaneId) -> crate::focus::Context {
        crate::focus::Context {
            pane,
            kind: crate::focus::Kind::Input,
            mode: crate::focus::Mode::Command,
        }
    }
}
impl<R: Route> CommandDialog<R> {
    /// Creates a dialog with an empty query and takes ownership of `commands`.
    /// The screen catalog and current route are borrowed only for this call.
    pub fn new(
        commands: Commands,
        catalog: &impl ScreenCatalog<Route = R>,
        current: &R,
        theme: Theme,
    ) -> Self {
        Self::create(commands, Some(&RouteDestinations(catalog, current)), theme)
    }
    /// Updates the commands, keeping the query and reselecting the same action or
    /// destination when possible. If `commands` is unchanged, changing `current`
    /// alone leaves the results intact.
    pub fn update_commands(
        &mut self,
        commands: Commands,
        catalog: &impl ScreenCatalog<Route = R>,
        current: &R,
        theme: Theme,
    ) {
        self.update_with(commands, Some(&RouteDestinations(catalog, current)), theme);
    }
    /// Inserts text at the cursor, discards control characters, and refreshes
    /// completions relative to `current`.
    pub fn paste(
        &mut self,
        text: &str,
        catalog: &impl ScreenCatalog<Route = R>,
        current: &R,
        theme: Theme,
    ) {
        self.paste_with(text, Some(&RouteDestinations(catalog, current)), theme);
    }
    /// Handles one key and returns the next step for the host. `Tab` completes,
    /// `Enter` accepts or requests more input, and `Esc` resets input and returns
    /// `CommandResult::Close`. A failed destination lookup displays an error.
    pub fn key(
        &mut self,
        key: KeyEvent,
        catalog: &impl ScreenCatalog<Route = R>,
        current: &R,
        theme: Theme,
    ) -> CommandResult<R> {
        self.key_with(key, Some(&RouteDestinations(catalog, current)), theme)
    }
    /// Borrows the dialog, catalog, and current route as a widget that emits
    /// `CommandResult` messages. The dialog retains its state between views.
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
        self.dialog.command_bindings(pane)
    }
    fn event(
        &mut self,
        event: crate::widget::Event,
        _: std::time::Instant,
    ) -> crate::widget::Outcome<Self::Message> {
        self.dialog.event_with(
            event,
            Some(&RouteDestinations(self.catalog, self.current)),
            self.theme,
        )
    }
}

impl CommandDialog<()> {
    /// A command palette without screen routes or destination completion.
    pub fn from_commands(commands: Commands, theme: Theme) -> Self {
        Self::create(commands, None, theme)
    }
    /// Updates the available actions, keeping the query and reselecting the same
    /// action if it still matches. Unchanged commands leave the dialog intact.
    pub fn update_actions(&mut self, commands: Commands, theme: Theme) {
        self.update_with(commands, None, theme);
    }
}
impl crate::Widget for CommandDialog<()> {
    type Settings = CommandSettings;
    type Message = CommandResult<()>;
    fn context(&self, pane: crate::focus::PaneId) -> Option<crate::focus::Context> {
        Some(CommandDialog::context(self, pane))
    }
    fn configure(&mut self, settings: &CommandSettings) {
        self.settings = *settings;
    }
    fn render(&mut self, frame: &mut Frame, view: crate::widget::View) {
        self.render_content(frame, view, self.settings.input);
    }
    fn bindings(&self, pane: crate::focus::PaneId) -> Vec<crate::keys::Binding> {
        self.command_bindings(pane)
    }
    fn event(
        &mut self,
        event: crate::widget::Event,
        _: std::time::Instant,
    ) -> crate::widget::Outcome<Self::Message> {
        self.event_with(event, None, self.theme)
    }
}
impl<R: Clone + PartialEq> CommandDialog<R> {
    fn command_bindings(&self, pane: crate::focus::PaneId) -> Vec<crate::keys::Binding> {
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
                "Accept selection",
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
    fn event_with(
        &mut self,
        event: crate::widget::Event,
        destinations: Option<&dyn Destinations<R>>,
        theme: Theme,
    ) -> crate::widget::Outcome<CommandResult<R>> {
        use crate::widget::{Event, Outcome};
        let result = match event {
            Event::PointerCancelled(_) => return Outcome::Ignored,
            Event::Key(key) => self.key_with(key, destinations, theme),
            Event::Paste(text) => {
                self.paste_with(&text, destinations, theme);
                CommandResult::None
            }
            Event::Action(Action::Custom("completeCommand"), _) => self.key_with(
                KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE),
                destinations,
                theme,
            ),
            Event::Action(Action::Escape, _) => self.key_with(
                KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE),
                destinations,
                theme,
            ),
            Event::Action(Action::Accept, _) => self.key_with(
                KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE),
                destinations,
                theme,
            ),
            Event::Action(action, count) => {
                let Some(motion) =
                    crate::widget::motion(action, count, self.picker.rows.scroll_metrics().visible)
                else {
                    return Outcome::Ignored;
                };
                self.picker.rows.move_cursor(motion);
                CommandResult::None
            }
            Event::Mouse(mouse) => {
                if !self.area.contains(Position::new(mouse.column, mouse.row)) {
                    return Outcome::Ignored;
                }
                if let Some(delta) = crate::scroll::wheel_delta(mouse) {
                    self.scroll(delta);
                } else if mouse.kind
                    == crossterm::event::MouseEventKind::Down(crossterm::event::MouseButton::Left)
                {
                    self.focus_at(Position::new(mouse.column, mouse.row));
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

#[cfg(test)]
mod tests {
    use super::*;

    fn key(dialog: &mut CommandDialog, code: KeyCode) -> CommandResult<()> {
        dialog.key_with(KeyEvent::new(code, KeyModifiers::NONE), None, dialog.theme)
    }

    #[test]
    fn refresh_restores_the_visible_command_when_a_hidden_command_shares_its_action() {
        let theme = Theme::new(false);
        let next = Command::new("guideNext", "Next topic", Action::Forward);
        let help = Command::new("guideHelp", "Show topics", Action::Help);
        let commands = Commands::new(vec![next.clone(), help.clone()]).unwrap();
        let mut dialog = CommandDialog::from_commands(commands, theme);
        dialog.paste_with("guide", None, theme);
        key(&mut dialog, KeyCode::Down);
        assert_eq!(dialog.selected(), Some(1));

        dialog.update_actions(
            Commands::new(vec![
                Command::new("help", "Show help", Action::Help),
                next,
                help,
            ])
            .unwrap(),
            theme,
        );
        assert_eq!(dialog.picker.rows.ids(), &[1, 2]);
        assert_eq!(dialog.selected(), Some(2));
        assert!(matches!(
            key(&mut dialog, KeyCode::Enter),
            CommandResult::Action(Action::Help)
        ));
    }

    #[test]
    fn prompt_overlays_block_only_the_result_cells_they_cover() {
        use crate::input_area::OverlayStyle;
        use ratatui::{Terminal, backend::TestBackend};

        let theme = Theme::new(false);
        let commands = ["one", "two", "three", "four", "five"]
            .into_iter()
            .map(|name| Command::new(name, "", Action::Custom(name)))
            .collect();
        let mut dialog = CommandDialog::from_commands(Commands::new(commands).unwrap(), theme);
        let mut terminal = Terminal::new(TestBackend::new(100, 7)).unwrap();
        let mut draw = |dialog: &mut CommandDialog, style| {
            dialog.settings.input = InputPresentation::Overlay(style);
            terminal
                .draw(|frame| dialog.render(frame, frame.area(), theme))
                .unwrap();
        };

        draw(&mut dialog, OverlayStyle::Bottom);
        assert_eq!(dialog.focus_at(Position::new(50, 4)), Some(3));
        assert_eq!(dialog.focus_at(Position::new(50, 5)), None);
        assert_eq!(dialog.selected(), Some(3));

        draw(&mut dialog, OverlayStyle::Floating);
        assert_eq!(dialog.focus_at(Position::new(50, 5)), Some(4));
        for y in 2..=4 {
            assert_eq!(dialog.focus_at(Position::new(50, y)), None);
        }
        assert_eq!(dialog.selected(), Some(4));
        assert_eq!(dialog.focus_at(Position::new(3, 3)), Some(2));
    }

    #[test]
    fn exact_name_protects_actions_without_hiding_search_results() {
        let theme = Theme::new(false);
        let quit = Action::Custom("forceQuit");
        let commands = || {
            Commands::new(vec![
                Command::new("forceQuit", "Discard unsaved work", quit).aliases(&["q!"]),
                Command::new("help", "Show reference", Action::Help),
            ])
            .unwrap()
        };
        let mut dialog = CommandDialog::from_commands(commands(), theme);
        dialog.paste_with("unsaved", None, theme);
        assert!(matches!(key(&mut dialog, KeyCode::Enter), CommandResult::Action(a) if a == quit));

        dialog.set_exact_name_actions(&[quit]);
        for query in ["", "unsaved", "forceQ", "forcequit", "q"] {
            dialog.reset_input();
            dialog.paste_with(query, None, theme);
            assert_eq!(dialog.selected(), Some(0), "{query}");
            assert!(matches!(
                key(&mut dialog, KeyCode::Enter),
                CommandResult::None
            ));
            assert!(dialog.error.as_deref().unwrap().contains("Tab"));
            assert_eq!(dialog.input.value(), query);
            assert!(matches!(
                key(&mut dialog, KeyCode::Tab),
                CommandResult::None
            ));
            assert_eq!(dialog.input.value(), "forceQuit");
            assert!(dialog.error.is_none());
            assert!(
                matches!(key(&mut dialog, KeyCode::Enter), CommandResult::Action(a) if a == quit)
            );
        }
        for query in ["q!", "forceQuit", "  q!  "] {
            dialog.reset_input();
            dialog.paste_with(query, None, theme);
            assert!(
                matches!(key(&mut dialog, KeyCode::Enter), CommandResult::Action(a) if a == quit)
            );
        }
        dialog.reset_input();
        dialog.paste_with("reference", None, theme);
        assert!(matches!(
            key(&mut dialog, KeyCode::Enter),
            CommandResult::Action(Action::Help)
        ));
    }

    #[test]
    fn force_quit_needs_an_exact_name_even_after_the_palette_is_rebuilt() {
        use crate::actions::ActionCatalog;
        let theme = Theme::new(false);
        let mut actions = ActionCatalog::new(vec![Command::quit().into()]);
        let mut dialog = CommandDialog::from_commands(actions.commands().unwrap(), theme);
        actions.define(Command::force_quit().into());
        dialog.update_actions(actions.commands().unwrap(), theme);
        dialog.set_exact_name_actions(&[]);
        for query in ["force", "unsaved", "forcequit"] {
            dialog.reset_input();
            dialog.paste_with(query, None, theme);
            assert!(matches!(
                key(&mut dialog, KeyCode::Enter),
                CommandResult::None
            ));
            assert!(dialog.error.is_some());
            key(&mut dialog, KeyCode::Tab);
            assert_eq!(dialog.input.value(), "forceQuit");
            assert!(matches!(
                key(&mut dialog, KeyCode::Enter),
                CommandResult::Action(Action::FORCE_QUIT)
            ));
        }
        for (query, expected) in [
            ("q", Action::QUIT),
            ("q!", Action::FORCE_QUIT),
            ("forceQuit", Action::FORCE_QUIT),
        ] {
            dialog.reset_input();
            dialog.paste_with(query, None, theme);
            assert!(
                matches!(key(&mut dialog, KeyCode::Enter), CommandResult::Action(a) if a == expected)
            );
        }
    }

    #[test]
    fn exact_name_policy_survives_catalog_changes_and_allows_declared_arguments() {
        let theme = Theme::new(false);
        let remove = Action::Custom("remove");
        let mut dialog = CommandDialog::from_commands(Commands::new(vec![]).unwrap(), theme);
        dialog.update_actions(
            Commands::new(vec![
                Command::new("remove", "Delete entry", remove)
                    .aliases(&["drop"])
                    .with_arguments()
                    .require_exact_name(),
            ])
            .unwrap(),
            theme,
        );
        dialog.paste_with("delete", None, theme);
        assert!(matches!(
            key(&mut dialog, KeyCode::Enter),
            CommandResult::None
        ));
        dialog.reset_input();
        dialog.paste_with("drop the entry", None, theme);
        assert!(
            matches!(key(&mut dialog, KeyCode::Enter), CommandResult::Invocation(a, args)
            if a == remove && args == "the entry")
        );
    }
}
