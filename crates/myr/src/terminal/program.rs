use super::{Application, run};
use crate::{
    focus::{Context, Kind, Mode, PaneId},
    keys::{Action, Dispatch, Keymap, Keys},
    theme::Theme,
    widget::Event,
};
use ratatui::Frame;
use std::{io, time::Instant};

/// A terminal program with Myr's application controls and automatic shutdown.
///
/// Implement just [`draw`](Self::draw) for a display. A program with a text
/// editor also reports its input [`mode`](Self::mode). For configured panes,
/// use `ConfiguredApplication` with `layout-config`. For custom event handling,
/// implement [`Application`] directly.
///
/// ```no_run
/// use myr::{render::{Frame, Paragraph}, terminal::Program};
///
/// struct Hello;
/// impl Program for Hello {
///     fn draw(&mut self, frame: &mut Frame) {
///         frame.render_widget(Paragraph::new("Hello, Myr!"), frame.area());
///     }
/// }
/// # fn main() -> std::io::Result<()> {
/// Hello.run()
/// # }
/// ```
pub trait Program {
    /// Paint the current frame.
    fn draw(&mut self, frame: &mut Frame);

    /// Optional interactive timings. See [`Application::perf_observer`].
    fn perf_observer(&mut self) -> Option<&mut dyn crate::perf::Observer> {
        None
    }

    /// Current input mode, sampled before matching each key.
    fn mode(&self) -> Mode {
        Mode::Normal
    }

    /// Background and styles for this program.
    fn theme(&self) -> Theme {
        Theme::new(std::env::var_os("NO_COLOR").is_none())
    }

    /// Handle an unbound key, paste or mapped action. Returning [`Action::QUIT`]
    /// or [`Action::SaveClose`] requests a guarded exit. Return `SaveClose` only
    /// after saving successfully. Other results keep the program running.
    fn update(&mut self, _event: Event, _now: Instant) -> Option<Action> {
        None
    }

    /// Return false to keep the program running, for example while a
    /// confirmation is open. Ctrl-C follows the same policy as normal quit.
    fn quit_requested(&mut self) -> bool {
        true
    }

    /// Run this program with the standard application controls.
    fn run(&mut self) -> io::Result<()>
    where
        Self: Sized,
    {
        self.run_with(Keymap::default())
    }

    /// Run with an explicit map. Use [`Keymap::application`] to override
    /// individual defaults or [`Keymap::new`] to replace the entire map.
    fn run_with(&mut self, map: Keymap) -> io::Result<()>
    where
        Self: Sized,
    {
        run(&mut Session::new(self, map))
    }
}

struct Session<'a, P> {
    program: &'a mut P,
    keys: Keys,
    map: Keymap,
    finished: bool,
}

impl<'a, P: Program> Session<'a, P> {
    fn new(program: &'a mut P, map: Keymap) -> Self {
        Self {
            program,
            map,
            keys: Keys::default(),
            finished: false,
        }
    }
}

impl<P: Program> Application for Session<'_, P> {
    fn draw(&mut self, frame: &mut Frame) {
        self.program.draw(frame);
    }

    fn perf_observer(&mut self) -> Option<&mut dyn crate::perf::Observer> {
        self.program.perf_observer()
    }

    fn theme(&self) -> Theme {
        self.program.theme()
    }

    fn input(&mut self, event: Event) -> bool {
        let now = Instant::now();
        let input = match event {
            Event::Key(key) => {
                let context = Context {
                    pane: PaneId("main"),
                    kind: Kind::Display,
                    mode: self.program.mode(),
                };
                match self.keys.feed(&self.map, context, key, now) {
                    Dispatch::Pending => return true,
                    Dispatch::Action(action, count) => Event::Action(action, count.unwrap_or(1)),
                    Dispatch::Text(_) | Dispatch::Ignored => Event::Key(key),
                }
            }
            Event::Paste(_) => event,
            _ => return false,
        };
        let request = match input {
            Event::Action(Action::QUIT, _) => Some(Action::QUIT),
            event => self.program.update(event, now),
        };
        if matches!(request, Some(Action::QUIT | Action::SaveClose)) {
            self.finished = self.program.quit_requested();
        }
        true
    }

    fn finished(&self) -> bool {
        self.finished
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::event::{Event as TerminalEvent, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
    use crate::{
        keys::{Binding, Key},
        terminal::dispatch,
    };

    struct Hello;
    impl Program for Hello {
        fn draw(&mut self, _: &mut Frame) {}
    }

    fn key(c: char) -> TerminalEvent {
        TerminalEvent::Key(KeyCode::Char(c).into())
    }
    fn interrupt() -> TerminalEvent {
        TerminalEvent::Key(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL))
    }

    #[test]
    fn draw_only_programs_quit_without_any_host_bindings_or_exit_state() {
        for event in [key('q'), interrupt()] {
            let mut hello = Hello;
            let mut app = Session::new(&mut hello, Keymap::default());
            for other in [
                key('Q'),
                TerminalEvent::Paste("q".into()),
                TerminalEvent::Key(KeyEvent::new(KeyCode::Char('q'), KeyModifiers::ALT)),
                TerminalEvent::Key(KeyEvent::new(KeyCode::Char('q'), KeyModifiers::CONTROL)),
                TerminalEvent::Key(KeyEvent::new_with_kind(
                    KeyCode::Char('q'),
                    KeyModifiers::NONE,
                    KeyEventKind::Release,
                )),
            ] {
                dispatch(&mut app, other);
                assert!(!app.finished());
            }
            dispatch(&mut app, event);
            assert!(app.finished());
        }
    }

    struct Editor {
        mode: Mode,
        blocked: bool,
        requests: usize,
        events: Vec<Event>,
    }
    impl Editor {
        fn new(mode: Mode) -> Self {
            Self {
                mode,
                blocked: false,
                requests: 0,
                events: vec![],
            }
        }
    }
    impl Program for Editor {
        fn draw(&mut self, _: &mut Frame) {}
        fn mode(&self) -> Mode {
            self.mode
        }
        fn update(&mut self, event: Event, _: Instant) -> Option<Action> {
            self.events.push(event);
            None
        }
        fn quit_requested(&mut self) -> bool {
            self.requests += 1;
            !self.blocked
        }
    }

    #[test]
    fn only_navigation_q_requests_quit_and_interrupt_respects_the_same_guard() {
        let mut editor = Editor::new(Mode::Normal);
        editor.blocked = true;
        let mut app = Session::new(&mut editor, Keymap::default());
        for mode in [Mode::Insert, Mode::Filter, Mode::Command, Mode::Visual] {
            app.program.mode = mode;
            dispatch(&mut app, key('q'));
            assert!(
                matches!(app.program.events.pop(), Some(Event::Key(k)) if k.code == KeyCode::Char('q'))
            );
        }
        assert_eq!(app.program.requests, 0);
        for mode in [Mode::Pane, Mode::Normal] {
            app.program.mode = mode;
            dispatch(&mut app, key('q'));
        }
        assert_eq!(app.program.requests, 2);
        app.program.mode = Mode::Insert;
        dispatch(&mut app, interrupt());
        assert!(!app.finished());
        assert_eq!(app.program.requests, 3);
        assert!(app.program.events.is_empty());
        app.program.blocked = false;
        dispatch(&mut app, interrupt());
        assert!(app.finished());
    }

    #[test]
    fn an_explicit_sequence_shadows_quit_and_a_custom_map_can_replace_both_keys() {
        let mut editor = Editor::new(Mode::Normal);
        let map = Keymap::application(vec![Binding::new(
            vec![Key::char('q'), Key::char('q')],
            Action::Help,
            "Help",
        )])
        .unwrap();
        let mut app = Session::new(&mut editor, map);
        dispatch(&mut app, key('q'));
        assert!(app.program.events.is_empty());
        dispatch(&mut app, key('q'));
        assert!(matches!(
            app.program.events.as_slice(),
            [Event::Action(Action::Help, 1)]
        ));
        assert!(!app.finished());
        dispatch(&mut app, interrupt());
        assert!(app.finished());

        let map = Keymap::new(vec![Binding::new(
            vec![Key::char('x')],
            Action::QUIT,
            "Quit",
        )])
        .unwrap();
        let mut app = Session::new(&mut editor, map);
        dispatch(&mut app, key('q'));
        dispatch(&mut app, interrupt());
        assert!(!app.finished());
        dispatch(&mut app, key('x'));
        assert!(app.finished());
    }
}
