use crossterm::{
    SynchronizedUpdate,
    cursor::{Hide, Show},
    event::{self, DisableBracketedPaste, DisableMouseCapture, EnableBracketedPaste, Event},
    execute,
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

mod panic;
pub use panic::{BackgroundOutcome, capture_background_unwind};

static ACTIVE: AtomicBool = AtomicBool::new(false);

/// State updates return whether the frame changed; idle polling never redraws.
pub trait Application {
    /// Shared configuration and framework interactions, when the app uses layouts.
    #[cfg(feature = "layout-config")]
    fn configuration(&mut self) -> Option<crate::layout::ConfigView<'_>> {
        None
    }
    fn draw(&mut self, frame: &mut Frame);
    fn event(&mut self, event: Event) -> bool;
    /// An unconsumed host action resolved while a framework pane owns focus.
    /// Route intent directly; do not replay its raw key into an underlying widget.
    fn action(&mut self, _action: crate::keys::Action, _count: usize) -> bool {
        false
    }
    fn tick(&mut self, _now: Instant) -> bool {
        false
    }
    fn finished(&self) -> bool;
    /// The runner paints the screen background before `draw`; return the active theme.
    fn theme(&self) -> crate::theme::Theme {
        crate::theme::Theme::new(std::env::var_os("NO_COLOR").is_none())
    }
    fn take_terminal_command(&mut self) -> Option<Command> {
        None
    }
    fn terminal_command_finished(&mut self, _result: io::Result<ExitStatus>) {}
    fn take_editor_request(&mut self) -> Option<crate::editor::Request> {
        None
    }
    fn editor_finished(&mut self, _result: io::Result<ExitStatus>) {}
    fn editor_notice(&mut self, _message: &str) {}
    /// Enable click/wheel reports. Native terminal selection then needs its override modifier.
    fn capture_mouse(&self) -> bool {
        false
    }
}

struct Session {
    signals: Vec<signal_hook::SigId>,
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
        Print("\x1b[?1007r"),
        LeaveAlternateScreen,
        Show
    );
}
impl Drop for Session {
    fn drop(&mut self) {
        restore();
        for id in &self.signals {
            signal_hook::low_level::unregister(*id);
        }
    }
}

pub fn run(app: &mut impl Application) -> io::Result<()> {
    if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
        return Err(io::Error::other("An interactive terminal is required"));
    }
    panic::install_hook();
    let terminate = Arc::new(AtomicBool::new(false));
    let mut session = Session { signals: vec![] };
    let interrupted = Arc::new(AtomicBool::new(false));
    for (signal, flag) in [
        (signal_hook::consts::SIGINT, interrupted.clone()),
        (signal_hook::consts::SIGTERM, terminate.clone()),
    ] {
        session
            .signals
            .push(signal_hook::flag::register(signal, flag)?);
    }
    enter(app.capture_mouse())?;
    let mut terminal = Terminal::new(CrosstermBackend::new(io::stdout()))?;
    terminal.clear()?;
    let mut dirty = true;
    let mut pending = None;
    let mut editor: Option<crate::editor::Job> = None;
    while !app.finished()
        && !terminate.load(Ordering::Relaxed)
        && !interrupted.load(Ordering::Relaxed)
    {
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
        if editor.is_none()
            && pending.is_none()
            && let Some(request) = app.take_editor_request()
        {
            match crate::editor::Job::start(request) {
                Ok(job) => editor = Some(job),
                Err(error) => app.editor_finished(Err(error)),
            }
        }
        if let Some((mut command, is_editor)) = pending
            .take()
            .or_else(|| app.take_terminal_command().map(|c| (c, false)))
        {
            restore();
            let result = run_command(&mut command, &terminate);
            interrupted.store(false, Ordering::Relaxed);
            if terminate.load(Ordering::Relaxed) {
                break;
            }
            enter(app.capture_mouse())?;
            terminal.clear()?;
            if is_editor {
                app.editor_finished(result);
            } else {
                app.terminal_command_finished(result);
            }
            dirty = true;
        }
        if dirty {
            io::stdout().sync_update(|_| terminal.draw(|f| draw(app, f)))??;
        }
        dirty = false;
        let starting_editor = editor.as_ref().is_some_and(|job| !job.opened());
        if starting_editor {
            std::thread::sleep(Duration::from_millis(30));
        }
        if !starting_editor && event::poll(Duration::from_millis(100))? {
            let deadline = Instant::now() + Duration::from_millis(8);
            loop {
                let event = event::read()?;
                dirty |= matches!(event, Event::Resize(..));
                dirty |= dispatch(app, event);
                pending = app.take_terminal_command().map(|c| (c, false));
                if editor.is_none()
                    && pending.is_none()
                    && let Some(request) = app.take_editor_request()
                {
                    match crate::editor::Job::start(request) {
                        Ok(job) => editor = Some(job),
                        Err(error) => app.editor_finished(Err(error)),
                    }
                }
                if editor.is_some()
                    || pending.is_some()
                    || app.finished()
                    || Instant::now() >= deadline
                    || !event::poll(Duration::ZERO)?
                {
                    break;
                }
            }
        }
        dirty |= app.tick(Instant::now());
    }
    drop(editor);
    drop(session);
    Ok(())
}

/// Render the app and its framework-managed panes through the same terminal path.
pub fn draw(app: &mut impl Application, frame: &mut Frame) {
    let theme = app.theme();
    #[cfg(feature = "layout-config")]
    let theme = app.configuration().map_or(theme, |mut view| {
        view.terminal = frame.area().as_size();
        view.sync();
        view.session.theme()
    });
    theme.background(frame, frame.area());
    app.draw(frame);
}

/// Framework panes consume their input before it reaches application widgets.
pub fn dispatch(app: &mut impl Application, event: Event) -> bool {
    #[cfg(feature = "layout-config")]
    if let Some(result) = app.configuration().and_then(|mut view| view.event(&event)) {
        use crate::interaction::InputResult;
        match result {
            InputResult::Action(action, count) => {
                let changed = app.action(action, count);
                if let Some(mut view) = app.configuration() {
                    view.sync();
                }
                return changed;
            }
            InputResult::Focus(_, _) => (),
            InputResult::Message(never) => match never {},
            InputResult::Handled | InputResult::Ignored => return true,
        }
    }
    let changed = app.event(event);
    #[cfg(feature = "layout-config")]
    if let Some(mut view) = app.configuration() {
        view.sync();
    }
    changed
}

fn enter(mouse: bool) -> io::Result<()> {
    ACTIVE.store(true, Ordering::Relaxed);
    // Alternate-scroll key synthesis would turn touchpad movements into navigation.
    execute!(
        io::stdout(),
        Print("\x1b[?1007s"),
        EnterAlternateScreen,
        Print("\x1b[?1007l"),
        DisableMouseCapture,
        EnableBracketedPaste,
        Hide
    )?;
    if mouse {
        execute!(io::stdout(), Print("\x1b[?1000h\x1b[?1006h"))?;
    }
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
