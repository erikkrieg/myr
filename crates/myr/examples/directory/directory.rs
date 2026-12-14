mod people;

use myr::{
    actions::ActionCatalog,
    crossterm::event::Event,
    focus::{Focus, Kind, Mode, PaneId},
    help::HelpPane,
    interaction::{
        CommandDialog, InputDispatcher, InputResult, UtilityIntent, UtilityMessage, UtilityPanes,
    },
    keys::{Action, Binding, DefaultBindings, Key, Keymap},
    layout::{
        self, ConfigRuntime, ConfigView, Configuration, PaneCatalog, PaneSpec, ResolvedScreen,
        WatchOptions,
    },
    pane::PaneHost,
    ratatui::{
        Frame,
        layout::{Constraint, Layout, Size},
        widgets::Paragraph,
    },
    terminal::{self, Application},
    theme::{Role, Theme},
    widget::{Draw, Event as Input, View, WidgetRef},
};
use people::Directory;
use std::{error::Error, path::PathBuf, time::Instant};

const PEOPLE: PaneId = PaneId("people");
const DETAILS: PaneId = PaneId("details");
const HELP: PaneId = PaneId("help");
const COMMANDS: PaneId = PaneId("commands");

fn definition() -> Result<layout::ApplicationDefinition, layout::Error> {
    let pane = |id: PaneId, kind| PaneSpec {
        name: id.0.to_owned().into(),
        id,
        kind,
        minimum: Size::new(26, 9),
        widget: Default::default(),
        defaults: Default::default(),
    };
    let catalog = PaneCatalog::new(vec![
        pane(PEOPLE, Kind::Rows),
        pane(DETAILS, Kind::Input),
        HelpPane::spec(HELP.0, HELP),
        CommandDialog::<()>::spec(COMMANDS.0, COMMANDS),
    ])?;
    layout::parse("app.myr", include_str!("app.myr"))?.application(&catalog)
}

enum Message {
    OpenDetails,
    Form(Action),
    Utility(UtilityMessage),
}

struct Views {
    directory: Directory,
    utilities: UtilityPanes,
}

impl Views {
    fn widget(&mut self, id: PaneId) -> WidgetRef<'_, Message> {
        match id {
            PEOPLE => WidgetRef::new(&mut self.directory.table, |_| Message::OpenDetails),
            DETAILS => match self.directory.current_note() {
                Some(note) => WidgetRef::new(note, Message::Form),
                None => WidgetRef::new(
                    Draw(|frame: &mut Frame, view: View| {
                        frame.render_widget(Paragraph::new("No matching person"), view.area);
                    }),
                    |never| match never {},
                ),
            },
            _ => WidgetRef::new(self.utilities.widget(id).unwrap(), Message::Utility),
        }
    }
}

struct App {
    views: Views,
    config: ConfigRuntime,
    screen: ResolvedScreen,
    host: PaneHost,
    focus: Focus,
    input: InputDispatcher,
    size: Size,
    error: Option<String>,
    quit: bool,
}

impl App {
    fn new(path: Option<PathBuf>) -> Result<Self, Box<dyn Error>> {
        let watch = WatchOptions {
            allow_initial_missing: true,
            ..Default::default()
        };
        let color = std::env::var_os("NO_COLOR").is_none();
        let config = ConfigRuntime::load(definition()?, path, Some(watch), color)?;
        let screen = config
            .configuration()
            .screen("home")
            .ok_or("Missing home screen")?
            .clone();
        let targets = screen.layout().panes();
        let first = targets.first().ok_or("Empty screen")?.id;
        let focus = Focus::new(targets, first)?;
        let mut bindings =
            Keymap::defaults([DefaultBindings::Common, DefaultBindings::PaneNavigation]);
        bindings.push(Binding::new(
            vec![Key::char('q')],
            Action::Custom("quit"),
            "Quit",
        ));
        Ok(Self {
            views: Views {
                directory: Directory::new()?,
                utilities: UtilityPanes::new(HELP, COMMANDS, first, config.session().theme())?,
            },
            config,
            screen,
            host: PaneHost::default(),
            focus,
            input: InputDispatcher::new(Keymap::new(bindings)?),
            size: Size::default(),
            error: None,
            quit: false,
        })
    }

    fn open(&mut self, id: PaneId) {
        self.host
            .open(id, self.screen.layout(), self.size, &mut self.focus);
    }

    fn utility(&mut self, id: PaneId) -> Result<(), String> {
        let active = self
            .config
            .session_mut()
            .input(&mut self.input, &mut self.host, &mut self.focus)
            .active(|pane| self.views.widget(pane))?;
        let actions = self
            .config
            .session()
            .actions(active.actions(&ActionCatalog::default()));
        self.views.utilities.refresh(
            active.context.pane,
            &actions,
            ["Pane", "Screen", "Directory"],
            self.theme(),
        )?;
        self.open(id);
        Ok(())
    }

    fn dispatch(&mut self, event: Input) -> Result<(), String> {
        let mut input =
            self.config
                .session_mut()
                .input(&mut self.input, &mut self.host, &mut self.focus);
        match input.event(event, Instant::now(), |id| self.views.widget(id))? {
            InputResult::Message(Message::OpenDetails) => self.open(DETAILS),
            InputResult::Message(Message::Form(action))
                if matches!(
                    action,
                    Action::Custom("submit") | Action::Save | Action::SaveClose
                ) =>
            {
                let note = self.views.directory.current_note().unwrap();
                note.form.mark_saved();
                self.quit = action == Action::SaveClose;
            }
            InputResult::Message(Message::Utility(message)) => {
                let intent = input.complete_utility(
                    &mut self.views.utilities,
                    message,
                    self.screen.layout(),
                    self.size,
                )?;
                if let Some(UtilityIntent::Action(action)) = intent {
                    self.dispatch(Input::Action(action, 1))?;
                }
            }
            InputResult::Action(action, count) => {
                self.action(action, count);
            }
            _ => {}
        }
        Ok(())
    }

    fn publish(&mut self, candidate: Configuration) -> Result<(), String> {
        let screen = candidate.screen("home").ok_or("Missing home screen")?;
        self.focus.replace_targets(screen.layout().panes())?;
        self.input.reset();
        self.screen = screen.clone();
        self.config.publish(candidate);
        Ok(())
    }
}

impl Application for App {
    fn configuration(&mut self) -> Option<ConfigView<'_>> {
        Some(ConfigView {
            session: self.config.session_mut(),
            screen: &self.screen,
            host: &mut self.host,
            focus: &mut self.focus,
            terminal: self.size,
            input: &mut self.input,
        })
    }

    fn theme(&self) -> Theme {
        self.config.session().theme()
    }

    fn draw(&mut self, frame: &mut Frame) {
        let theme = self.theme();
        self.size = frame.area().as_size();
        let [area, status] =
            Layout::vertical([Constraint::Min(0), Constraint::Length(1)]).areas(frame.area());
        let panes = self
            .host
            .prepare(&self.screen, self.size, area, &mut self.focus);
        if let Some(error) = panes.error() {
            frame.render_widget(Paragraph::new(format!("Resize: {error}")), area);
        }
        let context = self
            .config
            .session_mut()
            .input(&mut self.input, &mut self.host, &mut self.focus)
            .context(|id| self.views.widget(id));
        let line = match &self.error {
            Some(error) => theme.line(error, Role::Negative),
            None => theme.line(self.input.mode_label(context), Role::Muted),
        };
        frame.render_widget(Paragraph::new(line), status);
        panes.draw(frame, theme, context.mode != Mode::Pane, |frame, pane| {
            let settings = self.screen.pane(pane.id).unwrap();
            if let Some(result) = pane.draw_builtin(
                frame,
                settings,
                self.config.session_mut(),
                Some(&mut self.views.utilities),
            ) {
                result.expect("Registered utility settings");
            } else {
                pane.presentation
                    .pane(settings)
                    .with_widget(self.views.widget(pane.id))
                    .draw(frame, pane.presentation.area, theme);
            }
        });
    }

    fn event(&mut self, event: Event) -> bool {
        let input = match event {
            Event::Key(key) => Input::Key(key),
            Event::Paste(text) => Input::Paste(text),
            _ => return matches!(event, Event::Resize(..)),
        };
        if let Err(error) = self.dispatch(input) {
            self.error = Some(error);
        }
        true
    }

    fn action(&mut self, action: Action, _: usize) -> bool {
        match action {
            Action::Commands | Action::Help => {
                let id = if action == Action::Commands {
                    COMMANDS
                } else {
                    HELP
                };
                if let Err(error) = self.utility(id) {
                    self.error = Some(error);
                }
            }
            Action::Custom("quit") => self.quit = true,
            _ => return self.config.session_mut().action(action),
        }
        true
    }

    fn tick(&mut self, _: Instant) -> bool {
        let ready = self.host.floating().is_none() && !self.views.directory.table.is_editing();
        let Some(update) = self.config.poll(ready) else {
            return false;
        };
        self.error = update
            .map_err(|e| format!("{}:{}: {}", e.source.line, e.source.column, e.message))
            .and_then(|candidate| self.publish(candidate))
            .err()
            .map(|e| format!("Config error: {e}"));
        true
    }

    fn finished(&self) -> bool {
        self.quit
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    let path = std::env::args_os().nth(1).map(PathBuf::from);
    terminal::run(&mut App::new(path)?)?;
    Ok(())
}
