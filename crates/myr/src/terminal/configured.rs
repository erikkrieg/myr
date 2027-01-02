use super::{Application, FrameStats, MouseTracking, ScreenFrame, inspector};
use crate::{
    Widget,
    actions::{ActionCatalog, Hint, hints},
    event::{MouseButton, WidgetEvent},
    focus::{Context, Focus, Mode, PaneId},
    interaction::{EditorOwner, InputDispatcher, UtilityPanes},
    keys::Action,
    layout::{
        ConfigRuntime, ConfigSession, ConfigView, PaneControls, PaneResult, PaneWidgets,
        ResolvedScreen, RoutedSession, ScreenSession, controls::route_event,
    },
    pane::{PaneFrame, PaneHost, PaneRender},
    render::{Frame, Line, Size},
    theme::{Role, Theme},
};
use std::{
    cell::{Cell, RefCell},
    io,
    process::ExitStatus,
    time::Instant,
};

/// State shared across screens of a [`ConfiguredApplication`]. Keep one for the
/// lifetime of the application, even when replacing a screen or changing routes.
pub struct AppSession {
    /// Active configuration and its framework panes.
    pub runtime: ConfigRuntime,
    /// Placement and focus of floating panes.
    pub host: PaneHost,
    /// Help and Commands, including the origin of an open palette.
    pub utilities: UtilityPanes,
    pub(super) pane_navigation: std::collections::BTreeMap<PaneId, super::PaneNavigation>,
    pub(super) initialized: bool,
    pub(super) inspector: Option<Box<inspector::Inspector>>,
    terminal: Cell<Size>,
    finished: Cell<bool>,
    error: RefCell<Option<String>>,
}

impl AppSession {
    /// Use the configured theme and an explicit initial return target for Help and Commands.
    /// [`Self::start`] and [`Self::start_with_router`] also create the screen
    /// session and derive the return target from its focus.
    pub fn new(
        runtime: ConfigRuntime,
        help: PaneId,
        commands: PaneId,
        origin: PaneId,
    ) -> Result<Self, String> {
        let mut utilities = UtilityPanes::new(help, commands, origin, runtime.session().theme())?;
        let inspector =
            inspector::configured(&mut utilities, std::env::var("MYR_INSPECT").ok().as_deref());
        Ok(Self {
            runtime,
            host: PaneHost::default(),
            utilities,
            pane_navigation: Default::default(),
            initialized: false,
            inspector,
            terminal: Cell::default(),
            finished: Cell::default(),
            error: RefCell::default(),
        })
    }

    /// Current terminal size, updated before drawing and on resize.
    pub fn size(&self) -> Size {
        self.terminal.get()
    }

    /// The pane that owns focus, including any active float. This does not
    /// select a widget or query its input mode.
    pub fn active_pane<V>(&self, screens: &ScreenSession<V>) -> PaneId {
        self.host.focus(&screens.focus).context().pane
    }

    /// Copy the current application error for a custom header or other display.
    /// Reading the message leaves it available across redraws and screen changes.
    /// Use [`ConfiguredApplication::set_error`] with `None` to clear it.
    pub fn error(&self) -> Option<String> {
        self.error.borrow().clone()
    }

    /// Format the current error in the active theme's [`Role::Negative`] style.
    /// Pass a mode label for `NORMAL · message` or `None` for just the message.
    /// When there is no error, return `None` so the caller can show its usual hints.
    pub fn error_line(&self, mode: Option<&str>) -> Option<Line<'static>> {
        let error = self.error.borrow();
        let message = error.as_ref()?;
        let text = match mode {
            Some(mode) => format!("{mode} · {message}"),
            None => message.clone(),
        };
        Some(self.runtime.session().theme().line(text, Role::Negative))
    }

    /// Return the usual shortcuts for screen navigation, prompts and built-in panes.
    /// An active filter or search takes priority over the pane underneath it.
    /// Other contexts return `None` so the app can choose its own actions.
    /// Pass the result to [`ActionCatalog::hint_line`] using the current catalog.
    pub fn standard_hints(&self, context: Context) -> Option<&'static [Hint<'static>]> {
        match context.mode {
            Mode::Pane => Some(&[
                (Action::NormalMode, "use pane"),
                (Action::FocusNext, "next pane"),
                hints::HELP,
                hints::NAVIGATION_KEYS,
            ]),
            Mode::Command => Some(&[(Action::Accept, "run"), hints::CANCEL]),
            Mode::Filter if context.is_text_search() => {
                Some(&[(Action::Accept, "keep search"), hints::CANCEL])
            }
            Mode::Filter => Some(&[(Action::Accept, "apply filter"), hints::CANCEL]),
            Mode::Normal if self.utilities.destination(Action::Help) == Some(context.pane) => {
                Some(&[hints::FILTER, hints::CLOSE])
            }
            Mode::Normal if ConfigSession::owns_pane(context.pane) => Some(hints::CHOOSE),
            _ => None,
        }
    }

    /// Request exit after any confirmation or save has completed.
    pub fn finish(&self) {
        self.finished.set(true);
    }

    /// Borrow a single screen's routing state. `scope` labels screen actions in Help.
    pub fn controls<'a, W>(
        &'a mut self,
        screen: &'a ResolvedScreen,
        focus: &'a mut Focus,
        input: &'a mut InputDispatcher,
        actions: &'a ActionCatalog,
        scope: &'a str,
        widgets: W,
    ) -> PaneControls<'a, W> {
        PaneControls {
            runtime: &mut self.runtime,
            screen,
            host: &mut self.host,
            focus,
            terminal: self.terminal.get(),
            input,
            actions,
            scopes: ["Focused pane", scope, "Application"],
            utilities: &mut self.utilities,
            widgets,
        }
    }

    /// Borrow the active screen and its widgets without changing history.
    /// `scope` labels the screen's actions in Help.
    pub fn screen_controls<'a, W, V>(
        &'a mut self,
        screens: &'a mut ScreenSession<V>,
        scope: &'a str,
        widgets: W,
    ) -> PaneControls<'a, W> {
        self.controls(
            &screens.screen,
            &mut screens.focus,
            &mut screens.input,
            &screens.actions,
            scope,
            widgets,
        )
    }

    /// Borrow the current visit together with the screen controls. The
    /// selector can also borrow shared widgets from other app fields.
    pub fn visit_controls<'a, R: crate::screen::Route, S, W: PaneWidgets>(
        &'a mut self,
        screens: &'a mut RoutedSession<R, S>,
        scope: &'a str,
        select: impl FnOnce(&'a R, &'a mut S) -> W,
    ) -> PaneControls<'a, W> {
        let (route, state) = screens.visits.router.current_mut().parts();
        self.controls(
            &screens.screen,
            &mut screens.focus,
            &mut screens.input,
            &screens.actions,
            scope,
            select(route, state),
        )
    }
}

/// A configured pane application with standard input, theme and quit behavior.
///
/// Myr implements [`Application`] for you. [`super::run`] initializes widgets
/// before the first draw, then polls configuration on each tick.
///
/// # Implement
///
/// Choose [`Message`](Self::Message) and implement five methods. Return shared
/// state from [`session`](Self::session) and [`state`](Self::state), borrow widgets
/// in [`controls`](Self::controls), draw in [`render`](Self::render) and apply
/// widget intent in [`message`](Self::message).
///
/// # Optional callbacks
///
/// Handle app actions in [`Self::on_action`] (true means handled) and argument
/// commands in [`Self::on_command`]. Use [`Self::on_tick`] for background work
/// (true requests a redraw) and [`Self::on_quit`] for confirmation.
///
/// # Methods to call
///
/// Use [`Self::draw_screen`] for the standard layout, [`Self::focus_pane`] to
/// change focus and [`Self::widget_event`] to route input from a custom
/// [`Self::on_input`]. [`Self::set_error`] stores a diagnostic for the UI.
pub trait ConfiguredApplication: Sized {
    /// Intent emitted by content widgets.
    type Message;

    /// Retained state shared by all visits.
    fn session(&self) -> &AppSession;

    /// Lend the session and its screen without selecting any widgets.
    /// Return the same pair used by [`Self::controls`]. Keep this borrow cheap.
    /// If pane availability depends on the model, update it on the screen's
    /// focus here so the chooser and hit testing see it without a widget.
    fn state(&mut self) -> (&mut AppSession, &mut ScreenSession<impl Sized>);

    /// Check app-specific constraints without mutating the live app. Return
    /// an owned, infallible update to run immediately after publication.
    /// Myr already stages the active screen and widgets. For other visits,
    /// use [`crate::layout::RoutedSession::prepare_inactive`].
    fn prepare_config(
        &self,
        _candidate: &crate::layout::Configuration,
    ) -> Result<impl FnOnce(&mut Self) + use<Self>, crate::layout::Error> {
        Ok(|_: &mut Self| {})
    }

    /// Pause valid watcher changes during a private interaction. Text input
    /// and theme preview already defer updates. Diagnostics still arrive.
    fn ready_for_config(&self) -> bool {
        true
    }

    /// Report a rejected override with its source location.
    fn on_config_error(&mut self, error: crate::layout::Error) {
        self.set_error(Some(error.to_string()));
    }

    /// A new configuration and all its updates are now visible.
    fn on_config_applied(&mut self) {
        self.set_error(None);
    }

    /// Apply a resolved configuration immediately, for instance a temporary
    /// theme. The caller handles any rejection. The runner reports errors from
    /// the watcher automatically through [`Self::on_config_error`].
    fn apply_config(&mut self, candidate: crate::layout::Configuration) -> Result<(), String> {
        super::reload::apply(self, candidate).map_err(|error| error.to_string())
    }

    /// Lend the selector for configuration, discovery, dispatch or drawing.
    /// Keep this borrow repeatable. Myr releases it before calling [`Self::message`]
    /// so the application can change screens.
    fn controls(&mut self) -> PaneControls<'_, impl PaneWidgets<Message = Self::Message>>;

    /// Draw the current screen. Use [`Self::draw_screen`] for the standard layout.
    fn render(&mut self, frame: &mut Frame);

    /// Apply a content widget's intent.
    fn message(&mut self, message: Self::Message);

    /// Replace the session's error or clear it with `None`. Routing, drawing,
    /// configuration and editor failures use this hook. Override it to route
    /// errors to your own diagnostics instead of [`AppSession::error`].
    ///
    /// Display [`AppSession::error_line`] wherever appropriate. Successful
    /// configuration edits and reloads clear the message. To dismiss it on
    /// the next handled input, call `self.set_error(None)` in [`Self::input_handled`].
    fn set_error(&mut self, error: Option<String>) {
        self.session().error.replace(error);
    }

    /// Refresh Help and Commands and return the same catalog for hints.
    /// A binding error is reported through [`Self::set_error`] and leaves the
    /// rest of the screen free to draw with an empty catalog.
    fn current_actions(&mut self) -> ActionCatalog {
        // A caller can request hints between a model change and the next layout.
        let enabled = self.state().0.inspector.is_some();
        let result = self.controls().refresh_with_input();
        match result {
            Ok((active, actions)) => {
                if enabled {
                    inspector::observe(self.state().0, active.context, &actions);
                }
                actions
            }
            Err(error) => {
                self.set_error(Some(error));
                ActionCatalog::default()
            }
        }
    }

    /// Draw a header, configured panes and one status line. Each header line
    /// gets one row. Pass an empty slice to omit the header. Myr refreshes
    /// Help and Commands after resolving focus, then calls `footer` with the
    /// active context, those same actions and the available width in cells.
    ///
    /// If the grid cannot fit, the body shows resize guidance underneath
    /// any active float. Use [`Self::prepare_screen`] for custom drawing.
    ///
    /// ```
    /// use myr::{
    ///     actions::hints, keys::Action, render::Frame,
    ///     terminal::{Application, ConfiguredApplication},
    ///     theme::Role,
    /// };
    ///
    /// fn draw(app: &mut impl ConfiguredApplication, frame: &mut Frame) {
    ///     let header = [app.theme().line("Library", Role::Strong)];
    ///     app.draw_screen(frame, &header, |app, context, actions, width| {
    ///         if let Some(line) = app.session().error_line(None) {
    ///             return line;
    ///         }
    ///         let local = [(Action::Accept, "open"), hints::FILTER, hints::HELP];
    ///         let row = app.session().standard_hints(context).unwrap_or(&local);
    ///         actions.hint_line(app.theme(), width, context.pane.0, row)
    ///     });
    /// }
    /// ```
    fn draw_screen<'a>(
        &mut self,
        frame: &mut Frame,
        header: &[Line<'_>],
        footer: impl FnOnce(&Self, Context, &ActionCatalog, u16) -> Line<'a>,
    ) {
        let rows = u16::try_from(header.len()).unwrap_or(u16::MAX);
        let screen = self.prepare_screen(frame, rows, None);
        let theme = self.theme();
        for (i, (line, row)) in header.iter().zip(screen.header.rows()).enumerate() {
            if i == 0 {
                theme.header_content(frame, row, line);
            } else {
                frame.render_widget(line, row);
            }
        }
        let actions = self.current_actions();
        let context = self.draw_widgets(frame, screen.panes);
        if !screen.footer.is_empty() {
            let line = footer(self, context, &actions, screen.footer.width);
            frame.render_widget(line, screen.footer);
        }
    }

    /// Paint the header and footer surfaces, arrange the body and draw any resize
    /// guidance. Set `anchor` to keep a float inside a visible fixed pane.
    /// Call [`Self::current_actions`] or refresh your cached actions, then
    /// pass the returned panes to [`Self::draw_widgets`] even on layout failure.
    fn prepare_screen(
        &mut self,
        frame: &mut Frame,
        header_rows: u16,
        anchor: Option<PaneId>,
    ) -> ScreenFrame {
        let (ui, screens) = self.state();
        let controls = ui.screen_controls(screens, "Screen", ());
        let screen = ScreenFrame::prepare(frame, controls, header_rows, anchor);
        if let Some(inspector) = &mut ui.inspector
            && ui
                .utilities
                .inspector
                .as_ref()
                .is_some_and(|command| command.page.is_some())
        {
            inspector.prepare(&screen);
        }
        screen
    }

    /// Draw each configured pane with its selected widget, including framework
    /// panes and the active float. Customize content panes in [`PaneWidgets::decorate`].
    /// Returns the active context for status hints.
    fn draw_widgets(&mut self, frame: &mut Frame, panes: PaneFrame) -> Context {
        let (context, error) = self.controls().draw_widgets(frame, panes);
        if let Some(error) = error {
            self.set_error(Some(error.to_string()));
        }
        context
    }

    /// Draw fixed panes then the active float. Myr draws its pickers, Help and
    /// Commands, and passes only content panes to `draw`. The active widget's
    /// context determines screen-mode styling and is returned for status hints.
    /// Use [`PaneControls::draw_widget`] as a fallback for ordinary panes.
    fn draw_panes(
        &mut self,
        frame: &mut Frame,
        panes: PaneFrame,
        mut draw: impl FnMut(&mut Self, &mut Frame, PaneRender),
    ) -> Context {
        let context = self.controls().context();
        panes.draw(
            frame,
            self.theme(),
            context.mode != Mode::Pane,
            |frame, render| {
                let result = session_panes(self).draw_builtin(frame, render);
                match result {
                    Some(Ok(())) => (),
                    Some(Err(error)) => self.set_error(Some(error.to_string())),
                    None => draw(self, frame, render),
                }
            },
        );
        context
    }

    /// Handle an application action. Return false to use Myr's standard action.
    fn on_action(&mut self, _action: Action, _count: usize) -> bool {
        false
    }

    /// Handle a command with its original argument after restoring its origin.
    fn on_command(&mut self, _action: Action, _argument: String) {
        self.set_error(Some("Unexpected command arguments".into()));
    }

    /// Request exit. To defer or veto, call [`AppSession::finish`] only after approval.
    fn on_quit(&mut self) {
        self.session().finish();
    }

    /// Open a pane with the default placement and input policy. Call this from
    /// [`Self::focus_pane`] after preparing the target. Only Help and Commands
    /// need widget discovery to remember the current shortcuts.
    fn try_focus_pane(&mut self, id: PaneId) -> Result<bool, String> {
        let mut panes = session_panes(self);
        if panes.utilities.owns(id) {
            return self.controls().open(id);
        }
        Ok(panes.open_target(id))
    }

    /// Open a pane. Override to prepare content, veto a transition, or switch
    /// screens. A click follows focus only on the original screen and target.
    fn focus_pane(&mut self, id: PaneId) {
        if let Err(error) = self.try_focus_pane(id) {
            self.set_error(Some(error));
        }
    }

    /// Called after the dispatcher consumes input and before applying its intent.
    fn input_handled(&mut self) {}

    /// Route one event through the widget, focus policy and command palette.
    fn widget_event(&mut self, event: WidgetEvent) -> bool {
        let result = route_event(
            self,
            event,
            Instant::now(),
            |app, event, now| app.controls().route(event, now),
            |app, id| {
                let panes = session_panes(app);
                let screen = panes.screen.name().to_owned();
                let activation = panes.input.activation();
                app.focus_pane(id);
                let panes = session_panes(app);
                Ok(panes.input.activation() == activation
                    && panes.screen.name() == screen
                    && panes.active() == id)
            },
        );
        if matches!(result, Ok(PaneResult::Ignored)) {
            return false;
        }
        self.input_handled();
        match result {
            Ok(PaneResult::Message(message)) => self.message(message),
            Ok(PaneResult::Action(action, count)) => {
                perform_action(self, action, count);
            }
            Ok(PaneResult::Invocation(action, argument)) => self.on_command(action, argument),
            Ok(PaneResult::Handled | PaneResult::Ignored) => (),
            Err(error) => self.set_error(Some(error)),
        }
        true
    }

    /// Wrap [`Self::widget_event`] to measure input or synchronize dependent views.
    fn on_input(&mut self, event: WidgetEvent) -> bool {
        self.widget_event(event)
    }

    /// Advance timers and collect results after input, a [worker wakeup](super::WakeHandle)
    /// or an idle poll. Return `true` to request a redraw.
    fn on_tick(&mut self, _now: Instant) -> bool {
        false
    }

    /// Earlier wake-up time for animation or other scheduled work.
    fn wake_at(&self) -> Option<Instant> {
        None
    }

    /// Mouse reports to enable, including optional drag and hover motion.
    fn tracking(&self) -> MouseTracking {
        MouseTracking::Buttons
    }

    /// Request [`Self::on_terminal_focus`] reports with any mouse mode.
    /// Defaults to true for drag and hover tracking. Return `true` to keep
    /// the default click and wheel controls while observing tab changes.
    fn report_terminal_focus(&self) -> bool {
        self.tracking().default_focus_reporting()
    }

    /// React to a terminal resize after the session size changes.
    fn on_resize(&mut self, _size: Size) {}

    /// React to [`Self::report_terminal_focus`] events and return whether to redraw.
    fn on_terminal_focus(&mut self, _focused: bool) -> bool {
        false
    }

    /// Opt into background graphics output as described by [`Application::background_output`].
    fn use_background_output(&self) -> bool {
        false
    }

    /// Observe a synchronized frame after the terminal flush.
    fn on_frame(&mut self, _stats: FrameStats) {}

    /// Optional interactive timings. See [`Application::perf_observer`].
    fn perf_observer(&mut self) -> Option<&mut dyn crate::perf::Observer> {
        None
    }

    /// Supply an application-owned edit. Myr asks only when no editor is running
    /// and neither the configuration nor the focused widget has a pending request.
    /// Keep any domain identity needed by [`Self::on_app_editor_finished`].
    fn app_editor_request(&mut self) -> Option<crate::editor::Request> {
        None
    }

    /// Receive the result of this app's request, including a launcher failure.
    /// By default report unsuccessful exits and clear the error on success.
    fn on_app_editor_finished(&mut self, result: io::Result<ExitStatus>) {
        self.set_error(match result {
            Ok(status) if status.success() => None,
            Ok(status) => Some(format!("Editor exited with {status}")),
            Err(error) => Some(error.to_string()),
        });
    }

    /// Report the result after Myr has synchronized the configuration draft and
    /// scheduled a reload. `Ok(true)` means the final sync wrote the user file.
    fn on_config_editor_finished(&mut self, result: Result<bool, crate::layout::Error>) {
        self.set_error(result.err().map(|error| error.to_string()));
    }

    /// Report a recoverable notice from the terminal's editor launcher.
    fn on_editor_notice(&mut self, message: &str) {
        self.set_error(Some(message.into()));
    }
}

// The unit type cannot select widgets. Release this borrow before a host
// callback, which can change the active screen or its conditional panes.
fn session_panes(app: &mut impl ConfiguredApplication) -> PaneControls<'_, ()> {
    let (ui, screens) = app.state();
    ui.screen_controls(screens, "Screen", ())
}

fn perform_action(app: &mut impl ConfiguredApplication, action: Action, count: usize) -> bool {
    if action == Action::QUIT {
        app.on_quit();
        return true;
    }
    if app.on_action(action, count) {
        return true;
    }
    let mut panes = session_panes(app);
    if let Some(id) = panes.destination(action)
        && !ConfigSession::owns_pane(id)
    {
        app.focus_pane(id);
        return true;
    }
    let result = panes.session_action(action);
    result.unwrap_or_else(|error| {
        app.set_error(Some(error));
        true
    })
}

impl<A: ConfiguredApplication> Application for A {
    fn initialize(&mut self) -> io::Result<()> {
        super::reload::initialize(self)
    }

    fn configuration(&mut self) -> Option<ConfigView<'_>> {
        Some(session_panes(self).configuration())
    }

    fn draw(&mut self, frame: &mut Frame) {
        self.session().terminal.set(frame.area().as_size());
        self.render(frame);
    }

    fn draw_inspector(&mut self, frame: &mut Frame) {
        if self.session().inspector.is_some() {
            inspector::draw(self, frame);
        }
    }

    fn inspector_mouse(&mut self, mouse: crate::event::MouseEvent) -> bool {
        self.session().inspector.is_some() && inspector::mouse(self.state().0, mouse)
    }

    fn theme(&self) -> Theme {
        self.session().runtime.session().theme()
    }

    fn finished(&self) -> bool {
        self.session().finished.get()
    }

    fn input(&mut self, event: WidgetEvent) -> bool {
        self.on_input(event)
    }

    fn action(&mut self, action: Action, count: usize) -> bool {
        if !self.controls().permits(action) {
            return true;
        }
        perform_action(self, action, count)
    }

    fn tick(&mut self, now: Instant) -> bool {
        let changed = super::reload::poll(self);
        self.on_tick(now) || changed
    }

    fn next_tick(&self) -> Option<Instant> {
        self.wake_at()
    }

    fn resized(&mut self, size: Size) {
        let (ui, screens) = self.state();
        ui.terminal.set(size);
        screens.focus.clear_areas();
        if ui.host.floating().is_some() {
            ui.host.focus_mut(&mut screens.focus).clear_areas();
        }
        self.on_resize(size);
    }

    fn terminal_focus_changed(&mut self, focused: bool) -> bool {
        self.on_terminal_focus(focused)
    }

    fn background_output(&self) -> bool {
        self.use_background_output()
    }

    fn frame_presented(&mut self, stats: FrameStats) {
        self.on_frame(stats);
    }

    fn perf_observer(&mut self) -> Option<&mut dyn crate::perf::Observer> {
        ConfiguredApplication::perf_observer(self)
    }

    fn capture_mouse(&self) -> bool {
        self.tracking() != MouseTracking::Disabled
    }

    fn mouse_tracking(&self) -> MouseTracking {
        self.tracking()
    }

    fn focus_reporting(&self) -> bool {
        self.report_terminal_focus()
    }

    fn pointer_cancelled(&mut self, pane: PaneId, button: MouseButton) -> bool {
        let outcome = {
            if self.session().utilities.owns(pane) || ConfigSession::owns_pane(pane) {
                return false;
            }
            let mut controls = self.controls();
            controls
                .screen
                .select_widget(pane, &mut controls.widgets)
                .map(|mut widget| {
                    widget
                        .event(WidgetEvent::PointerCancelled(button), Instant::now())
                        .message()
                })
        };
        match outcome {
            Ok(Some(message)) => self.message(message),
            Ok(None) => (),
            Err(error) => self.set_error(Some(error.to_string())),
        }
        true
    }

    fn take_editor_request(&mut self) -> Option<crate::editor::Request> {
        let (ui, screens) = self.state();
        if screens.input.editor.is_some() {
            return None;
        }
        if let Some(request) = ui.runtime.take_editor_request() {
            screens.input.editor = Some(EditorOwner::Configuration);
            return Some(request);
        }
        let id = ui.active_pane(screens);
        if !ui.utilities.owns(id) && !ConfigSession::owns_pane(id) {
            let mut controls = self.controls();
            let request = controls
                .screen
                .select_widget(id, &mut controls.widgets)
                .map(|mut widget| controls.input.take_editor_request(id, &mut widget));
            drop(controls);
            match request {
                Ok(Some(request)) => return Some(request),
                Ok(None) => (),
                Err(error) => {
                    self.set_error(Some(error.to_string()));
                    return None;
                }
            }
        }
        let request = self.app_editor_request()?;
        self.state().1.input.editor = Some(EditorOwner::Application);
        Some(request)
    }

    fn editor_finished(&mut self, result: io::Result<ExitStatus>) {
        let (ui, screens) = self.state();
        match screens.input.editor.take() {
            Some(EditorOwner::Widget(id)) => {
                let mut controls = self.controls();
                let outcome = controls
                    .screen
                    .select_widget(id, &mut controls.widgets)
                    .map(|mut widget| widget.editor_finished(result).message());
                drop(controls);
                match outcome {
                    Ok(Some(message)) => self.message(message),
                    Ok(None) => (),
                    Err(error) => self.set_error(Some(error.to_string())),
                }
            }
            Some(EditorOwner::Configuration) => {
                let result = ui.runtime.editor_finished(result);
                self.on_config_editor_finished(result);
            }
            Some(EditorOwner::Application) => self.on_app_editor_finished(result),
            None => (),
        }
    }

    fn editor_notice(&mut self, message: &str) {
        self.on_editor_notice(message);
    }
}
