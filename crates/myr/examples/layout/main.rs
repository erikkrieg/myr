use myr::table::TableSettings;
mod model;
mod mouse;
mod options;
#[cfg(feature = "layout-config")]
mod reload;
use model::*;
use myr::{
    Widget,
    choice::{ChoiceDialog, ChoiceResult},
    commands::{Command, Commands},
    crossterm::event::{Event, KeyCode, KeyModifiers},
    focus::{Direction, Mode, PaneId},
    help::{Help, HelpPane},
    input::TextInput,
    input_area::{InputLine, InputRegions},
    interaction::{CommandDialog, CommandResult, FilterSession, history_choices},
    keys::{Action, Binding, Dispatch, Key, Keymap, KeymapOptions, Keys},
    layout::*,
    logs::{self, LogView},
    navigation::HistoryEntryId,
    pane::{self, Pane, Placement},
    ratatui::{
        Frame,
        layout::{Constraint, Layout as FrameLayout, Rect},
        widgets::{Paragraph, Wrap},
    },
    screen::Router,
    selection::{Motion, Rows},
    terminal::{self, Application},
    theme::{Role, Theme},
};
use std::{io, time::Instant};
const CONFIG_ERRORS: PaneId = PaneId("config-errors");
enum Overlay {
    Help(HelpPane),
    Diagnostics(Box<LogView>),
    Commands(Box<CommandDialog<PageRoute>>),
    Choices(Box<ChoiceDialog<usize>>, Option<Vec<HistoryEntryId>>),
}
struct App {
    config: Configuration,
    #[cfg(feature = "layout-config")]
    reload: Option<reload::LiveConfig>,
    config_error: Option<Error>,
    editor_error: Option<Error>,
    error_area: Rect,
    router: Router<PageRoute, Page>,
    theme: Theme,
    keys: Keys,
    keymap: Keymap,
    overlay: Option<Overlay>,
    filter: Option<FilterSession<Rows<usize>>>,
    quit: bool,
    overlay_area: Rect,
    filter_area: Rect,
}
impl App {
    fn new(config: Configuration) -> Result<Self, String> {
        let theme = Theme::new(std::env::var_os("NO_COLOR").is_none());
        let mut bindings = Keymap::standard();
        bindings.retain(|b| {
            !matches!(
                b.action,
                Action::Toggle | Action::Visual | Action::Sort | Action::Insert
            )
        });
        bindings.extend(logs::bindings(CONFIG_ERRORS));
        bindings.push(Binding::new(
            vec![Key::char('q')],
            Action::Custom("quit"),
            "Quit example",
        ));
        let initial = config
            .start_screen()
            .or_else(|| config.screen("Overview"))
            .or_else(|| config.screens().next())
            .ok_or("Configuration needs at least one screen")?
            .name()
            .to_owned();
        Ok(Self {
            router: Router::new(PageRoute(initial), &Catalog(&config, theme))?,
            config,
            #[cfg(feature = "layout-config")]
            reload: None,
            config_error: None,
            editor_error: None,
            error_area: Rect::default(),
            theme,
            keys: Keys::default(),
            keymap: Keymap::with_options(
                bindings,
                KeymapOptions {
                    counted_motions: false,
                },
            )
            .unwrap(),
            overlay: None,
            filter: None,
            quit: false,
            overlay_area: Rect::default(),
            filter_area: Rect::default(),
        })
    }
    fn commands(&self) -> Commands {
        let mut commands = vec![
            Command::new("goto", "Open a configured screen", Action::Custom("goto")),
            Command::new("history", "Restore a visit", Action::Custom("history")).aliases(&["h"]),
            Command::new("quit", "Quit example", Action::Custom("quit")).aliases(&["q"]),
        ];
        #[cfg(feature = "layout-config")]
        if self.reload.is_some() {
            commands.extend(edit_commands());
            commands.push(Command::new(
                "reloadConfig",
                "Reload user configuration",
                Action::Custom("reloadConfig"),
            ));
        }
        if self.config_error.is_some() || self.editor_error.is_some() {
            commands.push(Command::new(
                "configErrors",
                "Inspect configuration errors",
                Action::Custom("configErrors"),
            ));
        }
        Commands::new(commands).unwrap()
    }
    fn help_content(&self) -> Help {
        let page = &self.router.current().state;
        let filter_enabled = page
            .layout
            .pane(TABLE)
            .unwrap()
            .widget
            .get::<TableSettings>()
            .unwrap()
            .filter_enabled
            .value;
        let bindings: Vec<_> = self
            .keymap
            .active(page.focus.context())
            .filter(|b| b.action != Action::Filter || filter_enabled)
            .collect();
        use myr::keys::CommandScope;
        let groups = [
            ("Focused pane", CommandScope::Pane),
            ("Screen", CommandScope::Screen),
            ("Application", CommandScope::Application),
        ]
        .map(|(title, scope)| {
            (
                title,
                bindings
                    .iter()
                    .copied()
                    .filter(|b| b.command_scope == scope)
                    .collect(),
            )
        });
        let help = Help::new(&groups);
        #[cfg(feature = "layout-config")]
        if self.reload.is_some() {
            return edit_help(help, "Focused pane", "Screen", "Application");
        }
        help
    }
    fn diagnostics(&self) -> Vec<logs::LogEntry> {
        [
            (
                "editor",
                "Edit user configuration",
                self.editor_error.as_ref(),
            ),
            (
                "config",
                "Reload user configuration",
                self.config_error.as_ref(),
            ),
        ]
        .into_iter()
        .filter_map(|(id, operation, error)| {
            error.map(|error| logs::LogEntry {
                id: id.into(),
                operation: operation.into(),
                context: error.source.to_string(),
                message: error.message.clone(),
                details: error
                    .related
                    .iter()
                    .map(|source| format!("Related: {source}"))
                    .collect(),
                ..Default::default()
            })
        })
        .collect()
    }

    fn action(&mut self, a: Action) {
        let commands = self.commands();
        let catalog = Catalog(&self.config, self.theme);
        let page = &mut self.router.current_mut().state;
        match a {
            Action::Custom("quit") => self.quit = true,
            Action::PaneMode => {
                page.focus.set_mode(Mode::Pane);
            }
            Action::NormalMode | Action::Escape => {
                page.focus.set_mode(Mode::Normal);
            }
            Action::FocusNext => page.focus.cycle(false),
            Action::FocusPrevious => page.focus.cycle(true),
            Action::FocusLeft => page.focus.move_to(Direction::Left),
            Action::FocusRight => page.focus.move_to(Direction::Right),
            Action::FocusUp => page.focus.move_to(Direction::Up),
            Action::FocusDown => page.focus.move_to(Direction::Down),
            Action::Up => page.picker.rows.move_cursor(Motion::Up(1)),
            Action::Down => page.picker.rows.move_cursor(Motion::Down(1)),
            Action::First => page.picker.rows.move_cursor(Motion::First),
            Action::Last => page.picker.rows.move_cursor(Motion::Last),
            Action::HalfUp => page.picker.rows.move_cursor(Motion::Up(
                page.picker.rows.scroll_metrics().visible.max(2) / 2,
            )),
            Action::HalfDown => page.picker.rows.move_cursor(Motion::Down(
                page.picker.rows.scroll_metrics().visible.max(2) / 2,
            )),
            Action::Commands => {
                self.overlay = Some(Overlay::Commands(Box::new(CommandDialog::new(
                    commands,
                    &catalog,
                    self.router.current().route(),
                    self.theme,
                ))))
            }
            Action::Custom("history") => {
                let choices = history_choices(&self.router, &catalog, self.theme, |r| r.0.clone());
                self.overlay = Some(Overlay::Choices(
                    Box::new(ChoiceDialog::new(
                        PaneId("history"),
                        "History",
                        choices.picker,
                        choices.table,
                    )),
                    Some(choices.entries),
                ));
            }
            #[cfg(feature = "layout-config")]
            Action::Custom("reloadConfig") => {
                if let Some(reload) = &self.reload {
                    reload.watcher.request_reload();
                }
            }
            #[cfg(feature = "layout-config")]
            Action::Custom(
                command @ ("editConfig"
                | "editAppConfig"
                | "editPaneConfig"
                | "editScreenConfig"
                | "editScreenPaneConfig"
                | "discardConfig"),
            ) => self.edit_config(command),
            Action::Custom("configErrors") => {
                self.overlay = Some(Overlay::Diagnostics(Box::new(LogView::new(
                    self.diagnostics(),
                ))));
            }
            Action::Help => {
                self.overlay = Some(Overlay::Help(HelpPane::new(self.help_content())));
            }
            Action::Filter if page.focus.is_focused(TABLE) => {
                if self
                    .router
                    .current()
                    .state
                    .layout
                    .pane(TABLE)
                    .unwrap()
                    .widget
                    .get::<TableSettings>()
                    .unwrap()
                    .filter_enabled
                    .value
                {
                    let page = &mut self.router.current_mut().state;
                    self.filter = Some(FilterSession::new(
                        page.picker.query.value(),
                        page.picker.rows.clone(),
                    ));
                    page.focus.set_mode(Mode::Filter);
                }
            }
            _ => {}
        }
    }
}
impl Application for App {
    fn draw(&mut self, frame: &mut Frame) {
        self.overlay_area = Rect::default();
        self.filter_area = Rect::default();
        self.error_area = Rect::default();
        let area = frame.area();
        let regions = FrameLayout::vertical([
            Constraint::Length(1),
            Constraint::Min(0),
            Constraint::Length(
                if self.config_error.is_some() || self.editor_error.is_some() {
                    5.min(area.height / 3)
                } else {
                    0
                },
            ),
            Constraint::Length(1),
        ])
        .split(area);
        let screen = &self.router.current().state.layout;
        let removed = self
            .config
            .screen(&self.router.current().route().0)
            .is_none();
        frame.render_widget(
            Paragraph::new(self.theme.line(
                format!(
                    "{} / {}{}",
                    self.config.app().custom.get::<options::Preferences>().unwrap().banner,
                    screen.title().value,
                    if removed {
                        " (removed from config)"
                    } else {
                        ""
                    }
                ),
                Role::Strong,
            )),
            regions[0],
        );
        let table_settings = screen.pane(TABLE).unwrap();
        let placement = table_settings
            .widget
            .get::<TableSettings>()
            .unwrap()
            .filter_placement();
        let mut inputs = InputRegions::new(placement, regions[1]);
        let page = &mut self.router.current_mut().state;
        let screen = &page.layout;
        match screen
            .layout()
            .arrange(area.as_size(), inputs.screen_content(), &mut page.focus)
        {
            Err(error) => frame.render_widget(
                Paragraph::new(self.theme.line(error.to_string(), Role::Warning))
                    .wrap(Wrap { trim: false }),
                regions[1],
            ),
            Ok(targets) => {
                for target in targets {
                    let settings = screen.pane(target.id).unwrap();
                    let focused = self.overlay.is_none() && page.focus.is_focused(target.id);
                    let mut pane = Pane::new(&settings.title.value).focused(focused);
                    if !settings.border.value {
                        pane = pane.borderless();
                    }
                    if target.id == TABLE {
                        let mut spans = vec![];
                        if settings
                            .widget
                            .get::<TableSettings>()
                            .unwrap()
                            .filter_enabled
                            .value
                            || !page.picker.query.value().is_empty()
                        {
                            if settings
                                .widget
                                .get::<TableSettings>()
                                .unwrap()
                                .filter_enabled
                                .value
                            {
                                spans.push(self.theme.span("/", Role::Keybind));
                            }
                            spans.extend([
                                self.theme.span(" Filter: ", Role::Muted),
                                self.theme.span(
                                    if page.picker.query.value().is_empty() {
                                        "—"
                                    } else {
                                        page.picker.query.value()
                                    },
                                    Role::Text,
                                ),
                            ]);
                        }
                        if let Some(label) = page.table.sort_label(None) {
                            spans.push(self.theme.span(format!("  Sort: {label}"), Role::Muted));
                        }
                        pane = pane.controls(spans.into());
                    }
                    let inner = pane.render(frame, target.area, self.theme);
                    match target.id {
                    TABLE => {
                        let inner = if settings.border.value {inputs.bordered_pane_content(&[TABLE],target.area,inner)} else {inputs.pane_content(&[TABLE],inner)};
                        let row = page.table.render(frame,inner,&mut page.picker.rows,focused,self.theme);
                        if settings.border.value { pane::row_marker(frame,target.area,row,self.theme); }

                    }
                    HEADER => frame.render_widget(Paragraph::new(self.theme.line(format!("Fixed header · {} samples", page.picker.rows.ids().len()), Role::Strong)), inner),
                    NOTES => frame.render_widget(Paragraph::new("Application-provided content\n\nLayout chooses this pane's rectangle. Its data and view state remain in application code.").wrap(Wrap {trim:false}),inner),
                    SUMMARY => frame.render_widget(Paragraph::new(format!("{} visible samples\n\n{} columns × {} rows",page.picker.rows.ids().len(),area.width,area.height)).wrap(Wrap {trim:false}),inner),
                    _ => {}
                }
                }
            }
        }
        if let Some(filter) = &self.filter {
            self.filter_area = InputLine {
                title: "Filter",
                prefix: "/",
                presentation: placement.presentation,
                active: true,
            }
            .render(
                frame,
                inputs.bounds(placement.scope, TABLE),
                &filter.input,
                self.theme,
            );
        }
        #[cfg(not(feature = "layout-config"))]
        let has_recovery = false;
        #[cfg(feature = "layout-config")]
        let has_recovery = self
            .reload
            .as_ref()
            .filter(|r| !r.editor.active())
            .and_then(|r| r.editor.recovery_path())
            .is_some();
        let footer = if has_recovery {
            myr::ratatui::text::Line::from(vec![
                self.theme
                    .span("Draft retained · reopen its edit command or ", Role::Muted),
                self.theme.span(":discardConfig", Role::Keybind),
            ])
        } else {
            self.theme
                .line(page.focus.context().mode.label(), Role::Muted)
        };
        frame.render_widget(Paragraph::new(footer), regions[3]);
        if self.config_error.is_some() || self.editor_error.is_some() {
            self.error_area = regions[2];
            let inner = Pane::new("Configuration error")
                .title_right(self.theme.line("Last valid layout retained", Role::Muted))
                .render(frame, regions[2], self.theme);
            let error = self
                .editor_error
                .as_ref()
                .or(self.config_error.as_ref())
                .unwrap();
            LogView::new(vec![logs::LogEntry {
                message: error.message.clone(),
                details: vec![error.source.to_string()],
                ..Default::default()
            }])
            .render(frame, inner, self.theme);
        }
        if let Some(overlay) = &mut self.overlay {
            let bounds = pane::clear_overlay(
                frame,
                area,
                Placement::Center {
                    width: area.width * 4 / 5,
                    height: area.height * 4 / 5,
                },
            );
            self.overlay_area = bounds;
            match overlay {
                Overlay::Help(help) => {
                    Pane::new("Contextual help")
                        .focused(true)
                        .controls(help.controls(self.theme).unwrap_or_default())
                        .with_widget(help)
                        .draw(frame, bounds, self.theme);
                }
                Overlay::Diagnostics(view) => {
                    let inner = Pane::new("Configuration errors")
                        .focused(true)
                        .controls(view.controls(self.theme))
                        .render(frame, bounds, self.theme);
                    view.render(frame, inner, self.theme);
                    if let Some(input) = view.filter_input() {
                        InputLine {
                            title: "Filter",
                            prefix: "/",
                            presentation: myr::input_area::InputPresentation::BottomBorder,
                            active: true,
                        }
                        .render_on_border(frame, bounds, input, self.theme);
                    }
                }
                Overlay::Commands(d) => d.render(frame, bounds, self.theme),
                Overlay::Choices(d, _) => d.render(frame, bounds, self.theme),
            }
        }
    }
    fn tick(&mut self, _now: Instant) -> bool {
        #[cfg(feature = "layout-config")]
        {
            self.tick_reload()
        }
        #[cfg(not(feature = "layout-config"))]
        {
            false
        }
    }
    #[cfg(feature = "layout-config")]
    fn take_editor_request(&mut self) -> Option<myr::editor::Request> {
        self.reload
            .as_mut()?
            .editor
            .take_command()
            .map(myr::editor::Request::from_environment)
    }
    #[cfg(feature = "layout-config")]
    fn editor_finished(&mut self, result: io::Result<std::process::ExitStatus>) {
        self.config_editor_finished(result);
    }
    fn editor_notice(&mut self, message: &str) {
        self.editor_error = Some(Error::new(&Source::rust("external editor"), message));
    }
    fn capture_mouse(&self) -> bool {
        true
    }
    fn event(&mut self, event: Event) -> bool {
        if let Event::Mouse(mouse) = event {
            return self.mouse(mouse);
        }
        if let Event::Paste(text) = &event {
            match &mut self.overlay {
                Some(Overlay::Help(help)) => {
                    help.event(myr::widget::Event::Paste(text.clone()), Instant::now());
                }
                Some(Overlay::Diagnostics(view)) => view.paste(text),
                Some(Overlay::Commands(dialog)) => dialog.paste(
                    text,
                    &Catalog(&self.config, self.theme),
                    self.router.current().route(),
                    self.theme,
                ),
                Some(Overlay::Choices(dialog, _)) => dialog.paste(text),
                None => {
                    if let Some(filter) = &mut self.filter {
                        filter.input.insert(text);
                        let page = &mut self.router.current_mut().state;
                        page.picker.query = filter.input.clone();
                        page.picker.refresh();
                        page.table.sort(&mut page.picker.rows, None).unwrap();
                    }
                }
            }
            return true;
        }
        let Event::Key(key) = event else {
            return matches!(event, Event::Resize(..));
        };
        if key.code == KeyCode::Char('c') && key.modifiers == KeyModifiers::CONTROL {
            self.quit = true;
            return true;
        }
        if let Some(Overlay::Help(help)) = &mut self.overlay {
            use myr::{
                focus::{Context, Kind},
                widget::{Event as WidgetEvent, Outcome},
            };
            let now = Instant::now();
            let event = if help.mode() == Mode::Filter {
                WidgetEvent::Key(key)
            } else {
                let keymap = Keymap::new(help.bindings(PaneId("help"))).unwrap();
                let context = Context {
                    pane: PaneId("help"),
                    kind: Kind::List,
                    mode: help.mode(),
                };
                match self.keys.feed(&keymap, context, key, now) {
                    Dispatch::Action(action, count) => {
                        WidgetEvent::Action(action, count.unwrap_or(1))
                    }
                    _ => return true,
                }
            };
            if help.event(event, now) == Outcome::Message(Action::Escape) {
                self.overlay = None;
                self.keys.reset();
            }
            return true;
        }
        if let Some(Overlay::Commands(dialog)) = &mut self.overlay {
            match dialog.key(
                key,
                &Catalog(&self.config, self.theme),
                self.router.current().route(),
                self.theme,
            ) {
                CommandResult::Close => self.overlay = None,
                CommandResult::Action(a) => {
                    self.overlay = None;
                    self.action(a);
                }
                CommandResult::Destination(route) => {
                    match self.router.goto(route, &Catalog(&self.config, self.theme)) {
                        Ok(_) => self.overlay = None,
                        Err(e) => dialog.set_error(e),
                    }
                }
                _ => {}
            }
            return true;
        }
        let context = match &self.overlay {
            Some(Overlay::Diagnostics(view)) => myr::focus::Context {
                pane: CONFIG_ERRORS,
                kind: myr::focus::Kind::Preview,
                mode: view.mode(),
            },
            Some(Overlay::Choices(d, _)) => d.context(),
            _ => self.router.current().state.focus.context(),
        };
        let dispatch = self.keys.feed(&self.keymap, context, key, Instant::now());
        if let Some(Overlay::Diagnostics(view)) = &mut self.overlay {
            match dispatch {
                Dispatch::Action(Action::Escape | Action::Parent, _)
                    if view.mode() == Mode::Normal =>
                {
                    self.overlay = None
                }
                Dispatch::Action(a, _) => {
                    view.action(a);
                }
                Dispatch::Text(key) => view.text(key),
                _ => {}
            }
        } else if let Some(Overlay::Choices(dialog, visits)) = &mut self.overlay {
            let result = match dispatch {
                Dispatch::Action(a, _) => dialog.action(a),
                Dispatch::Text(k) => {
                    dialog.text(k);
                    ChoiceResult::None
                }
                _ => ChoiceResult::None,
            };
            match result {
                ChoiceResult::Close => self.overlay = None,
                ChoiceResult::Accept(id) => {
                    if let Some(visits) = visits {
                        self.router.jump(visits[id]);
                    }
                    self.overlay = None;
                }
                _ => {}
            }
        } else if let Some(filter) = &mut self.filter {
            let page = &mut self.router.current_mut().state;
            match dispatch {
                Dispatch::Text(k) => {
                    filter.input.edit(k);
                    page.picker.query = filter.input.clone();
                    page.picker.refresh();
                    page.table.sort(&mut page.picker.rows, None).unwrap();
                }
                Dispatch::Action(Action::Accept, _) => {
                    self.filter = None;
                    page.focus.set_mode(Mode::Normal);
                }
                Dispatch::Action(Action::Escape, _) => {
                    let (query, rows) = self.filter.take().unwrap().cancel();
                    page.picker.query = TextInput::new(query);
                    page.picker.rows = rows;
                    page.focus.set_mode(Mode::Normal);
                }
                _ => {}
            }
        } else if let Dispatch::Action(a, _) = dispatch {
            self.action(a);
        }
        true
    }
    fn finished(&self) -> bool {
        self.quit
    }
}
fn main() -> io::Result<()> {
    let options = options::Options::parse(std::env::args().skip(1))?;
    if options.help {
        println!("{}", options::Options::help());
        return Ok(());
    }
    if options.check {
        return options.check_file();
    }
    terminal::run(&mut options.app()?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use myr::ratatui::{Terminal, backend::TestBackend};
    #[cfg(feature = "layout-config")]
    #[test]
    fn configuration_help_filters_scrolls_and_closes_without_changing_pane_focus() {
        use myr::crossterm::event::KeyEvent;
        let directory = tempfile::tempdir().unwrap();
        let options = options::Options::parse([
            "--no-watch".into(),
            "--user-config".into(),
            directory.path().join("ui.myr").display().to_string(),
        ])
        .unwrap();
        let mut app = options.app().unwrap();
        let focus = app.router.current().state.focus.context().pane;
        let text = app
            .help_content()
            .lines(app.theme, 140)
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join("\n");
        let (pane, rest) = text.split_once("\nScreen\n").unwrap();
        let (screen, application) = rest.split_once("\nApplication\n").unwrap();
        assert!(pane.contains(":editScreenPaneConfig") && pane.contains(":editPaneConfig"));
        assert!(screen.contains(":editScreenConfig"));
        assert!(application.contains(":editConfig") && application.contains(":editAppConfig"));
        app.action(Action::Help);
        for width in [80, 120] {
            let mut terminal = Terminal::new(TestBackend::new(width, 34)).unwrap();
            terminal.draw(|frame| app.draw(frame)).unwrap();
        }
        let key =
            |app: &mut App, code| app.event(Event::Key(KeyEvent::new(code, KeyModifiers::NONE)));
        key(&mut app, KeyCode::Char('j'));
        let Some(Overlay::Help(help)) = &app.overlay else {
            panic!("missing help")
        };
        assert!(help.offset() > 0);
        key(&mut app, KeyCode::Char('/'));
        app.event(Event::Paste("editScreenPaneConfig".into()));
        key(&mut app, KeyCode::Enter);
        let Some(Overlay::Help(help)) = &app.overlay else {
            panic!("missing help")
        };
        assert_eq!(help.query(), "editScreenPaneConfig");
        assert!(
            help.lines(app.theme, 140)
                .iter()
                .any(|line| line.to_string().contains(":editScreenPaneConfig"))
        );
        key(&mut app, KeyCode::Esc);
        assert!(app.overlay.is_none());
        assert_eq!(app.router.current().state.focus.context().pane, focus);
    }
    #[test]
    fn rust_layout_renders_resizes_and_retains_independent_visits() {
        let (panes, screens) = definitions();
        let mut app = App::new(
            ApplicationDefinition::new(panes, screens)
                .with_app_settings(options::app_settings())
                .resolve(&Overrides::default())
                .unwrap(),
        )
        .unwrap();
        for width in [120, 80] {
            let mut terminal = Terminal::new(TestBackend::new(width, 34)).unwrap();
            terminal.draw(|f| app.draw(f)).unwrap();
            let buffer = terminal.backend().buffer();
            let text = buffer
                .content
                .iter()
                .map(|c| c.symbol())
                .collect::<String>();
            assert!(text.contains("Sample 001"));
            assert!(text.contains("summary"));
            assert_eq!(text.contains("Application-provided content"), width >= 100);
        }
        app.router.current_mut().state.picker.rows.select(&12);
        app.router
            .goto(
                PageRoute("Table only".into()),
                &Catalog(&app.config, app.theme),
            )
            .unwrap();
        assert_eq!(app.router.current().state.picker.rows.current(), Some(&99));
        app.router.current_mut().state.picker.rows.select(&25);
        assert!(app.router.back());
        assert_eq!(app.router.current().state.picker.rows.current(), Some(&12));
    }
}
