use super::*;
use crate::{
    focus::NavigationKeys,
    layout::{Configuration, Options, ScreenSession, ScreenSetup, WidgetSettings},
    terminal::{AppSession, ConfiguredApplication, Reloadable},
};

struct Demo {
    ui: AppSession,
    state: ScreenSession,
    widgets: Widgets,
    message: Option<(PaneId, usize)>,
    action: Option<(Action, usize)>,
    invocation: Option<(Action, String)>,
    error: Option<String>,
}

fn demo_keys() -> Keymap {
    Keymap::default()
        .with_defaults([DefaultBindings::Common, DefaultBindings::PaneNavigation])
        .unwrap()
}

impl Reloadable for Demo {
    fn reconfigure(&mut self, candidate: &Configuration) -> Result<(), String> {
        let actions = self.state.actions.clone();
        self.ui.reload_screen(
            &mut self.state,
            candidate,
            |_, _| Ok(ScreenSetup::new(actions, demo_keys())),
            &mut self.widgets,
        )
    }
}

impl Demo {
    fn new() -> Self {
        let app = App::new();
        let mut ui = AppSession::new(app.runtime, HELP, COMMANDS, LIST).unwrap();
        ui.host = app.host;
        let mut demo = Self {
            ui,
            state: ScreenSession::standalone(
                &app.screen,
                ScreenSetup::new(app.actions, demo_keys()).focus(LIST),
            )
            .unwrap(),
            widgets: app.widgets,
            message: None,
            action: None,
            invocation: None,
            error: None,
        };
        Surface::new(100, 30).draw(|frame| terminal::draw(&mut demo, frame));
        demo
    }
}

impl ConfiguredApplication for Demo {
    type Message = (PaneId, usize);

    fn session(&self) -> &AppSession {
        &self.ui
    }

    fn controls(&mut self) -> PaneControls<'_, impl PaneWidgets<Message = Self::Message>> {
        self.ui.visit(&mut self.state, "Home", &mut self.widgets)
    }

    fn render(&mut self, frame: &mut Frame) {
        assert_eq!(self.ui.size(), frame.area().as_size());
        let panes = self.ui.host.prepare(
            &self.state.screen,
            self.ui.size(),
            frame.area(),
            &mut self.state.focus,
        );
        assert_eq!(panes.fixed_targets().len(), 2);
    }

    fn message(&mut self, message: Self::Message) {
        self.message = Some(message);
    }

    fn set_error(&mut self, error: Option<String>) {
        self.error = error;
    }

    fn on_action(&mut self, action: Action, count: usize) -> bool {
        if action != OPEN {
            return false;
        }
        self.action = Some((action, count));
        true
    }

    fn on_command(&mut self, action: Action, argument: String) {
        self.invocation = Some((action, argument));
    }
}

#[test]
fn runner_uses_session_theme_size_and_mode_aware_quit() {
    let mut demo = Demo::new();
    assert_eq!(demo.theme(), demo.ui.runtime.session().theme());
    assert_eq!(demo.mouse_tracking(), terminal::MouseTracking::Buttons);
    terminal::dispatch(&mut demo, TerminalEvent::Resize(80, 24));
    assert_eq!(demo.configuration().unwrap().terminal, Size::new(80, 24));

    let quit = TerminalEvent::Key(KeyCode::Char('q').into());
    demo.widgets.list.text = true;
    terminal::dispatch(&mut demo, quit.clone());
    assert!(!demo.finished());
    demo.widgets.list.text = false;
    demo.state.focus.set_mode(Mode::Normal);
    assert!(terminal::dispatch(&mut demo, quit));
    assert!(demo.finished());

    let mut demo = Demo::new();
    demo.widgets.list.text = true;
    terminal::dispatch(
        &mut demo,
        TerminalEvent::Key(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL)),
    );
    assert!(demo.finished());
}

#[test]
fn click_palette_and_framework_actions_share_one_dispatcher() {
    let mut demo = Demo::new();
    assert!(
        demo.current_actions()
            .entries
            .iter()
            .any(|entry| entry.action == OPEN)
    );
    assert!(demo.input(press(74, MouseButton::Right)));
    assert!(
        !demo
            .current_actions()
            .entries
            .iter()
            .any(|entry| entry.action == OPEN)
    );
    assert_eq!(demo.message, Some((PREVIEW, 1)));
    assert_eq!(demo.widgets.preview.presses, [MouseButton::Right]);
    assert!(demo.input(Event::Action(MARK, 5)));
    assert_eq!(demo.message, Some((PREVIEW, 5)));
    assert!(demo.input(Event::Action(OPEN, 7)));
    assert_eq!(demo.action, Some((OPEN, 7)));
    assert!(demo.action(Action::Help, 1));
    assert_eq!(demo.controls().active(), HELP);
    assert!(demo.input(Event::Action(Action::Commands, 1)));
    assert!(demo.input(Event::Paste("mark".into())));
    assert!(demo.input(Event::Key(KeyCode::Enter.into())));
    assert_eq!(demo.message, Some((PREVIEW, 6)));
    demo.focus_pane(LIST);
    demo.input(Event::Key(KeyCode::Char(':').into()));
    demo.input(Event::Paste("open folder with spaces".into()));
    demo.input(Event::Key(KeyCode::Enter.into()));
    assert_eq!(demo.invocation, Some((OPEN, "folder with spaces".into())));
    assert_eq!(demo.controls().active(), LIST);
    assert!(demo.error.is_none());
    assert!(demo.action(Action::Custom("editPaneConfig"), 1));
    assert!(demo.error.is_some());
}

#[test]
fn editor_and_pointer_completions_return_to_the_origin() {
    let mut demo = Demo::new();
    demo.widgets.list.edit = true;
    assert!(demo.take_editor_request().is_some());
    demo.focus_pane(PREVIEW);
    demo.editor_finished(Err(std::io::Error::other("cancelled")));
    assert_eq!(demo.message, Some((LIST, 42)));
    assert!(demo.state.input.editor_owner().is_none());
    assert!(demo.pointer_cancelled(LIST, MouseButton::Left));
    assert_eq!(demo.message, Some((LIST, 17)));
    assert_eq!(demo.controls().active(), PREVIEW);
    demo.focus_pane(HELP);
    assert!(demo.take_editor_request().is_none());
}

#[test]
fn editing_defers_publication_but_reports_config_errors_immediately() {
    let mut demo = Demo::new();
    demo.widgets.list.text = true;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("invalid.myr");
    std::fs::write(&path, "screen home [missing]").unwrap();
    demo.ui.runtime = ConfigRuntime::load(App::definition(), Some(path), None, true).unwrap();
    assert!(demo.poll_config());
    assert!(demo.error.as_ref().unwrap().contains("invalid.myr"));

    demo.ui.runtime = ConfigRuntime::load(App::definition(), None, None, true).unwrap();
    demo.ui.runtime.navigation_command("escapeEnter").unwrap();
    assert!(!demo.poll_config());
    assert_eq!(
        demo.ui.runtime.configuration().app().navigation_keys.value,
        NavigationKeys::ShiftHjkl
    );
    assert_eq!(demo.widgets.list.configured, 0);

    demo.widgets.list.text = false;
    demo.state.focus.set_mode(Mode::Normal);
    assert!(demo.poll_config());
    assert!(demo.error.is_none());
    assert_eq!(
        demo.ui.runtime.configuration().app().navigation_keys.value,
        NavigationKeys::EscapeEnter
    );
    assert_eq!(demo.widgets.list.configured, 1);
    assert_eq!(demo.widgets.draft.configured, 1);
    assert!(!demo.poll_config());
}

#[test]
fn rejected_widget_settings_preserve_capture_and_published_state() {
    let mut demo = Demo::new();
    demo.widgets.list.capture = true;
    assert!(demo.input(press(10, MouseButton::Left)));
    let before = demo.theme();
    let mut def = App::definition();
    let mut specs = def.panes.iter().cloned().collect::<Vec<_>>();
    specs.iter_mut().find(|p| p.id == PREVIEW).unwrap().widget =
        WidgetSettings::open(Options::default());
    def.panes = PaneCatalog::new(specs).unwrap();
    let changes = parse("change.myr", "app {theme:'paper'}\nscreen home [preview]").unwrap();
    let bad = def.resolve(&changes.overrides).unwrap();
    assert!(
        demo.apply_config(bad)
            .unwrap_err()
            .contains("different Rust type")
    );
    assert_eq!(
        demo.state.input.captured_pointer(),
        Some((LIST, MouseButton::Left))
    );
    assert_eq!(demo.widgets.list.configured, 0);
    assert_eq!(demo.widgets.draft.configured, 0);
    assert_eq!(demo.controls().active(), LIST);
    assert_eq!(demo.theme(), before);
    let accepted = App::definition().resolve(&changes.overrides).unwrap();
    demo.apply_config(accepted).unwrap();
    assert!(demo.state.input.captured_pointer().is_none());
    assert_eq!(demo.message, Some((LIST, 17)));
    assert_eq!(demo.controls().active(), PREVIEW);
    assert_ne!(demo.theme(), before);
    assert_eq!(demo.widgets.list.configured, 1);
}

struct Guarded(Demo);

impl ConfiguredApplication for Guarded {
    type Message = (PaneId, usize);

    fn session(&self) -> &AppSession {
        &self.0.ui
    }

    fn controls(&mut self) -> PaneControls<'_, impl PaneWidgets<Message = Self::Message>> {
        self.0.controls()
    }

    fn render(&mut self, frame: &mut Frame) {
        self.0.render(frame);
    }

    fn message(&mut self, _: Self::Message) {
        panic!("Redirected press reached a widget")
    }

    fn set_error(&mut self, error: Option<String>) {
        self.0.error = error;
    }

    fn on_quit(&mut self) {
        self.set_error(Some("Save first".into()));
    }

    fn focus_pane(&mut self, id: PaneId) {
        if self.0.error.is_none() {
            return;
        }
        self.0.state.screen = self
            .0
            .ui
            .runtime
            .configuration()
            .screen("other")
            .unwrap()
            .clone();
        self.0.focus_pane(id);
    }
}

#[test]
fn rejected_and_redirected_presses_stop_even_when_the_new_screen_reuses_the_pane_id() {
    let mut app = Guarded(Demo::new());
    assert!(app.input(press(74, MouseButton::Left)));
    assert_eq!(app.controls().active(), LIST);
    assert!(app.input(Event::Key(KeyCode::Char('q').into())));
    assert!(!app.finished());
    assert_eq!(app.0.error.as_deref(), Some("Save first"));
    assert!(app.input(press(74, MouseButton::Left)));
    assert_eq!(app.0.state.screen.name(), "other");
    assert_eq!(app.controls().active(), PREVIEW);
    assert!(app.0.widgets.list.presses.is_empty());
    assert!(app.0.widgets.preview.presses.is_empty());
    app.session().finish();
    assert!(app.finished());
}
