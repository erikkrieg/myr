use super::*;
use crate::{
    Widget,
    actions::{Availability, Shortcut},
    commands::Command,
    event::{Event, KeyCode, KeyModifiers, WidgetEvent},
    focus::Kind,
    keys::{Binding, Key},
    layout::{self, PaneCatalog, PaneSpec, PaneWidgets, ScreenSession, ScreenSetup},
    render::{Size, Surface},
    terminal::{self, AppSession, Application},
    widget::{Outcome, View, WidgetRef},
};

const MAIN: PaneId = PaneId("main");
const SIDE: PaneId = PaneId("side");
const INFO: PaneId = PaneId("info");
const HELP: PaneId = PaneId("help");
const COMMANDS: PaneId = PaneId("commands");
const APP_INSPECT: Action = Action::Custom("myr.inspect");

#[derive(Default)]
struct Content {
    editing: bool,
    selections: usize,
    mouse: Vec<MouseEventKind>,
}

impl Widget for Content {
    type Settings = ();
    type Message = ();

    fn configure(&mut self, _: &()) {}

    fn captures_pointer(&self, _: MouseButton) -> bool {
        true
    }

    fn event(&mut self, event: WidgetEvent, _: std::time::Instant) -> Outcome<()> {
        if let WidgetEvent::Mouse(mouse) = event {
            self.mouse.push(mouse.kind);
            return Outcome::Handled;
        }
        Outcome::Ignored
    }

    fn render(&mut self, frame: &mut Frame, view: View) {
        frame.render_widget(Line::from("Body"), view.area);
    }

    fn context(&self, pane: PaneId) -> Option<Context> {
        self.editing.then_some(Context {
            pane,
            kind: Kind::Input,
            mode: Mode::Insert,
        })
    }

    fn bindings(&self, _: PaneId) -> Vec<Binding> {
        vec![Binding::new(
            vec![Key::char('x')],
            Action::Custom("local"),
            "Private label",
        )]
    }
}

impl PaneWidgets for Content {
    type Message = ();

    fn select(&mut self, _: PaneId) -> WidgetRef<'_, ()> {
        self.selections += 1;
        WidgetRef::retained(self, std::convert::identity)
    }

    fn action_availability(&self) -> impl Fn(Context, Action) -> Availability + 'static {
        |_, action| match action {
            Action::Save => Availability::Unavailable,
            _ => Availability::Available,
        }
    }
}

enum Draw {
    Standard,
    DirectRefresh,
    Cached,
    Exclusive,
}

struct App {
    ui: AppSession,
    screens: ScreenSession,
    content: Content,
    draw: Draw,
    calls: usize,
    action: Option<(Action, String)>,
    mouse_events: usize,
}

impl ConfiguredApplication for App {
    type Message = ();

    fn session(&self) -> &AppSession {
        &self.ui
    }
    fn state(&mut self) -> (&mut AppSession, &mut ScreenSession<impl Sized>) {
        self.calls += 1;
        (&mut self.ui, &mut self.screens)
    }
    fn controls(&mut self) -> PaneControls<'_, impl PaneWidgets<Message = ()>> {
        self.ui
            .screen_controls(&mut self.screens, "Private scope", &mut self.content)
    }
    fn render(&mut self, frame: &mut Frame) {
        match self.draw {
            Draw::Standard => {
                self.draw_screen(frame, &["Header".into()], |_, _, _, _| "Footer".into())
            }
            Draw::DirectRefresh | Draw::Cached => {
                let screen = self.prepare_screen(frame, 1, None);
                if matches!(self.draw, Draw::DirectRefresh) {
                    self.controls().refresh_with_input().unwrap();
                }
                self.draw_widgets(frame, screen.panes);
            }
            Draw::Exclusive => frame.render_widget(Line::from("Save As"), frame.area()),
        }
    }
    fn on_input(&mut self, event: WidgetEvent) -> bool {
        if matches!(&event, WidgetEvent::Mouse(_)) {
            self.mouse_events += 1;
        }
        matches!(self.draw, Draw::Exclusive) || self.widget_event(event)
    }
    fn on_action(&mut self, action: Action, _: usize) -> bool {
        if action != APP_INSPECT {
            return false;
        }
        self.action = Some((action, String::new()));
        true
    }
    fn on_command(&mut self, action: Action, argument: String) {
        self.action = Some((action, argument));
    }
    fn message(&mut self, _: ()) {
        unreachable!()
    }
}

impl App {
    fn new(value: Option<&str>) -> Self {
        let catalog = PaneCatalog::with_utilities(
            HELP,
            COMMANDS,
            [MAIN, SIDE, INFO].map(|id| PaneSpec::new(id, Kind::Display, Size::new(8, 3))),
        )
        .unwrap();
        let definition = layout::parse(
            "/private/location/app.myr",
            "pane main { title: 'Private title', border: true }
             pane info { focusable: false }
             screen home { floating: ['help', 'commands'] } [main side info] cols < 80 [main]",
        )
        .unwrap()
        .application(&catalog)
        .unwrap();
        let (mut ui, screens) = AppSession::start(definition, None, HELP, COMMANDS, |_, _| {
            let mut actions = ActionCatalog::configured(false);
            actions.entries.push(
                ActionDefinition::new(Action::Custom("shadowed"), "Host")
                    .shortcut(Shortcut::new(vec![Key::char('x')])),
            );
            actions
                .entries
                .push(ActionDefinition::new(Action::Save, "Private action").command("save"));
            ScreenSetup::standard(actions)
        })
        .unwrap();
        ui.inspector = configured(&mut ui.utilities, value);
        let mut app = Self {
            ui,
            screens,
            content: Content::default(),
            draw: Draw::Standard,
            calls: 0,
            action: None,
            mouse_events: 0,
        };
        app.initialize().unwrap();
        app
    }

    fn draw_at(&mut self, width: u16, height: u16) -> String {
        let mut surface = Surface::new(width, height);
        surface.draw(|frame| terminal::draw(self, frame));
        surface.text()
    }

    fn command(&mut self, name: &str) {
        for key in std::iter::once(KeyCode::Char(':'))
            .chain(name.chars().map(KeyCode::Char))
            .chain([KeyCode::Enter])
        {
            assert!(terminal::dispatch(self, Event::Key(key.into())));
            self.draw_at(100, 24);
        }
    }

    fn mouse(&mut self, kind: MouseEventKind, column: u16, row: u16) {
        terminal::dispatch(
            self,
            Event::Mouse(MouseEvent {
                kind,
                column,
                row,
                modifiers: KeyModifiers::NONE,
            }),
        );
    }
}

#[test]
fn explicit_opt_in_toggles_from_commands_and_restores_the_origin() {
    for value in [None, Some("0"), Some("true")] {
        let mut app = App::new(value);
        assert!(app.ui.inspector.is_none());
        let calls = app.calls;
        Surface::new(80, 24).draw(|frame| app.draw_inspector(frame));
        assert_eq!(app.calls, calls);
    }
    let mut disabled = App::new(None);
    assert!(
        !disabled
            .current_actions()
            .entries
            .iter()
            .any(|e| e.action == APP_INSPECT)
    );
    disabled.content.selections = 0;
    let expected = disabled.draw_at(100, 24);
    let mut app = App::new(Some("1"));
    app.content.selections = 0;
    let first = app.draw_at(100, 24);
    assert!(first.contains("Inspector"));
    assert!(first.contains(" 1/2 "), "{first}");
    assert_eq!(app.content.selections, disabled.content.selections);
    app.command("inspect");
    assert_eq!(app.draw_at(100, 24), expected);
    assert_eq!(app.ui.active_pane(&app.screens), MAIN);
    app.command("inspect 2");
    let second = app.draw_at(100, 24);
    assert!(second.contains(" 2/2 "), "{second}");
    assert!(second.contains("myr.inspect  :inspect"));
    assert!(!second.contains("hidden · closed float"), "{second}");
    app.command("inspect 1");
    assert!(app.draw_at(100, 24).contains("hidden · closed float"));
    assert_eq!(app.ui.error(), None);
}

#[test]
fn live_geometry_actions_and_modes_exclude_application_text_and_preserve_copies() {
    let mut app = App::new(Some("1"));
    let wide = app.draw_at(120, 60);
    for expected in [
        "main · Display",
        "120×60",
        "main  grid 40×58",
        "info  grid 40×58 @ 80,1 · passive",
        "border ApplicationPane",
        "local  x",
        "Footer",
    ] {
        assert!(wide.contains(expected), "{expected}\n{wide}");
    }
    for private in [
        "Private label",
        "Private action",
        "Private scope",
        "/private/",
        "shadowed",
        ":save",
    ] {
        assert!(!wide.contains(private), "{private}\n{wide}");
    }
    let narrow = app.draw_at(70, 32);
    assert!(narrow.contains("side  hidden · other grid"), "{narrow}");
    app.screens.input.clipboard().yank(MAIN, || None);
    assert_eq!(
        app.screens.input.clipboard().take_copy().as_deref(),
        Some("Body")
    );
    app.focus_pane(SIDE);
    assert!(app.draw_at(70, 32).contains("side  float"));
    app.content.editing = true;
    let editing = app.draw_at(70, 32);
    assert!(
        editing.contains("side · Input · PANE · INSERT"),
        "{editing}"
    );
    assert!(!editing.contains("local  x"));
    app.screens.focus.set_available(SIDE, false);
    assert!(app.draw_at(70, 32).contains("side  hidden · unavailable"));
    for width in [1, 11, 12, 40] {
        for height in 1..=10 {
            app.draw_at(width, height);
        }
    }
}

#[test]
fn inspector_fits_beside_the_focused_pane_in_a_standard_terminal() {
    let body = Rect::new(0, 1, 80, 23);
    for x in [0, 40] {
        let focused = Rect::new(x, 1, 40, 23);
        let panel = panel_area(body, Some(focused), Mode::Normal);
        assert_eq!(panel.width, 40);
        assert!(panel.intersection(focused).is_empty());
    }
}

#[test]
fn inspector_preserves_application_command_names_and_aliases() {
    let custom = Command::new("review", "Review", Action::Custom("inspect")).aliases(&["inspect"]);
    let mut app = App::new(Some("1"));
    app.screens.actions.entries.push(custom.into());
    assert!(app.draw_at(120, 40).contains(":myrInspect [N]"));
    app.screens.actions.entries.push(
        Command::new("myrInspect", "Trace", APP_INSPECT)
            .with_arguments()
            .into(),
    );
    assert!(app.draw_at(120, 40).contains(":myrInspector [N]"));
    app.command("myrInspect");
    assert_eq!(app.action.take(), Some((APP_INSPECT, String::new())));
    app.command("myrInspect ok");
    assert_eq!(app.action.take(), Some((APP_INSPECT, "ok".into())));
    assert!(app.draw_at(120, 40).contains("Inspector"));
    app.command("myrInspector");
    assert!(!app.draw_at(120, 40).contains("× Inspector"));
}

#[test]
fn a_host_action_keeps_its_arguments_and_the_panel_always_has_a_close_button() {
    let mut app = App::new(Some("1"));
    app.draw = Draw::DirectRefresh;
    let trace = Command::new("trace", "Trace", APP_INSPECT).with_arguments();
    app.screens.actions.entries.push(trace.into());
    assert!(app.draw_at(120, 40).contains(":inspect [N]"));
    app.command("trace sample");
    assert_eq!(app.action.take(), Some((APP_INSPECT, "sample".into())));
    app.screens.actions.entries.push(
        Command::new("inspect", "Host", Action::Custom("host"))
            .aliases(&["myrInspect", "myrInspector"])
            .into(),
    );
    let text = app.draw_at(70, 32);
    assert!(text.contains("× Inspector"));
    assert!(!text.contains("[N]"));
    app.mouse(MouseEventKind::Down(MouseButton::Left), 28, 1);
    assert!(!app.draw_at(70, 32).contains("× Inspector"));
}

#[test]
fn direct_refresh_and_cached_utilities_keep_the_inspector_command() {
    let mut app = App::new(Some("1"));
    for path in [Draw::DirectRefresh, Draw::Cached] {
        app.draw = path;
        let text = app.draw_at(100, 50);
        assert!(text.contains("main  grid 33×48"));
        assert!(text.contains("local  x"));
        app.command("inspect");
        assert!(!app.draw_at(100, 50).contains("Inspector"));
        assert_eq!(app.ui.active_pane(&app.screens), MAIN);
        app.command("inspect");
    }
}

#[test]
fn command_hints_follow_the_prompt_and_redact_path_like_identifiers() {
    let actions = ActionCatalog::new(vec![
        ActionDefinition::new(Action::Commands, "Commands")
            .shortcut(Shortcut::new(vec![Key::char(';')])),
        ActionDefinition::new(Action::Custom("/private/location"), "Private label")
            .shortcut(Shortcut::new(vec![Key::char('g'), Key::char('b')]))
            .command("browse"),
    ]);
    let theme = Theme::new(false);
    let line = action_line(
        &actions.entries[1],
        actions.hint_key(Action::Commands).as_deref(),
        theme,
    );
    assert_eq!(line.to_string(), "<id>  g b  ;browse  App");
    assert_eq!(line.spans[1].style, theme.style(Role::Keybind));
    let line = action_line(&actions.entries[1], None, theme);
    assert!(!line.to_string().contains(":browse"));
}

#[test]
fn an_exclusive_frame_has_neither_panel_nor_stale_hit_area() {
    let mut app = App::new(Some("1"));
    assert!(app.draw_at(70, 32).contains("Inspector"));
    let before = app.content.selections;
    app.draw = Draw::Exclusive;
    assert_eq!(app.draw_at(70, 32), "Save As");
    assert_eq!(before, app.content.selections);
    app.mouse(MouseEventKind::Down(MouseButton::Left), 50, 8);
    assert_eq!(app.mouse_events, 1);
    app.draw = Draw::Standard;
    assert!(app.draw_at(70, 32).contains("Inspector"));
}

#[test]
fn inspector_blocks_presses_and_wheels_but_preserves_outside_gestures() {
    use MouseEventKind::*;
    let mut app = App::new(Some("1"));
    app.draw_at(70, 32);
    let left = MouseButton::Left;
    for event in [Down(left), ScrollUp, ScrollDown, ScrollLeft, ScrollRight] {
        app.mouse(event, 50, 8);
    }
    app.mouse(Drag(left), 10, 8);
    app.mouse(Up(left), 10, 8);
    assert_eq!(app.mouse_events, 0);
    app.mouse(Down(left), 10, 8);
    assert!(app.screens.input.captured_pointer().is_some());
    app.mouse(Drag(left), 50, 8);
    app.mouse(Up(left), 50, 8);
    assert_eq!(app.content.mouse, [Down(left), Drag(left), Up(left)]);
    assert!(app.screens.input.captured_pointer().is_none());
    app.mouse(Down(left), 28, 1);
    assert!(!app.draw_at(70, 32).contains("Inspector"));
    app.mouse(Up(left), 28, 1);
    assert_eq!(app.mouse_events, 3);
}
