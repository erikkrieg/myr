use super::*;
#[cfg(feature = "layout-config")]
use myr::layout::{ConfigSession, ConfigView};
use myr::{
    Widget,
    crossterm::event::{Event as TerminalEvent, MouseButton, MouseEvent, MouseEventKind},
    interaction::{InputDispatcher, InputResult},
    keys::Keymap,
    layout::{self, PaneCatalog, PaneSpec, ResolvedScreen},
    pane::PaneHost,
    ratatui::{Frame, layout::Size},
    terminal::{self, Application},
    widget::{Event, Outcome, View, WidgetRef},
};

const CANVAS: PaneId = PaneId("canvas");
const TOOLS: PaneId = PaneId("tools");
const POPUP: PaneId = PaneId("popup");

#[derive(Debug, Clone, PartialEq, Eq)]
enum Mark {
    Mouse(MouseEvent),
    Cancel(MouseButton),
}
struct Canvas {
    capture: bool,
    accept: bool,
}
impl Widget for Canvas {
    type Settings = ();
    type Message = Mark;
    fn configure(&mut self, _: &()) {}
    fn render(&mut self, _: &mut Frame, _: View) {}
    fn captures_pointer(&self, _: MouseButton) -> bool {
        self.capture
    }
    fn event(&mut self, event: Event, _: Instant) -> Outcome<Mark> {
        match event {
            Event::Mouse(mouse) if self.accept => Outcome::Message(Mark::Mouse(mouse)),
            Event::PointerCancelled(button) => Outcome::Message(Mark::Cancel(button)),
            _ => Outcome::Ignored,
        }
    }
}
#[cfg_attr(feature = "derive", derive(myr::Widget))]
struct Wrapper {
    #[cfg_attr(feature = "derive", widget)]
    canvas: Canvas,
}
#[cfg(not(feature = "derive"))]
impl Widget for Wrapper {
    type Settings = ();
    type Message = Mark;
    fn configure(&mut self, _: &()) {}
    fn render(&mut self, _: &mut Frame, _: View) {}
    fn captures_pointer(&self, button: MouseButton) -> bool {
        self.canvas.captures_pointer(button)
    }
    fn event(&mut self, event: Event, now: Instant) -> Outcome<Mark> {
        self.canvas.event(event, now)
    }
}
struct App {
    #[cfg(feature = "layout-config")]
    session: ConfigSession,
    screen: ResolvedScreen,
    host: PaneHost<()>,
    focus: Focus,
    input: InputDispatcher,
    widgets: [Wrapper; 3],
    messages: Vec<(PaneId, Mark)>,
    quit: bool,
    suspend: bool,
}
impl App {
    fn new() -> Self {
        let catalog = PaneCatalog::new(
            [CANVAS, TOOLS, POPUP]
                .map(|id| PaneSpec {
                    name: id.0.to_owned().into(),
                    id,
                    kind: Kind::Display,
                    minimum: Size::new(1, 1),
                    widget: Default::default(),
                    defaults: Default::default(),
                })
                .into(),
        )
        .unwrap();
        #[cfg(feature = "layout-config")]
        let definition = layout::parse(
            "app.myr",
            "screen test {floating:['popup']} [canvas tools] cols < 40 [tools]",
        )
        .unwrap()
        .application(&catalog)
        .unwrap();
        #[cfg(not(feature = "layout-config"))]
        let definition = {
            use layout::{ApplicationDefinition, GridSpec, LayoutSpec, ScreenSpec};
            let grid = GridSpec::rows(&[&["canvas", "tools"]]);
            let screen = ScreenSpec::new("test", LayoutSpec::new(grid)).with_floating(&["popup"]);
            ApplicationDefinition::new(catalog, vec![screen])
        };
        let configuration = definition.resolve(&Default::default()).unwrap();
        let screen = configuration.screen("test").unwrap().clone();
        let mut focus = Focus::new(screen.layout().panes(), CANVAS).unwrap();
        let mut host = PaneHost::default();
        host.arrange(
            screen.layout(),
            Size::new(80, 24),
            Rect::new(0, 0, 80, 24),
            &mut focus,
        )
        .unwrap();
        Self {
            #[cfg(feature = "layout-config")]
            session: ConfigSession::new(definition, configuration, None, false),
            screen,
            focus,
            host,
            input: InputDispatcher::new(
                Keymap::new(Keymap::defaults([
                    myr::keys::DefaultBindings::Common,
                    myr::keys::DefaultBindings::PaneNavigation,
                ]))
                .unwrap(),
            ),
            widgets: std::array::from_fn(|_| Wrapper {
                canvas: Canvas {
                    capture: true,
                    accept: true,
                },
            }),
            messages: vec![],
            quit: false,
            suspend: false,
        }
    }
    fn index(pane: PaneId) -> usize {
        [CANVAS, TOOLS, POPUP]
            .iter()
            .position(|id| *id == pane)
            .unwrap()
    }
    fn send(&mut self, event: Event) -> bool {
        let pane = self.host.focus(&self.focus).context().pane;
        #[cfg(feature = "layout-config")]
        let result = self
            .session
            .input(&mut self.input, &mut self.host, &mut self.focus)
            .event(event, Instant::now(), |id| {
                WidgetRef::retained(&mut self.widgets[Self::index(id)], std::convert::identity)
            })
            .unwrap();
        #[cfg(not(feature = "layout-config"))]
        let result = self
            .input
            .event(
                &mut self.host,
                &mut self.focus,
                &mut WidgetRef::retained(
                    &mut self.widgets[Self::index(pane)],
                    std::convert::identity,
                ),
                event,
                Instant::now(),
            )
            .unwrap();
        match result {
            InputResult::Message(mark) => self.messages.push((pane, mark)),
            InputResult::Focus(id, mouse) => {
                assert!(self.host.open(
                    id,
                    self.screen.layout(),
                    Size::new(80, 24),
                    &mut self.focus
                ));
                self.send(Event::Mouse(mouse));
            }
            _ => (),
        }
        true
    }
    fn mouse(&mut self, kind: MouseEventKind, x: u16, y: u16) {
        terminal::dispatch(
            self,
            TerminalEvent::Mouse(MouseEvent {
                kind,
                column: x,
                row: y,
                modifiers: KeyModifiers::NONE,
            }),
        );
    }
}
impl Application for App {
    #[cfg(feature = "layout-config")]
    fn configuration(&mut self) -> Option<ConfigView<'_>> {
        Some(ConfigView {
            session: &mut self.session,
            screen: &self.screen,
            host: &mut self.host,
            focus: &mut self.focus,
            terminal: Size::new(80, 24),
            input: &mut self.input,
        })
    }
    fn draw(&mut self, frame: &mut Frame) {
        let moves = self
            .messages
            .iter()
            .filter(|(_, m)| {
                matches!(
                    m,
                    Mark::Mouse(MouseEvent {
                        kind: MouseEventKind::Drag(_),
                        ..
                    })
                )
            })
            .count();
        let releases = self
            .messages
            .iter()
            .filter(|(_, m)| {
                matches!(
                    m,
                    Mark::Mouse(MouseEvent {
                        kind: MouseEventKind::Up(_),
                        ..
                    })
                )
            })
            .count();
        let cancels = self
            .messages
            .iter()
            .filter(|(_, m)| matches!(m, Mark::Cancel(_)))
            .count();
        frame.render_widget(
            myr::ratatui::widgets::Paragraph::new(format!(
                "pointer fixture\nmoves {moves} releases {releases} cancels {cancels}"
            )),
            frame.area(),
        );
    }
    fn event(&mut self, event: TerminalEvent) -> bool {
        match event {
            TerminalEvent::Key(key)
                if key.code == KeyCode::Char('c')
                    && key.modifiers.contains(KeyModifiers::CONTROL) =>
            {
                self.quit = true;
                true
            }
            TerminalEvent::Key(key) if key.code == KeyCode::Char('s') => {
                self.suspend = true;
                true
            }
            TerminalEvent::Mouse(mouse) => self.send(Event::Mouse(mouse)),
            TerminalEvent::Key(key) => self.send(Event::Key(key)),
            _ => false,
        }
    }
    fn pointer_cancelled(&mut self, pane: PaneId, button: MouseButton) -> bool {
        assert!(self.input.captured_pointer().is_none());
        if let Outcome::Message(mark) =
            self.widgets[Self::index(pane)].event(Event::PointerCancelled(button), Instant::now())
        {
            self.messages.push((pane, mark));
        }
        true
    }
    fn mouse_tracking(&self) -> terminal::MouseTracking {
        terminal::MouseTracking::Drag
    }
    fn take_terminal_command(&mut self) -> Option<std::process::Command> {
        if !std::mem::take(&mut self.suspend) {
            return None;
        }
        let mut command = std::process::Command::new("sh");
        command.args(["-c", "printf POINTER_SUSPEND"]);
        Some(command)
    }
    fn finished(&self) -> bool {
        self.quit
    }
}

#[test]
fn pointer_capture_delivers_outside_drag_and_matching_release_once() {
    for button in [MouseButton::Left, MouseButton::Right, MouseButton::Middle] {
        let mut app = App::new();
        app.mouse(MouseEventKind::Down(button), 2, 2);
        assert_eq!(app.input.captured_pointer(), Some((CANVAS, button)));
        app.mouse(MouseEventKind::Drag(button), 70, 3);
        assert_eq!(app.focus.context().pane, CANVAS);
        let other_button = if button == MouseButton::Right {
            MouseButton::Left
        } else {
            MouseButton::Right
        };
        app.mouse(MouseEventKind::Up(other_button), 70, 3);
        assert_eq!(app.messages.len(), 2);
        assert!(app.input.captured_pointer().is_some());
        app.mouse(MouseEventKind::Up(button), 90, 30);
        assert!(app.input.captured_pointer().is_none());
        assert_eq!(app.messages.len(), 3);
        assert!(app.messages.iter().all(|(pane, _)| *pane == CANVAS));
        assert!(matches!(
            app.messages[2].1,
            Mark::Mouse(MouseEvent {
                kind: MouseEventKind::Up(_),
                column: 90,
                row: 30,
                ..
            })
        ));
        app.mouse(MouseEventKind::Drag(button), 70, 3);
        assert_eq!(app.messages.len(), 3);
    }
}

#[test]
fn pointer_capture_requires_opt_in_and_an_accepted_press() {
    for (capture, accept) in [(false, true), (true, false)] {
        let mut app = App::new();
        app.widgets[0].canvas = Canvas { capture, accept };
        app.mouse(MouseEventKind::Down(MouseButton::Left), 2, 2);
        assert!(app.input.captured_pointer().is_none());
        let count = app.messages.len();
        app.mouse(MouseEventKind::Drag(MouseButton::Left), 70, 3);
        assert_eq!(app.messages.len(), count);
    }
    let mut app = App::new();
    app.focus.set_mode(Mode::Pane);
    app.mouse(MouseEventKind::Down(MouseButton::Left), 2, 2);
    assert_eq!(app.focus.context().mode, Mode::Normal);
    assert!(app.input.captured_pointer().is_some());
    assert_eq!(app.messages.len(), 1);

    let mut app = App::new();
    #[cfg(feature = "layout-config")]
    {
        app.session
            .invoke(Action::Custom("navigationKeys"), "hl")
            .unwrap();
        let profile = app.session.take_update().unwrap();
        app.session.publish(profile);
    }
    #[cfg(not(feature = "layout-config"))]
    app.input
        .configure_navigation(myr::focus::NavigationKeys::Hl, true, &mut app.focus);
    app.focus.set_mode(Mode::Pane);
    app.mouse(MouseEventKind::Down(MouseButton::Left), 2, 2);
    assert!(app.input.captured_pointer().is_none());
    assert!(app.messages.is_empty());
}

#[cfg(feature = "layout-config")]
#[test]
fn pointer_interruption_notifies_original_widget_before_new_input() {
    for event in [
        TerminalEvent::Key(KeyCode::Esc.into()),
        TerminalEvent::Key(KeyCode::Tab.into()),
        TerminalEvent::Resize(40, 20),
        TerminalEvent::FocusLost,
        TerminalEvent::Paste("x".into()),
    ] {
        let mut app = App::new();
        app.mouse(MouseEventKind::Down(MouseButton::Left), 2, 2);
        terminal::dispatch(&mut app, event);
        assert!(app.input.captured_pointer().is_none());
        assert_eq!(app.messages[1], (CANVAS, Mark::Cancel(MouseButton::Left)));
    }
    let mut app = App::new();
    app.mouse(MouseEventKind::Down(MouseButton::Left), 2, 2);
    app.mouse(MouseEventKind::Down(MouseButton::Right), 70, 3);
    assert_eq!(app.messages[1], (CANVAS, Mark::Cancel(MouseButton::Left)));
    assert_eq!(
        app.input.captured_pointer(),
        Some((TOOLS, MouseButton::Right))
    );
    assert_eq!(app.messages[2].0, TOOLS);
}

#[cfg(feature = "layout-config")]
#[test]
fn pointer_capture_cancels_when_focus_layout_or_floating_scope_changes() {
    for change in 0..5 {
        let mut app = App::new();
        app.mouse(MouseEventKind::Down(MouseButton::Left), 2, 2);
        match change {
            0 => {
                app.focus.focus(TOOLS);
            }
            1 => {
                app.host.open(
                    POPUP,
                    app.screen.layout(),
                    Size::new(80, 24),
                    &mut app.focus,
                );
            }
            2 => {
                app.focus.set_mode(Mode::Pane);
            }
            _ => {
                let source = if change == 3 {
                    "pane canvas {focusable:false}"
                } else {
                    "screen test [tools]"
                };
                let catalog = PaneCatalog::new(
                    [CANVAS, TOOLS, POPUP]
                        .map(|id| PaneSpec {
                            name: id.0.to_owned().into(),
                            id,
                            kind: Kind::Display,
                            minimum: Size::new(1, 1),
                            widget: Default::default(),
                            defaults: Default::default(),
                        })
                        .into(),
                )
                .unwrap();
                let definition = layout::parse("app.myr", "screen test [canvas tools]")
                    .unwrap()
                    .application(&catalog)
                    .unwrap();
                let config = definition
                    .resolve(&layout::parse("user.myr", source).unwrap().overrides)
                    .unwrap();
                app.screen = config.screen("test").unwrap().clone();
                // Leave old focus intact to exercise the runtime's layout validity check.
            }
        }
        app.mouse(MouseEventKind::Drag(MouseButton::Left), 70, 3);
        assert!(app.input.captured_pointer().is_none());
        assert_eq!(
            app.messages,
            vec![
                (
                    CANVAS,
                    Mark::Mouse(MouseEvent {
                        kind: MouseEventKind::Down(MouseButton::Left),
                        column: 2,
                        row: 2,
                        modifiers: KeyModifiers::NONE
                    })
                ),
                (CANVAS, Mark::Cancel(MouseButton::Left))
            ]
        );
    }
}

#[test]
fn pointer_capture_is_scoped_to_float_and_explicit_cancellation_preserves_messages() {
    let mut app = App::new();
    app.host.open(
        POPUP,
        app.screen.layout(),
        Size::new(80, 24),
        &mut app.focus,
    );
    app.host
        .focus_mut(&mut app.focus)
        .set_area(POPUP, Rect::new(10, 5, 20, 10));
    app.mouse(MouseEventKind::Down(MouseButton::Left), 2, 2);
    assert!(app.messages.is_empty());
    app.mouse(MouseEventKind::Down(MouseButton::Left), 12, 6);
    app.mouse(MouseEventKind::Drag(MouseButton::Left), 70, 3);
    assert_eq!(
        app.input.captured_pointer(),
        Some((POPUP, MouseButton::Left))
    );
    assert!(app.messages.iter().all(|(id, _)| *id == POPUP));
    #[cfg(feature = "layout-config")]
    {
        let result = app
            .session
            .input(&mut app.input, &mut app.host, &mut app.focus)
            .cancel_pointer(Instant::now(), |id| {
                assert_eq!(id, POPUP);
                &mut app.widgets[2]
            });
        assert_eq!(
            result,
            Some(Outcome::Message(Mark::Cancel(MouseButton::Left)))
        );
    }
    #[cfg(not(feature = "layout-config"))]
    {
        let (pane, button) = app.input.take_pointer_capture().unwrap();
        assert!(app.pointer_cancelled(pane, button));
        let expected = (POPUP, Mark::Cancel(MouseButton::Left));
        assert_eq!(app.messages.last(), Some(&expected));
    }
    assert!(app.input.captured_pointer().is_none());
}

#[cfg(feature = "layout-config")]
#[test]
#[ignore = "PTY fixture; run through just test-ui pointer"]
fn pointer_terminal_fixture() {
    terminal::run(&mut App::new()).unwrap();
}
