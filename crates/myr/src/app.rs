use crate::{
    actions::ActionCatalog,
    focus::{Mode, PaneId},
    form,
    keys::Action,
    layout::{
        self, ApplicationDefinition, ConfigArgs, PaneControls, PaneSpec, PaneWidgets,
        ResolvedScreen, ScreenSession, ScreenSetup,
    },
    render::Frame,
    terminal::{self, AppSession, Application, ConfiguredApplication},
    widget::{PaneWidget, WidgetRef},
};
use std::{error::Error, path::PathBuf};

type Handler<S, M> = dyn FnMut(&mut S, M) -> Result<Option<Action>, String>;
type Setup = fn(&ResolvedScreen, bool) -> Result<ScreenSetup, String>;
type Selector<S, M> = dyn Fn(&mut S) -> WidgetRef<'_, M>;

#[cfg(test)]
mod tests;

struct Registration<S, M> {
    spec: PaneSpec,
    select: Box<Selector<S, M>>,
}

/// A configured screen with application-owned state and standard controls.
///
/// Register a [widget](Self::widget) once for input, drawing, settings and
/// discovery. The first widget fills the screen. Additional widgets share
/// the row until you supply a [layout](Self::layout). Myr supplies Help,
/// Commands, pane navigation, configuration reload and resize handling.
///
/// `S` is the app's data and widgets. `M` is the message they send after
/// releasing their borrow. Use [`Self::with_messages`] and [`Self::map_widget`] to map widget
/// messages into one app enum, or [`Self::pane`] to select a view of the current record.
/// For multiple visits or custom frame timing, implement
/// [`ConfiguredApplication`] directly with those same widgets.
///
/// ```no_run
/// use myr::{App, logs::LogPane};
///
/// let events = LogPane::new(Vec::new());
/// App::new("events", events)
///     .widget("events", |events| events)
///     .run()?;
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[must_use]
pub struct App<S, M = Action> {
    name: &'static str,
    state: S,
    panes: Vec<Registration<S, M>>,
    layout: Option<&'static str>,
    setup: Setup,
    action: fn(&mut S, Action, usize) -> bool,
    command: fn(&mut S, Action, String) -> Result<(), String>,
    handler: Box<Handler<S, M>>,
    save: fn(&mut S) -> Result<(), String>,
    status: Option<fn(&S) -> String>,
}

impl<S: 'static, M: 'static> App<S, M> {
    /// Build an app with a custom widget message type. Handle each message
    /// after the widget releases its borrow. Return a follow-up action, `None`
    /// to stay, or an error for the footer.
    pub fn with_messages(
        name: &'static str,
        state: S,
        handler: impl FnMut(&mut S, M) -> Result<Option<Action>, String> + 'static,
    ) -> Self {
        Self {
            name,
            state,
            panes: Vec::new(),
            layout: None,
            setup: |_, path| ScreenSetup::standard(ActionCatalog::configured(path)),
            action: |_, _, _| false,
            command: |_, _, _| Err("Unexpected command arguments".into()),
            handler: Box::new(handler),
            save: |_| Err("This app has no save handler".into()),
            status: None,
        }
    }

    /// Register a retained widget under its layout name, using its default
    /// pane settings. Always return the same widget for this registration.
    pub fn widget<W>(self, name: &'static str, select: fn(&mut S) -> &mut W) -> Self
    where
        W: PaneWidget<Message = M> + 'static,
        W::Settings: 'static,
    {
        self.map_widget(name, select, std::convert::identity)
    }

    /// Register a retained widget and turn each of its messages into an app message.
    pub fn map_widget<W>(
        mut self,
        name: &'static str,
        select: fn(&mut S) -> &mut W,
        map: fn(W::Message) -> M,
    ) -> Self
    where
        W: PaneWidget + 'static,
        W::Settings: 'static,
    {
        let widget = select(&mut self.state);
        widget.prepare_pane();
        let spec = widget.pane_spec(PaneId(name));
        self.pane(spec, move |state| WidgetRef::retained(select(state), map))
    }

    /// Pair explicit pane metadata and a selector. As with [`PaneWidgets::select`],
    /// selectors must be safe to repeat for Help, input and drawing.
    pub fn pane(
        mut self,
        spec: PaneSpec,
        select: impl Fn(&mut S) -> WidgetRef<'_, M> + 'static,
    ) -> Self {
        self.panes.push(Registration {
            spec,
            select: Box::new(select),
        });
        self
    }

    /// Supply embedded `.myr` defaults. A file with only app or pane settings
    /// keeps the generated row. An explicit screen can replace that row.
    /// Help and Commands float unless placed in a grid or a floating list is set.
    pub fn layout(mut self, source: &'static str) -> Self {
        self.layout = Some(source);
        self
    }

    /// Choose custom actions, shortcuts or initial focus on startup and reload.
    pub fn setup(
        mut self,
        setup: fn(&ResolvedScreen, bool) -> Result<ScreenSetup, String>,
    ) -> Self {
        self.setup = setup;
        self
    }

    /// Handle other actions registered in [`Self::setup`]. Return false for Myr to
    /// handle a standard action. The last argument is the repeat count.
    pub fn on_action(mut self, handle: fn(&mut S, Action, usize) -> bool) -> Self {
        self.action = handle;
        self
    }

    /// Handle a command declared with [`crate::commands::Command::with_arguments`].
    pub fn on_command(mut self, handle: fn(&mut S, Action, String) -> Result<(), String>) -> Self {
        self.command = handle;
        self
    }

    /// Use one handler for the submit button, `:w` and `:wq`. The handler
    /// owns validation and saving. Only a successful `:wq` closes the app.
    pub fn on_save(mut self, save: fn(&mut S) -> Result<(), String>) -> Self {
        self.save = save;
        self
    }

    /// Show live application state beside the mode and contextual hints.
    pub fn status(mut self, status: fn(&S) -> String) -> Self {
        self.status = Some(status);
        self
    }

    /// The same embedded defaults used by startup, catalog export and checks.
    pub fn definition(&self) -> Result<ApplicationDefinition, layout::Error> {
        let home = ApplicationDefinition::home(self.panes.iter().map(|pane| pane.spec.clone()))?;
        let Some(source) = self.layout else {
            return Ok(home);
        };
        let mut definition = layout::parse("app.myr", source)?.application(&home.panes)?;
        if definition.screens.is_empty() {
            definition.screens = home.screens;
        }
        for screen in &mut definition.screens {
            if screen.settings.floating.is_none() {
                let utilities = [ApplicationDefinition::HELP, ApplicationDefinition::COMMANDS];
                let grids = std::iter::once(&screen.layout.default)
                    .chain(screen.layout.variants.iter().map(|(_, grid)| grid));
                let fixed = grids.flat_map(|grid| grid.value.cells.iter().flatten());
                let floats = utilities
                    .into_iter()
                    .filter(|id| !fixed.clone().any(|cell| cell.value == id.0))
                    .map(|id| id.0.to_owned().into())
                    .collect::<Vec<_>>();
                screen.settings.floating = Some(floats.into());
            }
        }
        Ok(definition)
    }

    fn screen_setup(
        &self,
    ) -> impl Fn(&ResolvedScreen, bool) -> Result<ScreenSetup, String> + use<S, M> {
        let setup = self.setup;
        move |screen, path| {
            let mut controls = setup(screen, path)?;
            if controls.initial_focus.is_none() {
                controls.initial_focus = screen
                    .layout()
                    .panes()
                    .into_iter()
                    .find(|target| {
                        target.focusable
                            && !layout::ConfigSession::owns_pane(target.id)
                            && !matches!(
                                target.id,
                                ApplicationDefinition::HELP | ApplicationDefinition::COMMANDS
                            )
                    })
                    .map(|target| target.id);
                if controls.initial_focus.is_none() {
                    return Err("The screen needs a focusable content pane".into());
                }
            }
            Ok(controls)
        }
    }

    /// Build for an existing event loop or an in-memory test. Pass `None`
    /// to skip user configuration. Call [`Application::initialize`] before drawing.
    /// Use `as_ref` or `as_mut` to inspect or update your state between events.
    pub fn build(
        self,
        path: Option<PathBuf>,
    ) -> Result<impl ConfiguredApplication<Message = M> + AsRef<S> + AsMut<S>, layout::Error> {
        let (ui, screens) = AppSession::start(
            self.definition()?,
            path,
            ApplicationDefinition::HELP,
            ApplicationDefinition::COMMANDS,
            self.screen_setup(),
        )?;
        Ok(Running {
            ui,
            screens,
            app: self,
            message_error: None,
        })
    }

    /// Handle the standard configuration flags and run the terminal application.
    /// `--check-config PATH` and `--export-catalog PATH` exit before terminal startup.
    pub fn run(self) -> Result<(), Box<dyn Error>> {
        let mut args = std::env::args_os().skip(1).peekable();
        if ConfigArgs::screen_tools(
            &mut args,
            self.name,
            || self.definition(),
            self.screen_setup(),
        )? {
            return Ok(());
        }
        let mut config = ConfigArgs::new(self.name);
        while let Some(arg) = args.next() {
            if arg == "--help" || arg == "-h" {
                let name = self.name;
                println!(
                    "{name} [--config PATH | --no-config]\n\n{}\n\nPress ? for help or q to quit.",
                    ConfigArgs::tools_help(name)
                );
                return Ok(());
            }
            if !config.consume(&arg, &mut args)? {
                return Err(format!("Unknown option: {}", arg.to_string_lossy()).into());
            }
        }
        terminal::run(&mut self.build(config.path)?)?;
        Ok(())
    }
}

impl<S: 'static> App<S, Action> {
    /// Start with standard action routing. `name` is the application directory
    /// under the user's configuration root. Use [`Self::on_save`] to save a form.
    pub fn new(name: &'static str, state: S) -> Self {
        Self::with_messages(name, state, |_, action| Ok(Some(action)))
    }
}

impl<S, M: 'static> PaneWidgets for App<S, M> {
    type Message = M;

    fn select(&mut self, id: PaneId) -> WidgetRef<'_, M> {
        let pane = self
            .panes
            .iter()
            .find(|p| p.spec.id == id)
            .expect("the layout was bound to these registrations");
        (pane.select)(&mut self.state)
    }
}

struct Running<S, M> {
    ui: AppSession,
    screens: ScreenSession,
    app: App<S, M>,
    message_error: Option<String>,
}

impl<S, M> AsRef<S> for Running<S, M> {
    fn as_ref(&self) -> &S {
        &self.app.state
    }
}

impl<S, M> AsMut<S> for Running<S, M> {
    fn as_mut(&mut self) -> &mut S {
        &mut self.app.state
    }
}

impl<S, M: 'static> ConfiguredApplication for Running<S, M> {
    type Message = M;

    fn session(&self) -> &AppSession {
        &self.ui
    }

    fn state(&mut self) -> (&mut AppSession, &mut ScreenSession<impl Sized>) {
        (&mut self.ui, &mut self.screens)
    }

    fn controls(&mut self) -> PaneControls<'_, impl PaneWidgets<Message = M>> {
        self.ui
            .screen_controls(&mut self.screens, self.app.name, &mut self.app)
    }

    fn on_config_error(&mut self, error: layout::Error) {
        self.set_error(Some(format!(
            "Config error: {}:{}: {}",
            error.source.line, error.source.column, error.message
        )));
    }

    fn on_action(&mut self, action: Action, count: usize) -> bool {
        if matches!(action, Action::Save | Action::SaveClose | form::SUBMIT) {
            self.message_error = (self.app.save)(&mut self.app.state).err();
            if self.message_error.is_none() && action == Action::SaveClose {
                self.ui.finish();
            }
            return true;
        }
        (self.app.action)(&mut self.app.state, action, count)
    }

    fn on_command(&mut self, action: Action, argument: String) {
        self.message_error = (self.app.command)(&mut self.app.state, action, argument).err();
    }

    fn render(&mut self, frame: &mut Frame) {
        self.draw_screen(frame, &[], |app, context, actions, width| {
            let mode = app.screens.input.mode_label(context);
            if let Some(error) = app.ui.error_line(Some(mode)) {
                return error;
            }
            if let Some(message) = &app.message_error {
                return app
                    .theme()
                    .line(format!("{mode} · {message}"), crate::theme::Role::Negative);
            }
            let prefix = match app.app.status {
                Some(status) => format!("{mode} · {}", status(&app.app.state)),
                None => mode.to_owned(),
            };
            let contextual;
            let hints = match app.ui.standard_hints(context) {
                Some(hints) => hints,
                None if context.mode == Mode::Insert => &[(Action::Escape, "finish editing")],
                None => {
                    contextual = actions.contextual_hints();
                    &contextual
                }
            };
            actions.hint_line(app.theme(), width, &prefix, hints)
        });
    }

    fn message(&mut self, message: M) {
        match (self.app.handler)(&mut self.app.state, message) {
            Err(error) => self.message_error = Some(error),
            Ok(None) => self.message_error = None,
            Ok(Some(action)) => {
                self.action(action, 1);
            }
        }
    }
}
