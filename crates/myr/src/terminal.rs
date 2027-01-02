use crate::{
    event::{Event, MouseButton, WidgetEvent},
    render::Size,
};
use crossterm::{
    SynchronizedUpdate,
    cursor::{Hide, Show},
    event::{
        self, DisableBracketedPaste, DisableFocusChange, DisableMouseCapture, EnableBracketedPaste,
        EnableFocusChange,
    },
    execute, queue,
    style::Print,
    terminal::{
        EndSynchronizedUpdate, EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode,
        enable_raw_mode,
    },
};
use ratatui::{Frame, Terminal, backend::CrosstermBackend};
use std::{
    io::{self, IsTerminal},
    process::{Command, ExitStatus, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

pub use crossterm::terminal::{WindowSize, window_size};
#[cfg(feature = "layout-config")]
mod configured;
#[cfg(feature = "layout-config")]
mod inspector;
#[cfg(feature = "layout-config")]
pub use configured::{AppSession, ConfiguredApplication};
#[cfg(feature = "layout-config")]
mod screen_frame;
#[cfg(feature = "layout-config")]
mod startup;
#[cfg(feature = "layout-config")]
pub use screen_frame::ScreenFrame;
#[cfg(feature = "layout-config")]
mod reload;
#[cfg(feature = "layout-config")]
pub use reload::VisitWidgets;
#[cfg(feature = "layout-config")]
mod navigation;
#[cfg(feature = "layout-config")]
pub use navigation::PaneNavigation;
#[cfg(feature = "kitty")]
mod output;
mod panic;
mod performance;
pub(crate) mod wake;
pub use panic::{BackgroundOutcome, capture_background_unwind};
pub use wake::WakeHandle;
mod program;
pub use program::Program;

static ACTIVE: AtomicBool = AtomicBool::new(false);

/// Mean size of a terminal cell in the terminal's reported pixels.
/// Keep the fractional values until rounding the bounds of a complete image.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CellSize {
    /// Pixels per column.
    pub width: f64,
    /// Pixels per row.
    pub height: f64,
}

impl CellSize {
    /// Compute cell dimensions from one window measurement. A zero pixel
    /// dimension or grid dimension means the measurement is unavailable.
    pub fn from_window(window: WindowSize) -> Option<Self> {
        if [window.width, window.height, window.columns, window.rows].contains(&0) {
            return None;
        }
        Some(Self {
            width: f64::from(window.width) / f64::from(window.columns),
            height: f64::from(window.height) / f64::from(window.rows),
        })
    }

    /// Cell height divided by cell width. A cell twice as tall as wide returns 2.
    pub fn height_over_width(self) -> f64 {
        self.height / self.width
    }
}

/// Measure one cell, returning `None` if the terminal does not report a
/// usable window size. Query again after a resize. Choose a fallback that
/// suits the drawing or use text when pixel measurements are unavailable.
pub fn cell_size() -> Option<CellSize> {
    CellSize::from_window(window_size().ok()?)
}

/// Terminal mouse reporting, from button presses to opt-in hover events.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MouseTracking {
    /// Leave mouse input to the terminal, preserving native text selection by default.
    #[default]
    Disabled,
    /// Report button presses, releases and wheel events. Pointer motion stays off.
    Buttons,
    /// Motion while a button is held.
    Drag,
    /// All pointer motion, including hover, with button and drag events.
    Motion,
}

impl MouseTracking {
    fn default_focus_reporting(self) -> bool {
        matches!(self, Self::Drag | Self::Motion)
    }
}

/// A successful synchronized frame, measured by [`run`] through the output flush.
/// These times describe application work and terminal I/O. The terminal may
/// composite the frame later or combine it with a subsequent update.
#[derive(Clone, Copy, Debug)]
pub struct FrameStats {
    /// Immediately before the runner starts drawing.
    pub started: Instant,
    /// Immediately after the runner flushes this frame.
    pub finished: Instant,
    /// Bytes written by the graphics renderer, including placement and deletion
    /// commands. Text and synchronization sequences are excluded. Zero for
    /// frames without graphics traffic.
    pub graphics_bytes: usize,
}

/// A host that manages its own events and exit policy. For a small program
/// with built-in keyboard controls, use [`Program`]. With `layout-config`,
/// implement `ConfiguredApplication` for standard pane and command routing.
///
/// State updates return whether the frame changed. Idle polling never redraws.
pub trait Application {
    /// Prepare the first frame before entering raw mode. A custom event loop
    /// calls this once before drawing and then calls [`Self::tick`] as usual.
    fn initialize(&mut self) -> io::Result<()> {
        Ok(())
    }
    /// Shared configuration and framework interactions, when the app uses layouts.
    #[cfg(feature = "layout-config")]
    fn configuration(&mut self) -> Option<crate::layout::ConfigView<'_>> {
        None
    }
    /// Draw the application into the current frame after the runner paints the background.
    fn draw(&mut self, frame: &mut Frame);
    #[cfg(feature = "layout-config")]
    #[doc(hidden)]
    fn draw_inspector(&mut self, _frame: &mut Frame) {}
    #[cfg(feature = "layout-config")]
    #[doc(hidden)]
    fn inspector_mouse(&mut self, _mouse: crate::event::MouseEvent) -> bool {
        false
    }
    /// Observe a completed frame without scheduling another redraw.
    /// Standalone [`draw`] calls have no output flush and skip this callback.
    fn frame_presented(&mut self, _stats: FrameStats) {}
    /// Return a sink for interactive runner timings. Called on the event thread
    /// to check for interest and deliver samples. Keep this accessor cheap.
    fn perf_observer(&mut self) -> Option<&mut dyn crate::perf::Observer> {
        None
    }
    /// Opt into background frame encoding and output on a graphics-capable
    /// terminal. The runner reads this once at startup. Drawing stays on the
    /// event thread and at most one complete frame is in flight.
    ///
    /// Input and ticks can change state between `draw` and `frame_presented`.
    /// Save any state needed for timing during `draw`. The runner reports
    /// completion before drawing the next frame. Builds without the `kitty`
    /// feature use synchronous output regardless of this setting.
    fn background_output(&self) -> bool {
        false
    }
    /// Handle a key press or repeat, a mouse report or pasted text. Return
    /// `true` to redraw. Pass the event to the active widget's input dispatcher
    /// to resolve bindings and actions.
    fn input(&mut self, _event: WidgetEvent) -> bool {
        false
    }
    /// Update size-dependent state before the next draw. The size is in cells.
    /// The default event handler requests a redraw even without this hook.
    fn resized(&mut self, _size: Size) {}
    /// Handle terminal focus reports when available. Return `true` to redraw.
    /// Use [`Self::focus_reporting`] to request these reports.
    fn terminal_focus_changed(&mut self, _focused: bool) -> bool {
        false
    }
    /// Handle a raw terminal event that framework panes did not consume.
    /// Override this to handle reports such as key releases yourself. An override
    /// replaces the default calls to [`input`](Self::input), [`resized`](Self::resized)
    /// and [`terminal_focus_changed`](Self::terminal_focus_changed).
    fn event(&mut self, event: Event) -> bool {
        match event {
            Event::Resize(columns, rows) => {
                self.resized(Size::new(columns, rows));
                true
            }
            Event::FocusGained => self.terminal_focus_changed(true),
            Event::FocusLost => self.terminal_focus_changed(false),
            event => WidgetEvent::from_terminal(event).is_some_and(|input| self.input(input)),
        }
    }
    /// An unconsumed host action resolved while a framework pane owns focus.
    /// Route intent directly; do not replay its raw key into an underlying widget.
    fn action(&mut self, _action: crate::keys::Action, _count: usize) -> bool {
        false
    }
    /// Advance timers or collect results after input, a [worker wakeup](WakeHandle) or an idle poll.
    /// `now` is a monotonic timestamp. Return `true` to request a redraw.
    fn tick(&mut self, _now: Instant) -> bool {
        false
    }
    /// An optional earlier wake-up for the next tick, for example during animation.
    /// Input can still wake the runner sooner. Advance or clear an expired deadline
    /// in `tick` or the next draw to avoid polling continuously.
    fn next_tick(&self) -> Option<Instant> {
        None
    }
    /// Return `true` to stop the event loop and restore the terminal.
    fn finished(&self) -> bool;
    /// The runner paints the screen background before `draw`; return the active theme.
    fn theme(&self) -> crate::theme::Theme {
        crate::theme::Theme::new(std::env::var_os("NO_COLOR").is_none())
    }
    /// Remove and return the next command, or `None` if the queue is empty.
    /// The runner suspends the TUI and gives the child the terminal's standard streams.
    fn take_terminal_command(&mut self) -> Option<Command> {
        None
    }
    /// Receive the command's result after the TUI resumes. A nonzero exit is
    /// `Ok` with the exit status. Launch and wait failures yield `Err`.
    fn terminal_command_finished(&mut self, _result: io::Result<ExitStatus>) {}
    /// Hand off one pending editor request, or return `None`. The runner polls
    /// again for requests once the current edit finishes.
    fn take_editor_request(&mut self) -> Option<crate::editor::Request> {
        None
    }
    /// Forward the exit status or I/O error to the widget that requested the edit,
    /// even if focus has moved. A nonzero exit can still leave a modified draft.
    fn editor_finished(&mut self, _result: io::Result<ExitStatus>) {}
    /// Show a notice when a floating editor fails to open and the runner falls
    /// back to suspending the TUI.
    fn editor_notice(&mut self, _message: &str) {}
    /// Enable click/wheel reports. Native terminal selection then needs its override modifier.
    fn capture_mouse(&self) -> bool {
        false
    }
    /// Defaults to click/wheel reporting when `capture_mouse` is enabled.
    fn mouse_tracking(&self) -> MouseTracking {
        if self.capture_mouse() {
            MouseTracking::Buttons
        } else {
            MouseTracking::Disabled
        }
    }
    /// Request terminal focus changes independently of mouse input. The default
    /// enables reports for [`MouseTracking::Drag`] and [`MouseTracking::Motion`]
    /// so losing focus can cancel pointer capture. Override with `true` to
    /// receive [`Self::terminal_focus_changed`] even with mouse input disabled.
    /// The runner checks this on entry and after a suspended command returns.
    fn focus_reporting(&self) -> bool {
        self.mouse_tracking().default_focus_reporting()
    }
    /// Forward `widget::Event::PointerCancelled(button)` to this retained widget.
    /// Required when a configured app uses widgets that opt into pointer capture.
    /// The runner clears capture first; apply any resulting app message normally.
    fn pointer_cancelled(&mut self, _pane: crate::focus::PaneId, _button: MouseButton) -> bool {
        false
    }
}

struct Session {
    signals: Vec<signal_hook::SigId>,
    performance: performance::Recorder,
    #[cfg(feature = "kitty")]
    graphics: crate::graphics::Renderer,
    #[cfg(feature = "kitty")]
    graphics_available: bool,
    #[cfg(feature = "kitty")]
    output: Option<output::Output>,
}

impl Session {
    fn repaint(
        &mut self,
        terminal: &mut Terminal<CrosstermBackend<impl io::Write>>,
        app: &mut impl Application,
    ) -> io::Result<()> {
        let measuring = self.performance.enabled(app);
        let started = Instant::now();
        #[cfg(feature = "kitty")]
        let images = {
            let enabled = app.theme().color;
            #[cfg(feature = "layout-config")]
            let enabled = app
                .configuration()
                .map_or(enabled, |view| view.session.graphics().is_enabled());
            crate::graphics::FrameImages::begin(self.graphics_available && enabled)
        };
        let render = |frame: &mut Frame| {
            draw(app, frame);
            self.performance.drawn(measuring.then(|| started.elapsed()));
        };
        #[cfg(feature = "kitty")]
        if let Some(output) = &mut self.output {
            let frame = terminal.draw(render)?;
            return output.submit(&mut self.graphics, started, images.resolve(frame.buffer));
        }
        let graphics_bytes = io::stdout().sync_update(|_out| -> io::Result<usize> {
            let _frame = terminal.draw(render)?;
            #[cfg(feature = "kitty")]
            {
                self.graphics.present(_out, images, _frame.buffer)
            }
            #[cfg(not(feature = "kitty"))]
            Ok(0)
        })??;
        self.performance.presented(
            app,
            FrameStats {
                started,
                finished: Instant::now(),
                graphics_bytes,
            },
        );
        Ok(())
    }

    fn busy(&self) -> bool {
        #[cfg(feature = "kitty")]
        return self.output.as_ref().is_some_and(output::Output::busy);
        #[cfg(not(feature = "kitty"))]
        false
    }

    fn finish_frame(&mut self, app: &mut impl Application, wait: bool) -> io::Result<()> {
        #[cfg(feature = "kitty")]
        if let Some(output) = &mut self.output
            && let Some(stats) = output.finish(&mut self.graphics, wait)?
        {
            self.performance.presented(app, stats);
        }
        #[cfg(not(feature = "kitty"))]
        let _ = (app, wait);
        Ok(())
    }

    fn leave(&mut self) {
        #[cfg(feature = "kitty")]
        if let Some(output) = &mut self.output {
            let _ = output.finish(&mut self.graphics, true);
        }
        #[cfg(feature = "kitty")]
        if ACTIVE.load(Ordering::Relaxed) {
            let _ = self.graphics.clear(&mut io::stdout());
        }
        restore();
    }
}

fn restore() {
    if !ACTIVE.swap(false, Ordering::Relaxed) {
        return;
    }
    let _ = disable_raw_mode();
    let _ = execute!(
        io::stdout(),
        EndSynchronizedUpdate,
        DisableBracketedPaste,
        DisableMouseCapture,
        DisableFocusChange,
        Print("\x1b[?1007r"),
        LeaveAlternateScreen,
        Show
    );
}
impl Drop for Session {
    fn drop(&mut self) {
        wake::reset();
        self.leave();
        for id in &self.signals {
            signal_hook::low_level::unregister(*id);
        }
    }
}

/// Runs the application in raw mode on the alternate screen until `finished`
/// returns `true` or the session is interrupted. The runner attempts to restore
/// the terminal on exit.
///
/// Calls [`Application::initialize`] before terminal setup. Configured apps
/// bind their widgets here and poll for settings in [`Application::tick`].
/// Requires interactive standard input and output.
pub fn run(app: &mut impl Application) -> io::Result<()> {
    app.initialize()?;
    if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
        return Err(io::Error::other("An interactive terminal is required"));
    }
    panic::install_hook();
    let terminate = Arc::new(AtomicBool::new(false));
    let mut session = Session {
        signals: vec![],
        performance: performance::Recorder::from_env(),
        #[cfg(feature = "kitty")]
        output: None,
        #[cfg(feature = "kitty")]
        graphics: crate::graphics::Renderer::default(),
        #[cfg(feature = "kitty")]
        graphics_available: crate::graphics::Mode::detect().is_available(),
    };
    let interrupted = Arc::new(AtomicBool::new(false));
    for (signal, flag) in [
        (signal_hook::consts::SIGINT, interrupted.clone()),
        (signal_hook::consts::SIGTERM, terminate.clone()),
    ] {
        session
            .signals
            .push(signal_hook::flag::register(signal, flag)?);
    }
    enter(app)?;
    #[cfg(feature = "kitty")]
    let writer = if session.graphics_available && app.background_output() {
        let output = output::Output::start(io::stdout())?;
        let writer = output.writer();
        session.output = Some(output);
        writer
    } else {
        output::Text::Direct(io::stdout())
    };
    #[cfg(not(feature = "kitty"))]
    let writer = io::stdout();
    let mut terminal = Terminal::new(CrosstermBackend::new(writer))?;
    terminal.clear()?;
    let mut dirty = true;
    let mut pending = None;
    let mut editor: Option<crate::editor::Job> = None;
    while !app.finished()
        && !terminate.load(Ordering::Relaxed)
        && !interrupted.load(Ordering::Relaxed)
    {
        session.finish_frame(app, false)?;
        if let Some(outcome) = editor.as_ref().and_then(crate::editor::Job::poll) {
            editor = None;
            match outcome {
                crate::editor::Outcome::Finished(result) => app.editor_finished(result),
                crate::editor::Outcome::Suspend(command, notice) => {
                    if let Some(notice) = notice {
                        app.editor_notice(&notice);
                    }
                    pending = Some((*command, true));
                }
            }
            dirty = true;
        }
        if pending.is_none() {
            dirty |= start_editor(app, &mut editor);
        }
        if let Some((mut command, is_editor)) = pending
            .take()
            .or_else(|| app.take_terminal_command().map(|c| (c, false)))
        {
            cancel_pointer(app, false);
            session.finish_frame(app, true)?;
            session.leave();
            let result = run_command(&mut command, &terminate);
            interrupted.store(false, Ordering::Relaxed);
            if terminate.load(Ordering::Relaxed) {
                break;
            }
            enter(app)?;
            terminal.clear()?;
            if is_editor {
                app.editor_finished(result);
            } else {
                app.terminal_command_finished(result);
            }
            dirty = true;
        }
        if dirty && !session.busy() {
            session.repaint(&mut terminal, app)?;
            dirty = false;
            flush_clipboard(app, &mut session)?;
        }
        let starting_editor = editor.as_ref().is_some_and(|job| !job.opened());
        if starting_editor {
            std::thread::sleep(Duration::from_millis(30));
        }
        let poll_interval = poll_timeout(
            Instant::now(),
            app.next_tick(),
            highlight_deadline(app),
            dirty,
        );
        if !starting_editor && wake::poll(poll_interval)? {
            let deadline = Instant::now() + Duration::from_millis(8);
            loop {
                let event = event::read()?;
                dirty |= session.performance.dispatch(app, event);
                pending = app.take_terminal_command().map(|c| (c, false));
                if pending.is_none() {
                    dirty |= start_editor(app, &mut editor);
                }
                if editor.is_some()
                    || pending.is_some()
                    || app.finished()
                    || copy_requested(app)
                    || Instant::now() >= deadline
                    || !event::poll(Duration::ZERO)?
                {
                    break;
                }
            }
        }
        if copy_requested(app) {
            session.finish_frame(app, true)?;
            session.repaint(&mut terminal, app)?;
            dirty = false;
        }
        flush_clipboard(app, &mut session)?;
        wake::begin_tick();
        dirty |= session.performance.tick(app);
        dirty |= highlight_deadline(app).is_some_and(|deadline| Instant::now() >= deadline);
        dirty |= cancel_pointer(app, true);
    }
    session.finish_frame(app, true)?;
    cancel_pointer(app, false);
    drop(editor);
    let performance = std::mem::take(&mut session.performance);
    drop(session);
    performance.report();
    Ok(())
}

fn start_editor(app: &mut impl Application, editor: &mut Option<crate::editor::Job>) -> bool {
    if editor.is_some() {
        return false;
    }
    let Some(request) = app.take_editor_request() else {
        return false;
    };
    cancel_pointer(app, false);
    match crate::editor::Job::start(request) {
        Ok(job) => *editor = Some(job),
        Err(error) => app.editor_finished(Err(error)),
    }
    true
}

fn poll_timeout(
    now: Instant,
    next: Option<Instant>,
    highlight: Option<Instant>,
    redraw_pending: bool,
) -> Duration {
    // A deadline can stay expired until draw. If the next frame is already
    // requested, wait for the writer or a later timer instead of spinning.
    next.into_iter()
        .chain(highlight)
        .filter(|&deadline| !redraw_pending || deadline > now)
        .map(|deadline| deadline.saturating_duration_since(now))
        .fold(Duration::from_millis(100), Duration::min)
}

fn copy_requested(app: &mut impl Application) -> bool {
    #[cfg(feature = "layout-config")]
    return app
        .configuration()
        .is_some_and(|view| view.input.clipboard().requested());
    #[cfg(not(feature = "layout-config"))]
    {
        let _ = app;
        false
    }
}

fn flush_clipboard(app: &mut impl Application, session: &mut Session) -> io::Result<()> {
    #[cfg(feature = "layout-config")]
    if let Some(text) = app
        .configuration()
        .and_then(|view| view.input.clipboard().take_copy())
    {
        session.finish_frame(app, true)?;
        execute!(
            io::stdout(),
            crossterm::clipboard::CopyToClipboard::to_clipboard_from(text)
        )?;
    }
    #[cfg(not(feature = "layout-config"))]
    let _ = (app, session);
    Ok(())
}

fn highlight_deadline(app: &mut impl Application) -> Option<Instant> {
    #[cfg(feature = "layout-config")]
    return app
        .configuration()
        .and_then(|mut view| view.highlight_deadline());
    #[cfg(not(feature = "layout-config"))]
    {
        let _ = app;
        None
    }
}

/// Render the app and its framework-managed panes through the same terminal path.
pub fn draw(app: &mut impl Application, frame: &mut Frame) {
    cancel_pointer(app, true);
    let theme = app.theme();
    #[cfg(feature = "layout-config")]
    let (theme, copy) = app.configuration().map_or((theme, None), |mut view| {
        view.terminal = frame.area().as_size();
        view.sync();
        #[cfg(feature = "kitty")]
        if !frame.area().is_empty()
            && let Some(image) = view.session.wallpaper()
        {
            crate::graphics::FrameImages::set_background(image);
        }
        (view.session.theme(), view.copy_request())
    });
    #[cfg(feature = "layout-config")]
    let copying = crate::clipboard::frame::FrameCopy::begin(copy);
    let overlays = crate::pane::overlays::FrameOverlays::begin();
    theme.draw_backdrop(frame);
    app.draw(frame);
    let _foreground = overlays.finish(frame);
    #[cfg(feature = "layout-config")]
    if let Some(mut view) = app.configuration() {
        view.finish_frame(frame, _foreground, copying.finish());
    }
    // Diagnostic text must stay out of pane copies and clipboard highlights.
    #[cfg(feature = "layout-config")]
    app.draw_inspector(frame);
}

/// Framework panes consume their input before it reaches application widgets.
/// If an app bypasses shared input, pane yank completes on the next [`draw`].
/// Custom loops must draw changed state before processing another event or tick.
/// Configured hosts ignore mouse input after resize until the next draw.
/// Register size-dependent hit areas during drawing.
pub fn dispatch(app: &mut impl Application, event: Event) -> bool {
    #[cfg(not(feature = "layout-config"))]
    return app.event(event);
    #[cfg(feature = "layout-config")]
    dispatch_configured(app, event)
}

#[cfg(feature = "layout-config")]
fn dispatch_configured(app: &mut impl Application, event: Event) -> bool {
    use crate::{
        event::{KeyEventKind, MouseEventKind},
        interaction::InputResult,
    };

    if let Event::Mouse(mouse) = event
        && app.inspector_mouse(mouse)
    {
        return true;
    }
    let resized = matches!(event, Event::Resize(..));
    let interrupts = matches!(event, Event::Key(key) if key.kind != KeyEventKind::Release)
        || matches!(
            event,
            Event::Paste(_) | Event::Resize(..) | Event::FocusLost
        )
        || matches!(event, Event::Mouse(mouse) if matches!(mouse.kind, MouseEventKind::Down(_)));
    let cancelled = cancel_pointer(app, !interrupts);
    let mut origin = None;
    let result = app.configuration().and_then(|mut view| {
        let result = view.event(&event);
        if matches!(&event, Event::Key(key) if key.kind != KeyEventKind::Release
            && key.code == crossterm::event::KeyCode::Char('y') && key.modifiers.is_empty())
            && matches!(result, None | Some(InputResult::Focus(_, _)))
        {
            origin = Some((
                view.screen.name().to_owned(),
                view.host.focus(view.focus).context(),
                view.input.activation(),
                view.input.event_serial(),
            ));
        }
        result
    });

    let mut changed = match result {
        Some(InputResult::Action(action, count)) => app.action(action, count),
        Some(InputResult::Message(never)) => match never {},
        Some(InputResult::Handled | InputResult::Ignored) => return true,
        Some(InputResult::Focus(_, _)) | None => app.event(event),
    };

    // Handling the event can change screens. A fallback copy must still
    // belong to the original pane and an event the dispatcher never saw.
    if let Some(mut view) = app.configuration() {
        changed |= resized;
        if let Some((screen, context, activation, serial)) = origin
            && view.input.activation() == activation
            && view.screen.name() == screen
            && view.host.focus(view.focus).context() == context
            && view.input.event_serial() == serial
            && !view.input.delegates_yank(context.pane)
            && matches!(
                context.mode,
                crate::focus::Mode::Normal | crate::focus::Mode::Visual
            )
            && view.input.editor_owner().is_none()
        {
            view.input.clipboard().request(&screen, context.pane);
            changed = true;
        }
        view.sync();
        if let Some((pane, button)) = view.take_invalid_pointer() {
            changed |= app.pointer_cancelled(pane, button);
        }
    }
    changed || cancelled
}

fn cancel_pointer(app: &mut impl Application, invalid_only: bool) -> bool {
    #[cfg(feature = "layout-config")]
    {
        let captured = app.configuration().and_then(|mut view| {
            view.input.captured_pointer()?;
            view.sync();
            if invalid_only {
                view.take_invalid_pointer()
            } else {
                view.input.take_pointer_capture()
            }
        });
        if let Some((pane, button)) = captured {
            return app.pointer_cancelled(pane, button);
        }
    }
    #[cfg(not(feature = "layout-config"))]
    let _ = (app, invalid_only);
    false
}

fn input_reporting(
    writer: &mut impl io::Write,
    mouse: MouseTracking,
    focus: bool,
) -> io::Result<()> {
    match mouse {
        MouseTracking::Disabled => (),
        MouseTracking::Buttons => queue!(writer, Print("\x1b[?1000h\x1b[?1006h"))?,
        MouseTracking::Drag => queue!(writer, Print("\x1b[?1002h\x1b[?1006h"))?,
        MouseTracking::Motion => queue!(writer, Print("\x1b[?1003h\x1b[?1006h"))?,
    }
    if focus {
        queue!(writer, EnableFocusChange)?;
    }
    writer.flush()
}

fn enter(app: &impl Application) -> io::Result<()> {
    ACTIVE.store(true, Ordering::Relaxed);
    // Alternate-scroll key synthesis would turn touchpad movements into navigation.
    execute!(
        io::stdout(),
        Print("\x1b[?1007s"),
        EnterAlternateScreen,
        Print("\x1b[?1007l"),
        DisableMouseCapture,
        DisableFocusChange,
        EnableBracketedPaste,
        Hide
    )?;
    input_reporting(
        &mut io::stdout(),
        app.mouse_tracking(),
        app.focus_reporting(),
    )?;
    enable_raw_mode()
}

fn run_command(command: &mut Command, terminate: &AtomicBool) -> io::Result<ExitStatus> {
    let mut child = command
        .stdin(Stdio::inherit())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit())
        .spawn()?;
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(status);
        }
        if terminate.load(Ordering::Relaxed) {
            let _ = child.kill();
            return child.wait();
        }
        std::thread::sleep(Duration::from_millis(30));
    }
}

#[cfg(test)]
mod cell_tests {
    use super::*;

    #[test]
    fn cell_size_keeps_fractional_dimensions_and_requires_all_four_measurements() {
        let measure = |[width, height, columns, rows]: [u16; 4]| {
            CellSize::from_window(WindowSize {
                width,
                height,
                columns,
                rows,
            })
        };
        let dimensions = [855, 615, 90, 30];
        let cell = measure(dimensions).unwrap();
        assert_eq!([cell.width, cell.height], [9.5, 20.5]);
        assert_eq!(cell.height_over_width(), 20.5 / 9.5);
        for i in 0..4 {
            let mut missing = dimensions;
            missing[i] = 0;
            assert!(measure(missing).is_none());
        }
    }
}

#[cfg(test)]
mod mouse_tests {
    use super::*;
    #[test]
    fn runner_respects_early_deadlines_with_bounded_idle_waits() {
        let now = Instant::now();
        let ms = Duration::from_millis;
        assert_eq!(poll_timeout(now, None, None, false), ms(100));
        assert_eq!(poll_timeout(now, Some(now + ms(38)), None, false), ms(38));
        assert_eq!(
            poll_timeout(now, Some(now + ms(82)), Some(now + ms(15)), false),
            ms(15)
        );
        assert_eq!(poll_timeout(now, Some(now + ms(200)), None, false), ms(100));
        assert_eq!(
            poll_timeout(now + ms(5), Some(now), None, false),
            Duration::ZERO
        );
        assert_eq!(poll_timeout(now, Some(now), None, true), ms(100));
        assert_eq!(poll_timeout(now, Some(now + ms(7)), Some(now), true), ms(7));
    }

    #[test]
    fn focus_reporting_is_independent_of_mouse_mode_and_preserves_defaults() {
        struct App(MouseTracking);
        impl Application for App {
            fn draw(&mut self, _: &mut Frame) {}
            fn finished(&self) -> bool {
                false
            }
            fn mouse_tracking(&self) -> MouseTracking {
                self.0
            }
        }
        for (mode, mouse, default_focus) in [
            (MouseTracking::Disabled, "", false),
            (MouseTracking::Buttons, "\x1b[?1000h\x1b[?1006h", false),
            (MouseTracking::Drag, "\x1b[?1002h\x1b[?1006h", true),
            (MouseTracking::Motion, "\x1b[?1003h\x1b[?1006h", true),
        ] {
            assert_eq!(App(mode).focus_reporting(), default_focus);
            for (focus, report) in [(false, ""), (true, "\x1b[?1004h")] {
                let mut bytes = Vec::new();
                input_reporting(&mut bytes, mode, focus).unwrap();
                assert_eq!(bytes, format!("{mouse}{report}").as_bytes());
            }
        }
    }

    #[test]
    fn cleanup_disables_all_mouse_and_focus_reports() {
        let mut bytes = Vec::new();
        execute!(&mut bytes, DisableMouseCapture, DisableFocusChange).unwrap();
        let output = String::from_utf8(bytes).unwrap();
        for mode in [1000, 1002, 1003, 1004, 1006] {
            assert!(output.contains(&format!("\x1b[?{mode}l")));
        }
    }
}
