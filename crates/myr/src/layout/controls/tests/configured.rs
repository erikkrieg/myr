use super::*;
use crate::{
    focus::NavigationKeys,
    layout::{Options, ScreenSession, ScreenSetup, WidgetSettings},
    render::Line,
    terminal::{AppSession, ConfiguredApplication},
    theme::InterfaceStyle,
};

struct Demo {
    ui: AppSession,
    state: ScreenSession,
    widgets: Widgets,
    control_borrows: usize,
    draft_available: bool,
    ticks: usize,
    hold_reload: bool,
    app_edit: bool,
    updates: usize,
    message: Option<(PaneId, usize)>,
    action: Option<(Action, usize)>,
    invocation: Option<(Action, String)>,
}

fn demo_keys() -> Keymap {
    Keymap::default()
        .with_defaults([DefaultBindings::Common, DefaultBindings::PaneNavigation])
        .unwrap()
}

impl Demo {
    fn new() -> Self {
        let app = App::new();
        let mut ui = AppSession::new(app.runtime, HELP, COMMANDS, LIST).unwrap();
        ui.host = app.host;
        let state = ScreenSession::standalone(
            &app.screen,
            ScreenSetup::new(app.actions, demo_keys()).focus(LIST),
        )
        .unwrap();
        let mut demo = Self::from_sessions(ui, state, app.widgets);
        Surface::new(100, 30).draw(|frame| terminal::draw(&mut demo, frame));
        demo
    }

    fn from_sessions(ui: AppSession, state: ScreenSession, widgets: Widgets) -> Self {
        Self {
            ui,
            state,
            widgets,
            control_borrows: 0,
            draft_available: true,
            ticks: 0,
            hold_reload: false,
            app_edit: false,
            updates: 0,
            message: None,
            action: None,
            invocation: None,
        }
    }
}

impl ConfiguredApplication for Demo {
    type Message = (PaneId, usize);

    fn session(&self) -> &AppSession {
        &self.ui
    }

    fn state(&mut self) -> (&mut AppSession, &mut ScreenSession<impl Sized>) {
        self.state.focus.set_available(DRAFT, self.draft_available);
        (&mut self.ui, &mut self.state)
    }

    fn prepare_config(
        &self,
        candidate: &crate::layout::Configuration,
    ) -> Result<impl FnOnce(&mut Self) + use<>, crate::layout::Error> {
        let title = candidate
            .screen(self.state.screen().name())
            .unwrap()
            .title();
        if title.value == "Rejected" {
            return Err(crate::layout::Error::new(&title.source, "Busy domain"));
        }
        let expected = title.value.clone();
        Ok(move |app: &mut Self| {
            let screen = app.state.screen();
            let live = app
                .ui
                .runtime
                .configuration()
                .screen(screen.name())
                .unwrap();
            assert_eq!(screen.title().value, expected);
            assert_eq!(live.title().value, expected);
            app.updates += 1;
        })
    }

    fn ready_for_config(&self) -> bool {
        !self.hold_reload
    }

    fn controls(&mut self) -> PaneControls<'_, impl PaneWidgets<Message = Self::Message>> {
        self.control_borrows += 1;
        self.ui
            .screen_controls(&mut self.state, "Home", &mut self.widgets)
    }

    fn render(&mut self, frame: &mut Frame) {
        assert_eq!(self.ui.size(), frame.area().as_size());
        let panes = self.controls().prepare(frame.area());
        assert_eq!(panes.fixed_targets().len(), 2);
    }

    fn message(&mut self, message: Self::Message) {
        self.message = Some(message);
    }

    fn app_editor_request(&mut self) -> Option<crate::editor::Request> {
        std::mem::take(&mut self.app_edit)
            .then(|| crate::editor::Request::new(std::process::Command::new("host-editor")))
    }

    fn on_tick(&mut self, _: Instant) -> bool {
        self.ticks += 1;
        self.ticks == 1
    }

    fn on_action(&mut self, action: Action, count: usize) -> bool {
        if !matches!(action, OPEN | Action::Yank) {
            return false;
        }
        self.action = Some((action, count));
        true
    }

    fn on_command(&mut self, action: Action, argument: String) {
        self.invocation = Some((action, argument));
    }
}

pub(super) struct Temporary(pub(super) bool);
impl Widget for Temporary {
    type Settings = bool;
    type Message = bool;
    fn configure(&mut self, enabled: &bool) {
        self.0 = *enabled;
    }
    fn render(&mut self, frame: &mut Frame, view: View) {
        let label = if self.0 { "enabled" } else { "disabled" };
        frame.render_widget(crate::render::Paragraph::new(label), view.area);
    }
    fn context(&self, pane: PaneId) -> Option<Context> {
        self.0.then_some(Context {
            pane,
            kind: Kind::Rows,
            mode: Mode::Normal,
        })
    }
    fn bindings(&self, _: PaneId) -> Vec<crate::keys::Binding> {
        use crate::keys::{Binding, Key};
        let key = if self.0 { 'x' } else { 'z' };
        vec![Binding::new(vec![Key::char(key)], MARK, "Mark item")]
    }
    fn event(&mut self, event: Event, _: Instant) -> Outcome<bool> {
        match event {
            Event::Action(MARK, _) | Event::PointerCancelled(_) => Outcome::Message(self.0),
            _ => Outcome::Ignored,
        }
    }
    fn take_editor_request(&mut self) -> Option<crate::editor::Request> {
        self.0
            .then(|| crate::editor::Request::new(std::process::Command::new("test-editor")))
    }
    fn editor_finished(&mut self, _: std::io::Result<std::process::ExitStatus>) -> Outcome<bool> {
        Outcome::Message(self.0)
    }
}

#[test]
fn removing_a_placement_retains_the_open_widget_only_until_dismissed() {
    let mut demo = Demo::new();
    assert!(demo.controls().open(DRAFT).unwrap());
    let before = demo.widgets.draft.configured;
    let next = parse("user.myr", "screen home { floating: ['help','commands'] }").unwrap();
    demo.apply_config(App::definition().resolve(&next.overrides).unwrap())
        .unwrap();
    Surface::new(100, 30).draw(|frame| terminal::draw(&mut demo, frame));
    assert_eq!(demo.ui.host.floating(), Some(DRAFT));
    assert_eq!(demo.widgets.draft.configured, before + 1);
    assert!(!demo.controls().available(DRAFT));
    assert!(demo.ui.host.close(&mut demo.state.focus));
    assert!(!demo.controls().open(DRAFT).unwrap());
}

#[test]
fn a_fresh_view_uses_one_setting_for_rendering_discovery_and_input() {
    let mut definition = App::definition();
    let mut specs = definition.panes.iter().cloned().collect::<Vec<_>>();
    specs.iter_mut().find(|p| p.id == LIST).unwrap().widget =
        WidgetSettings::new(Options::object([("enabled", true.into())]), |options| {
            Ok(options.get("enabled")?.boolean()?.value)
        });
    definition.panes = PaneCatalog::new(specs).unwrap();
    definition.screens.truncate(1);
    let (ui, state) = AppSession::start(definition.clone(), None, HELP, COMMANDS, |_, _| {
        ScreenSetup::standard(ActionCatalog::default())
    })
    .unwrap();
    let mut demo = Demo::from_sessions(
        ui,
        state,
        Widgets {
            temporary: true,
            ..Widgets::default()
        },
    );
    demo.initialize().unwrap();
    let verify = |demo: &mut Demo, enabled: bool| {
        let mut surface = Surface::new(100, 30);
        surface.draw(|frame| demo.draw_screen(frame, &[], |_, _, _, _| "Status".into()));
        assert!(
            surface
                .text()
                .contains(if enabled { "enabled" } else { "disabled" })
        );
        assert_eq!(
            demo.controls().context().kind,
            if enabled { Kind::Rows } else { Kind::Display }
        );
        let key = if enabled { 'x' } else { 'z' };
        assert_eq!(demo.current_actions().hint_key(MARK), Some(key.to_string()));
        demo.message = None;
        terminal::dispatch(demo, TerminalEvent::Key(KeyCode::Char(key).into()));
        assert_eq!(demo.message, Some((LIST, usize::from(enabled))));
    };
    verify(&mut demo, true);
    assert!(demo.take_editor_request().is_some());
    demo.message = None;
    demo.editor_finished(Err(std::io::Error::other("test")));
    assert_eq!(demo.message.take(), Some((LIST, 1)));
    demo.pointer_cancelled(LIST, MouseButton::Left);
    assert_eq!(demo.message.take(), Some((LIST, 1)));
    assert!(
        demo.apply_config(App::definition().resolve(&Default::default()).unwrap())
            .is_err()
    );
    verify(&mut demo, true);
    let change = parse("change.myr", "pane list { enabled: false }").unwrap();
    demo.apply_config(definition.resolve(&change.overrides).unwrap())
        .unwrap();
    verify(&mut demo, false);
    assert!(demo.take_editor_request().is_none());
}

#[test]
fn replacing_the_selected_item_configures_its_view_without_rebinding_the_list() {
    let mut demo = Demo::new();
    demo.initialize().unwrap();
    assert_eq!(demo.widgets.list.configured, 1);
    let first = std::mem::take(&mut demo.widgets.preview);
    assert_eq!(first.configured, 1);
    demo.focus_pane(PREVIEW);
    demo.current_actions();
    assert_eq!(demo.widgets.preview.configured, 1);
    demo.focus_pane(LIST);
    demo.current_actions();
    assert_eq!(demo.widgets.list.configured, 1);
}

#[test]
fn startup_uses_the_override_once_and_keeps_the_visit_on_reload() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ui.myr");
    std::fs::write(&path, "app { startScreen: 'other' }").unwrap();
    let (ui, state) = AppSession::start(
        App::definition(),
        Some(path.clone()),
        HELP,
        COMMANDS,
        |screen, has_path| {
            assert!(has_path);
            assert_eq!(screen.name(), "other");
            Ok(ScreenSetup::standard(ActionCatalog::configured(has_path))?.focus(PREVIEW))
        },
    )
    .unwrap();
    assert_eq!(ui.runtime.path(), Some(path.as_path()));
    assert_eq!(ui.utilities.origin(), PREVIEW);
    assert_eq!(state.focus.context().pane, PREVIEW);
    let mut demo = Demo::from_sessions(ui, state, Widgets::default());
    demo.set_error(Some("Content unavailable".into()));
    demo.initialize().unwrap();
    assert_eq!(demo.ui.error().as_deref(), Some("Content unavailable"));
    let next = parse("change.myr", "app { startScreen: 'home' }").unwrap();
    demo.apply_config(App::definition().resolve(&next.overrides).unwrap())
        .unwrap();
    assert_eq!(
        demo.ui
            .runtime
            .configuration()
            .start_screen()
            .unwrap()
            .name(),
        "home"
    );
    assert_eq!(demo.state.screen.name(), "other");
    assert_eq!(demo.state.focus.context().pane, PREVIEW);
    assert_eq!(demo.widgets.list.configured, 2);
    assert_eq!(demo.widgets.draft.configured, 0);
    assert!(
        demo.state
            .screen
            .registered_settings()
            .any(|(id, _)| id == DRAFT)
    );
    assert!(
        !demo
            .state
            .screen
            .screen_settings()
            .any(|(id, _)| id == DRAFT)
    );
    demo.ui
        .configure_widgets(&demo.state.screen, &mut demo.widgets)
        .unwrap();
    assert_eq!(demo.widgets.draft.configured, 1);
}

#[test]
fn shared_widgets_receive_settings_when_the_layout_omits_them() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ui.myr");
    std::fs::write(&path, "app { startScreen: 'other' }").unwrap();
    let (ui, state) = AppSession::start(App::definition(), Some(path), HELP, COMMANDS, |_, _| {
        ScreenSetup::standard(ActionCatalog::default())
    })
    .unwrap();
    let mut demo = Demo::from_sessions(
        ui,
        state,
        Widgets {
            retain_draft: true,
            ..Widgets::default()
        },
    );
    demo.initialize().unwrap();
    assert_eq!(demo.widgets.draft.configured, 1);
    let changes = parse("ui.myr", "screen other [list]").unwrap();
    demo.apply_config(App::definition().resolve(&changes.overrides).unwrap())
        .unwrap();
    assert_eq!(demo.state.screen.name(), "other");
    assert_eq!(demo.widgets.list.configured, 2);
    assert_eq!(demo.widgets.preview.configured, 1);
    assert_eq!(demo.widgets.draft.configured, 2);
    for (screen, preferred) in [("home", Some(PREVIEW)), ("other", None)] {
        demo.ui
            .switch_screen(&mut demo.state, screen, preferred, &mut demo.widgets)
            .unwrap();
        assert_eq!(demo.controls().active(), preferred.unwrap_or(LIST));
    }
    assert_eq!(demo.widgets.draft.configured, 4);
}

#[test]
fn standalone_switch_replaces_the_float_and_keeps_input_policy() {
    let mut demo = Demo::new();
    demo.state.input.delegate_yank([LIST]);
    demo.focus_pane(DRAFT);
    assert_eq!(demo.ui.host.floating(), Some(DRAFT));
    demo.ui
        .switch_screen_with(
            &mut demo.state,
            "other",
            |screen, has_path| {
                assert_eq!(screen.name(), "other");
                assert!(!has_path);
                Ok(ScreenSetup::standard(ActionCatalog::default())?.focus(PREVIEW))
            },
            &mut demo.widgets,
        )
        .unwrap();
    assert_eq!(demo.state.screen.name(), "other");
    assert_eq!(demo.controls().active(), PREVIEW);
    assert_eq!(demo.ui.utilities.origin(), PREVIEW);
    assert_eq!(demo.ui.host.floating(), None);
    assert!(demo.state.input.delegates_yank(LIST));
    assert!(demo.widgets.list.configured > 0);

    terminal::dispatch(&mut demo, TerminalEvent::Resize(45, 20));
    demo.ui
        .switch_screen_with(
            &mut demo.state,
            "home",
            |_, _| Ok(ScreenSetup::standard(ActionCatalog::default())?.focus(PREVIEW)),
            &mut demo.widgets,
        )
        .unwrap();
    assert_eq!(demo.ui.host.floating(), Some(PREVIEW));
    assert_eq!(demo.widgets.preview.configured, 2);
    assert_eq!(demo.widgets.draft.configured, 1);
    assert_eq!(demo.controls().active(), PREVIEW);
}

#[test]
fn failed_standalone_switch_keeps_the_screen_float_and_widgets() {
    let mut demo = Demo::new();
    demo.focus_pane(DRAFT);
    let before = demo.widgets.list.configured;
    assert!(
        demo.ui
            .switch_screen_with(
                &mut demo.state,
                "missing",
                |_, _| panic!("Missing screen"),
                &mut demo.widgets,
            )
            .is_err()
    );
    assert!(
        demo.ui
            .switch_screen_with(
                &mut demo.state,
                "other",
                |_, _| Err("Invalid binding".into()),
                &mut demo.widgets,
            )
            .is_err()
    );
    demo.ui.runtime = ConfigRuntime::load(mismatched_preview(), None, None, true).unwrap();
    let error = demo
        .ui
        .switch_screen_with(
            &mut demo.state,
            "other",
            |_, _| ScreenSetup::standard(ActionCatalog::default()),
            &mut demo.widgets,
        )
        .unwrap_err();
    assert!(error.contains("different Rust type"));
    assert_eq!(demo.state.screen.name(), "home");
    assert_eq!(demo.controls().active(), DRAFT);
    assert_eq!(demo.widgets.list.configured, before);
}

#[test]
fn standalone_switch_waits_for_the_current_input_owner() {
    for drag in [false, true] {
        let mut demo = Demo::new();
        if drag {
            demo.widgets.list.capture = true;
            assert!(demo.input(press(10, MouseButton::Left)));
        } else {
            demo.widgets.list.edit = true;
            assert!(demo.take_editor_request().is_some());
        }
        assert!(
            demo.ui
                .switch_screen_with(
                    &mut demo.state,
                    "other",
                    |_, _| panic!("Input still owned"),
                    &mut demo.widgets,
                )
                .is_err()
        );
        assert_eq!(demo.state.screen.name(), "home");
        assert_eq!(demo.state.input.editor_owner().is_some(), !drag);
        assert_eq!(demo.state.input.captured_pointer().is_some(), drag);
    }
}

#[test]
fn startup_uses_the_only_screen_and_the_actual_fallback_focus() {
    let mut definition = App::definition();
    definition.screens.truncate(1);
    let (ui, state) = AppSession::start(definition, None, HELP, COMMANDS, |screen, has_path| {
        assert!(!has_path);
        assert_eq!(screen.name(), "home");
        Ok(ScreenSetup::standard(ActionCatalog::default())?.focus(PaneId("missing")))
    })
    .unwrap();
    assert_eq!(state.focus.context().pane, LIST);
    assert_eq!(ui.utilities.origin(), LIST);
    assert!(!ui.runtime.request_reload());
}

#[test]
fn startup_reports_a_bad_override_once_after_configuring_closed_panes() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("invalid.myr");
    std::fs::write(&path, "app { startScreen: 'missing' }").unwrap();
    let mut definition = App::definition();
    definition.screens.truncate(1);
    let runtime = ConfigRuntime::load(definition, Some(path), None, false).unwrap();
    let (ui, state) = AppSession::start_with_runtime(runtime, HELP, COMMANDS, |_, has_path| {
        assert!(has_path);
        ScreenSetup::standard(ActionCatalog::configured(has_path))
    })
    .unwrap();
    assert!(!ui.runtime.request_reload());
    let mut demo = Demo::from_sessions(ui, state, Widgets::default());
    demo.initialize().unwrap();
    let error = demo.ui.error().unwrap();
    assert!(
        error.contains("invalid.myr") && error.contains("missing"),
        "{error}"
    );
    assert_eq!(demo.widgets.list.configured, 1);
    assert_eq!(demo.widgets.draft.configured, 1);
    demo.set_error(None);
    assert!(demo.tick(Instant::now()));
    assert_eq!(demo.widgets.list.configured, 1);
    assert!(demo.ui.error().is_none());
}

#[test]
fn startup_checks_all_widget_types_before_configuring_any() {
    let mut definition = mismatched_preview();
    definition.screens.truncate(1);
    let (ui, state) = AppSession::start(definition, None, HELP, COMMANDS, |_, _| {
        ScreenSetup::standard(ActionCatalog::default())
    })
    .unwrap();
    let mut demo = Demo::from_sessions(ui, state, Widgets::default());
    let error = demo
        .initialize()
        .unwrap_err()
        .downcast::<crate::layout::Error>()
        .unwrap();
    assert!(error.message.contains("different Rust type"));
    assert!(error.message.contains("home") && error.message.contains("preview"));
    assert!(error.message.contains("expected ()"));
    assert!(error.related.iter().any(|source| source.name == "test.myr"));
    assert_eq!(demo.widgets.list.configured, 0);
    assert_eq!(demo.widgets.draft.configured, 0);
}

#[test]
fn repeated_initialization_does_not_rebind_or_consume_another_diagnostic() {
    let mut app = Demo::new();
    app.initialize().unwrap();
    app.set_error(Some("Retain this".into()));
    app.initialize().unwrap();
    assert_eq!(app.widgets.list.configured, 1);
    assert_eq!(app.widgets.draft.configured, 1);
    assert_eq!(app.ui.error().as_deref(), Some("Retain this"));
}

#[test]
fn an_explicit_prelaunch_configuration_already_bound_the_widgets() {
    let mut app = Demo::new();
    app.apply_config(app.ui.runtime.configuration().clone())
        .unwrap();
    app.initialize().unwrap();
    assert_eq!(app.widgets.list.configured, 1);
    assert_eq!(app.updates, 1);
}

#[test]
fn configured_runner_rejects_a_mismatch_before_terminal_setup() {
    let mut definition = mismatched_preview();
    definition.screens.truncate(1);
    let (ui, state) = AppSession::start(definition, None, HELP, COMMANDS, |_, _| {
        ScreenSetup::standard(ActionCatalog::default())
    })
    .unwrap();
    let mut demo = Demo::from_sessions(ui, state, Widgets::default());
    let error = terminal::run(&mut demo).unwrap_err();
    assert!(error.to_string().contains("preview"));
    assert_eq!(demo.ticks, 0);
}

#[test]
fn configured_ticks_poll_and_run_app_work_even_when_one_requests_redraw() {
    let mut app = Demo::new();
    app.initialize().unwrap();
    app.ui.runtime.navigation_command("escapeEnter").unwrap();
    assert!(app.tick(Instant::now()));
    assert_eq!(app.ticks, 1);
    assert_eq!(app.widgets.list.configured, 2);
    app.hold_reload = true;
    app.ui.runtime.navigation_command("shiftHjkl").unwrap();
    assert!(!app.tick(Instant::now()));
    assert_eq!(app.ticks, 2);
    assert_eq!(app.widgets.list.configured, 2);
    app.hold_reload = false;
    assert!(app.tick(Instant::now()));
    assert_eq!(app.ticks, 3);
    assert_eq!(app.widgets.list.configured, 3);
    assert!(!app.tick(Instant::now()));
    assert_eq!(app.ticks, 4);
}

#[test]
fn startup_rejects_ambiguous_screens_and_propagates_setup_errors() {
    let ambiguous = AppSession::start(App::definition(), None, HELP, COMMANDS, |_, _| {
        panic!("Resolve the initial screen before setup")
    });
    assert!(ambiguous.err().unwrap().message.contains("startScreen"));
    let mut definition = App::definition();
    definition.screens.truncate(1);
    let failed = AppSession::start(definition, None, HELP, COMMANDS, |_, _| {
        Err("Conflicting shortcuts".to_owned())
    });
    let error = failed.err().unwrap();
    assert_eq!(error.message, "Conflicting shortcuts");
    assert_eq!(error.source.name, "test.myr");
}

#[test]
fn startup_requires_a_screen_and_distinct_utilities() {
    let mut definition = App::definition();
    definition.screens.clear();
    let empty = AppSession::start(definition, None, HELP, COMMANDS, |_, _| {
        panic!("Cannot set up an empty screen catalog")
    });
    assert!(empty.err().unwrap().message.contains("screen"));

    let mut definition = App::definition();
    definition.screens.truncate(1);
    let conflict = AppSession::start(definition, None, HELP, HELP, |_, _| {
        ScreenSetup::standard(ActionCatalog::default())
    });
    let error = conflict.err().unwrap();
    assert!(error.message.contains("distinct pane IDs"));
}

#[test]
fn delegated_yank_uses_the_restored_pane_and_respects_text_input() {
    let mut demo = Demo::new();
    demo.state.input.delegate_yank([LIST]);
    let key = |c| TerminalEvent::Key(KeyCode::Char(c).into());
    terminal::dispatch(&mut demo, key('y'));
    assert_eq!(demo.action.take(), Some((Action::Yank, 1)));
    assert!(demo.state.input.clipboard().take_copy().is_none());

    terminal::dispatch(&mut demo, key(':'));
    terminal::dispatch(&mut demo, TerminalEvent::Paste("yank".into()));
    terminal::dispatch(&mut demo, TerminalEvent::Key(KeyCode::Enter.into()));
    assert_eq!(demo.controls().active(), LIST);
    assert_eq!(demo.action.take(), Some((Action::Yank, 1)));
    assert!(!demo.state.input.clipboard().requested());

    demo.widgets.list.text = true;
    terminal::dispatch(&mut demo, key('y'));
    assert!(demo.action.is_none());
    demo.widgets.list.text = false;
    demo.focus_pane(PREVIEW);
    terminal::dispatch(&mut demo, key('y'));
    assert!(demo.action.is_none());
}

#[test]
fn configured_drawing_handles_utility_floats_and_screen_mode() {
    let mut demo = Demo::new();
    let mut surface = Surface::new(100, 30);
    for mode in [Mode::Normal, Mode::Pane] {
        demo.state.focus.set_mode(mode);
        surface.draw(|frame| {
            let panes = demo.controls().prepare(frame.area());
            let mut seen = Vec::new();
            let context = demo.draw_panes(frame, panes, |_, _, pane| {
                let p = pane.presentation;
                seen.push((pane.id, p.focused, p.active));
            });
            assert_eq!(context.mode, mode);
            assert_eq!(
                seen,
                [(LIST, true, mode == Mode::Normal), (PREVIEW, false, false)]
            );
        });
    }
    assert!(demo.controls().open(HELP).unwrap());
    surface.draw(|frame| {
        let panes = demo.controls().prepare(frame.area());
        demo.current_actions();
        let context = demo.draw_panes(frame, panes, |_, _, pane| {
            assert!(matches!(pane.id, LIST | PREVIEW));
            assert!(!pane.presentation.focused);
        });
        assert_eq!(context.pane, HELP);
    });
    let text = surface.text();
    assert!(text.contains("Contextual help"));
    assert!(text.contains("Enter focused pane"));
    assert_eq!(demo.ui.error(), None);
}

#[test]
fn shared_hints_follow_live_help_filter_and_command_bindings() {
    let mut demo = Demo::new();
    let hints = |app: &mut Demo| {
        let actions = app.current_actions();
        let context = app.controls().context();
        let hints = app.ui.standard_hints(context)?;
        Some(actions.hint_line(app.theme(), 80, "", hints).to_string())
    };
    assert_eq!(hints(&mut demo), None);
    assert!(demo.action(Action::Help, 1));
    assert_eq!(hints(&mut demo).as_deref(), Some("/ filter · Esc close"));
    demo.input(Event::Key(KeyCode::Char('/').into()));
    assert_eq!(
        hints(&mut demo).as_deref(),
        Some("Enter apply filter · Esc cancel")
    );
    demo.input(Event::Key(KeyCode::Esc.into()));
    assert_eq!(hints(&mut demo).as_deref(), Some("/ filter · Esc close"));
    demo.input(Event::Key(KeyCode::Esc.into()));
    demo.input(Event::Key(KeyCode::Char(':').into()));
    assert_eq!(hints(&mut demo).as_deref(), Some("Enter run · Esc cancel"));
    demo.input(Event::Key(KeyCode::Esc.into()));
    assert_eq!(hints(&mut demo), None);
}

#[test]
fn shared_hints_distinguish_text_search_screen_controls_and_custom_ids() {
    use crate::actions::hints;
    let mut demo = Demo::new();
    let guide = PaneId("guide");
    demo.ui.utilities = UtilityPanes::new(guide, PaneId("prompt"), LIST, demo.theme()).unwrap();
    let resolve = |pane, kind, mode| demo.ui.standard_hints(Context { pane, kind, mode });
    assert_eq!(
        resolve(guide, Kind::List, Mode::Normal),
        Some(&[hints::FILTER, hints::CLOSE][..])
    );
    assert_eq!(resolve(HELP, Kind::List, Mode::Normal), None);
    assert_eq!(
        resolve(guide, Kind::List, Mode::Pane).unwrap()[0].0,
        Action::NormalMode
    );
    assert_eq!(
        resolve(PANE_CHOOSER, Kind::List, Mode::Normal),
        Some(hints::CHOOSE)
    );
    assert_eq!(
        resolve(PANE_CHOOSER, Kind::List, Mode::Filter).unwrap()[0].1,
        "apply filter"
    );
    assert_eq!(
        resolve(PREVIEW, Kind::Display, Mode::Filter).unwrap()[0].1,
        "keep search"
    );
    for mode in [Mode::Normal, Mode::Insert, Mode::Visual] {
        assert_eq!(resolve(LIST, Kind::Rows, mode), None);
    }
}

#[test]
fn the_session_error_can_replace_footer_hints_until_cleared() {
    use crate::theme::Role;

    let mut demo = Demo::new();
    let mut surface = Surface::new(100, 10);
    let draw = |demo: &mut Demo, surface: &mut Surface| {
        surface.draw(|frame| {
            demo.draw_screen(frame, &[], |app, _, _, _| {
                app.ui
                    .error_line(Some("NORMAL"))
                    .unwrap_or_else(|| "Hints".into())
            });
        });
        surface.text()
    };
    assert!(draw(&mut demo, &mut surface).ends_with("Hints"));
    demo.editor_notice("Draft retained");
    assert!(draw(&mut demo, &mut surface).ends_with("NORMAL · Draft retained"));
    assert_eq!(
        demo.ui.error_line(None),
        Some(demo.theme().line("Draft retained", Role::Negative))
    );
    demo.focus_pane(PREVIEW);
    assert_eq!(demo.ui.error().as_deref(), Some("Draft retained"));
    demo.set_error(Some("Save failed".into()));
    assert!(draw(&mut demo, &mut surface).ends_with("NORMAL · Save failed"));
    demo.set_error(None);
    assert!(draw(&mut demo, &mut surface).ends_with("Hints"));
}

#[test]
fn standard_screen_resolves_focus_before_building_the_footer() {
    let mut demo = Demo::new();
    demo.focus_pane(PREVIEW);
    let mut surface = Surface::new(100, 10);
    let draw = |demo: &mut Demo, surface: &mut Surface| {
        surface.draw(|frame| {
            demo.resized(frame.area().as_size());
            demo.draw_screen(
                frame,
                &["Library".into(), "Two items".into()],
                |_, context, actions, width| {
                    let open = actions.entries.iter().any(|entry| entry.action == OPEN);
                    Line::from(format!("{} {width} open={open}", context.pane.0))
                },
            );
        });
        surface.text()
    };
    let text = draw(&mut demo, &mut surface);
    assert!(text.starts_with("Library\nTwo items\n"));
    assert!(text.ends_with("preview 100 open=false"));
    assert_eq!(
        demo.widgets.preview.view.take().unwrap().outer,
        Rect::new(50, 2, 50, 6)
    );

    surface.resize(59, 10);
    assert!(draw(&mut demo, &mut surface).ends_with("list 59 open=true"));
    assert!(demo.widgets.preview.view.is_none());
    assert_eq!(
        demo.widgets.list.view.unwrap().outer,
        Rect::new(0, 2, 59, 6)
    );
}

fn with_list_minimum(minimum: Size) -> Demo {
    let mut demo = Demo::new();
    let mut definition = App::definition();
    let mut panes: Vec<_> = definition.panes.iter().cloned().collect();
    panes
        .iter_mut()
        .find(|pane| pane.id == LIST)
        .unwrap()
        .minimum = minimum;
    definition.panes = PaneCatalog::new(panes).unwrap();
    demo.apply_config(definition.resolve(&Default::default()).unwrap())
        .unwrap();
    demo
}

#[test]
fn resize_guidance_accounts_for_the_requested_header_and_recovers_at_the_boundary() {
    let mut demo = with_list_minimum(Size::new(20, 6));
    let header = ["Library".into(), "Two items".into()];
    for (cols, rows) in [(20, 1), (20, 2), (20, 3), (19, 9), (20, 8), (20, 9)] {
        let mut surface = Surface::new(cols, rows);
        demo.resized(Size::new(cols, rows));
        surface.draw(|frame| demo.draw_screen(frame, &header, |_, _, _, _| "Status".into()));
        let text = surface.text();
        assert_eq!(text.contains("Library"), rows > 2, "{text}");
        assert_eq!(text.contains("Two items"), rows > 3, "{text}");
        assert_eq!(text.ends_with("Status"), rows > 1, "{text}");
        assert_eq!(text.contains("Need 20×9"), cols < 20 || rows < 9, "{text}");
        assert_eq!(demo.widgets.list.view.is_some(), cols >= 20 && rows >= 9);
    }
}

#[test]
fn grid_failure_keeps_pane_budgets_distinct_from_terminal_size_and_help_above_the_message() {
    let mut demo = with_list_minimum(Size::new(51, 6));
    let mut surface = Surface::new(100, 30);
    assert!(demo.controls().open(HELP).unwrap());
    surface.draw(|frame| {
        demo.draw_screen(frame, &["Library".into()], |_, context, _, _| {
            context.pane.0.into()
        });
    });
    let text = surface.text();
    assert!(text.starts_with("Library\nResize · list needs 51×6 cells (has 50×28)"));
    assert!(text.contains("Contextual help"));
    assert!(text.ends_with("\nhelp"));
    assert!(demo.widgets.list.view.is_none());
}

#[test]
fn configured_apps_inherit_styles_without_registering_actions_or_drawing_bars() {
    let mut demo = Demo::new();
    let mut standard = Surface::new(100, 30);
    let mut custom = Surface::new(100, 30);
    let header = Line::from("Library").left_aligned();
    let footer = Line::from("Ready");
    for style in InterfaceStyle::ALL {
        demo.input(Event::Key(KeyCode::Char(':').into()));
        demo.input(Event::Paste(format!("style {}", style.name())));
        demo.input(Event::Key(KeyCode::Enter.into()));
        assert!(demo.invocation.is_none());
        assert!(demo.ui.error().is_none());
        assert_eq!(demo.controls().active(), LIST);
        assert_eq!(demo.theme().interface_style(), style);

        let expected = standard.draw(|frame| {
            let theme = demo.theme();
            let area = frame.area();
            theme.background(frame, area);
            theme.draw_header(frame, area, &header);
            theme.draw_footer(frame, area, &footer);
        });
        let actual = custom.draw(|frame| {
            let screen = demo.prepare_screen(frame, 1, None);
            frame.render_widget(&header, screen.header);
            demo.current_actions();
            demo.draw_widgets(frame, screen.panes);
            frame.render_widget(&footer, screen.footer);
        });
        for y in [0, 29] {
            for x in 0..100 {
                assert_eq!(actual[(x, y)], expected[(x, y)], "{style:?} ({x}, {y})");
            }
        }
        assert_eq!(
            demo.widgets.list.view.unwrap().theme.interface_style(),
            style
        );
    }
}

#[test]
fn every_style_separates_the_footer_and_only_desktop_adds_top_texture() {
    let mut demo = Demo::new();
    for style in InterfaceStyle::ALL {
        demo.ui
            .runtime
            .session_mut()
            .invoke(Action::Custom("style"), style.name())
            .unwrap();
        let (body, texture_rows) = match style {
            InterfaceStyle::Desktop => (Rect::new(0, 3, 100, 25), 2),
            _ => (Rect::new(0, 2, 100, 26), 0),
        };
        let mut surface = Surface::new(100, 30);
        surface.draw(|frame| {
            let screen = demo.prepare_screen(frame, 2, None);
            assert_eq!(screen.body, body, "{style:?}");
            assert_eq!(screen.body.bottom() + 1, screen.footer.y, "{style:?}");
            demo.current_actions();
            demo.draw_widgets(frame, screen.panes);
            frame.render_widget(Line::from("Status"), screen.footer);
        });
        let text = surface.text();
        let mut rows = text.lines().rev();
        assert_eq!(rows.next(), Some("Status"));
        let gap = rows.next().unwrap();
        if style == InterfaceStyle::Desktop {
            assert_eq!(gap, "⢕".repeat(100));
        } else {
            assert!(gap.trim().is_empty(), "{style:?}: {gap}");
        }
        assert_eq!(
            text.lines().filter(|row| row.contains('⢕')).count(),
            texture_rows
        );
    }
}

#[test]
fn margins_give_way_to_pane_minimums_even_without_a_header() {
    let mut demo = with_list_minimum(Size::new(20, 20));
    for style in InterfaceStyle::ALL {
        demo.ui
            .runtime
            .session_mut()
            .invoke(Action::Custom("style"), style.name())
            .unwrap();
        for header_rows in [0, 2] {
            for spare in [2, 1, 0, 1] {
                let height = header_rows + 20 + spare + 1;
                demo.resized(Size::new(40, height));
                Surface::new(40, height).draw(|frame| {
                    let screen = demo.prepare_screen(frame, header_rows, None);
                    assert!(screen.panes.error().is_none(), "{style:?}");
                    assert!(screen.body.height >= 20);
                    assert_eq!(screen.footer.y, height - 1);
                    assert_eq!(screen.footer.y - screen.body.bottom(), u16::from(spare > 0));
                    let top = style == InterfaceStyle::Desktop && header_rows > 0 && spare == 2;
                    assert_eq!(screen.body.y, header_rows + u16::from(top));
                });
            }
        }
    }
}

#[test]
fn tiles_leave_exactly_one_gutter_row_above_the_footer() {
    use crate::input::TextInput;
    use crate::input_area::{InputArea, InputPlacement};

    let mut demo = Demo::new();
    demo.ui
        .runtime
        .session_mut()
        .invoke(Action::Custom("style"), "tiles")
        .unwrap();
    let mut surface = Surface::new(100, 30);
    let buffer = surface.draw(|frame| {
        let screen = demo.prepare_screen(frame, 2, None);
        demo.current_actions();
        demo.draw_widgets(frame, screen.panes);
        let view = demo.widgets.list.view.unwrap();
        let prompt = InputArea::for_view(InputPlacement::bottom_border(), view, frame.area());
        prompt.render(frame, &TextInput::new("archive"), "/ ", true, view.theme);
    });
    assert_eq!(buffer[(2, 27)].symbol(), "/");
    let gutter = &buffer[(0, 3)];
    for pos in [(0, 0), (99, 1), (99, 29)]
        .into_iter()
        .chain((0..100).map(|x| (x, 28)))
    {
        let cell = &buffer[pos];
        assert_eq!(cell.bg, gutter.bg);
        assert_eq!(cell.modifier, gutter.modifier);
    }
    for x in [2, 52] {
        let inside = &buffer[(x, 27)];
        assert_ne!((inside.bg, inside.modifier), (gutter.bg, gutter.modifier));
    }
}

#[test]
fn tiles_keep_the_internal_gutter_and_align_with_unframed_panes_after_resize() {
    let mut demo = Demo::new();
    let changes = parse(
        "custom.myr",
        "app { style: 'tiles' }
         pane preview { border: false }
         screen home [list preview] cols < 60 [
             list
             preview
         ]",
    )
    .unwrap();
    demo.apply_config(App::definition().resolve(&changes.overrides).unwrap())
        .unwrap();
    for width in [80, 50, 80] {
        demo.resized(Size::new(width, 30));
        let mut surface = Surface::new(width, 30);
        let buffer = surface.draw(|frame| {
            let screen = demo.prepare_screen(frame, 1, None);
            demo.draw_widgets(frame, screen.panes);
        });
        let list = demo.widgets.list.view.unwrap().outer;
        let preview = demo.widgets.preview.view.unwrap().outer;
        let background = |x, y| (buffer[(x, y)].bg, buffer[(x, y)].modifier);
        let gutter = background(0, 28);
        assert_eq!(preview.bottom(), 28);
        assert_ne!(background(2, list.bottom() - 2), gutter);
        assert_eq!(background(2, list.bottom() - 1) == gutter, width < 60);
        assert_ne!(background(preview.x + 2, 27), gutter);
        assert_eq!(background(preview.x + 2, 28), gutter);
    }
}

#[test]
fn custom_screen_keeps_the_float_in_its_pane_and_out_of_the_status_rows() {
    let mut demo = Demo::new();
    assert!(demo.controls().open(DRAFT).unwrap());
    Surface::new(100, 30).draw(|frame| {
        let screen = demo.prepare_screen(frame, 1, Some(PREVIEW));
        assert_eq!(screen.header, Rect::new(0, 0, 100, 1));
        assert_eq!(screen.body, Rect::new(0, 1, 100, 27));
        assert_eq!(screen.footer, Rect::new(0, 29, 100, 1));
        demo.current_actions();
        demo.draw_widgets(frame, screen.panes);
    });
    assert_eq!(
        demo.widgets.draft.view.unwrap().outer,
        Rect::new(51, 2, 48, 24)
    );
}

#[test]
fn automatic_drawing_uses_the_selector_and_preserves_retained_settings() {
    let mut demo = Demo::new();
    let changes = parse(
        "custom.myr",
        "pane list {border: false} pane preview {title: 'overview'}",
    )
    .unwrap();
    let config = App::definition().resolve(&changes.overrides).unwrap();
    demo.apply_config(config).unwrap();
    let panes = crate::pane_set![(LIST, "list"), (PREVIEW, "preview", 'w')];
    demo.state.actions.add_panes(&demo.state.screen, &panes);
    let mut surface = Surface::new(100, 30);
    for mode in [Mode::Normal, Mode::Pane] {
        demo.state.focus.set_mode(mode);
        surface.draw(|frame| {
            let panes = demo.controls().prepare(frame.area());
            assert_eq!(demo.draw_widgets(frame, panes).mode, mode);
        });
        let list = demo.widgets.list.view.unwrap();
        assert_eq!(list.focused, mode == Mode::Normal);
        assert!(!list.bordered);
        let preview = demo.widgets.preview.view.unwrap();
        assert!(!preview.focused);
        assert!(preview.bordered);
        let text = surface.text();
        assert!(text.contains("overview"));
        assert!(text.contains("Preview status"));
        assert!(text.contains("Preview footer"));
        let shortcut = &surface.buffer()[(preview.outer.x + 9, preview.outer.y)];
        assert_eq!(shortcut.symbol(), "w");
        assert!(shortcut.modifier.contains(crate::render::Modifier::BOLD));
        assert!(demo.widgets.draft.view.is_none());
    }
    assert_eq!(demo.widgets.list.configured, 1);
    assert_eq!(demo.widgets.preview.configured, 3);
    assert_eq!(demo.ui.error(), None);
}

fn mismatched_preview() -> crate::layout::ApplicationDefinition {
    let mut definition = App::definition();
    let mut specs = definition.panes.iter().cloned().collect::<Vec<_>>();
    specs.iter_mut().find(|p| p.id == PREVIEW).unwrap().widget =
        WidgetSettings::open(Options::default());
    definition.panes = PaneCatalog::new(specs).unwrap();
    definition
}

#[test]
fn a_view_settings_error_does_not_prevent_the_active_float_from_drawing() {
    let mut demo = Demo::new();
    let config = mismatched_preview().resolve(&Default::default()).unwrap();
    demo.state.screen = config.screen("home").unwrap().clone();
    assert!(demo.controls().open(DRAFT).unwrap());
    Surface::new(100, 30).draw(|frame| {
        let panes = demo.controls().prepare(frame.area());
        demo.draw_widgets(frame, panes);
    });
    assert!(demo.ui.error().unwrap().contains("different Rust type"));
    assert!(demo.widgets.preview.view.is_none());
    assert!(demo.widgets.draft.view.unwrap().focused);
}

#[test]
fn automatic_drawing_handles_both_app_and_framework_floats() {
    let mut demo = Demo::new();
    let mut surface = Surface::new(100, 30);
    for id in [DRAFT, HELP] {
        assert!(demo.controls().open(id).unwrap());
        demo.current_actions();
        surface.draw(|frame| {
            let panes = demo.controls().prepare(frame.area());
            assert_eq!(demo.draw_widgets(frame, panes).pane, id);
        });
        assert!(!demo.widgets.list.view.unwrap().focused);
        if id == DRAFT {
            assert!(demo.widgets.draft.view.take().unwrap().focused);
        } else {
            assert!(demo.widgets.draft.view.is_none());
            assert!(surface.text().contains("Contextual help"));
        }
        demo.focus_pane(LIST);
    }
    assert_eq!(demo.ui.error(), None);
}

#[test]
fn standard_setup_uses_screen_titles_and_only_offers_available_commands() {
    let mut demo = Demo::new();
    let user = parse(
        "titles.myr",
        "pane preview {title: 'overview'} pane draft {focusable: false}",
    )
    .unwrap();
    let config = App::definition().resolve(&user.overrides).unwrap();
    let screen = config.screen("home").unwrap();
    let panes = crate::pane_set![
        (LIST, "list"),
        (PREVIEW, "preview", 'w'),
        (DRAFT, "draft", 'r')
    ];
    let mut actions = ActionCatalog::configured(false);
    actions.add_panes(screen, &panes);
    let setup = ScreenSetup::standard(actions).unwrap();
    assert!(
        setup
            .actions
            .entries
            .iter()
            .any(|entry| entry.label == "Focus overview")
    );
    assert!(
        !setup
            .actions
            .entries
            .iter()
            .any(|entry| entry.action == Action::FocusPane(DRAFT))
    );
    assert!(
        setup
            .actions
            .entries
            .iter()
            .any(|entry| entry.command.as_ref().is_some_and(|c| c.name == "help"))
    );
    let edits = |actions: &ActionCatalog| {
        actions
            .entries
            .iter()
            .any(|entry| entry.action == Action::Custom("discardConfig"))
    };
    assert!(!edits(&setup.actions));
    assert!(edits(&ActionCatalog::configured(true)));
    let mut app_first = ActionCatalog::new(vec![Command::quit().into()]);
    app_first.add_standard_commands(true);
    assert_eq!(
        app_first.commands().unwrap().entries()[0].action,
        Action::QUIT
    );
    demo.state = ScreenSession::standalone(screen, setup).unwrap();
    assert_eq!(
        demo.current_actions()
            .hint_key(Action::FocusPane(PREVIEW))
            .as_deref(),
        Some("w")
    );
}

#[test]
fn screen_titles_highlight_only_the_exact_pane_shortcut() {
    use crate::{pane::Presentation, theme::Theme};
    let demo = Demo::new();
    let mut settings = demo.state.screen.pane(PREVIEW).unwrap().clone();
    let definition = crate::pane_set![(PREVIEW, "preview", 'w')].get(PREVIEW);
    let theme = Theme::new(true);
    let mut surface = Surface::new(30, 6);
    for (title, highlight) in [("overview", true), ("overvieW", false)] {
        settings.title.value = title.into();
        let buffer = surface.draw(|frame| {
            let area = frame.area();
            let p = Presentation {
                area,
                screen: area,
                focused: false,
                active: false,
                theme,
            };
            p.pane_with(&settings, definition)
                .render(frame, area, theme);
        });
        let cell = &buffer[(9, 0)];
        assert_eq!(cell.symbol(), &title[7..]);
        assert_eq!(
            cell.modifier.contains(crate::render::Modifier::BOLD),
            highlight
        );
    }
}

#[test]
fn direct_discovery_sees_availability_changes_before_a_redraw() {
    let mut demo = Demo::new();
    let has_draft = |demo: &mut Demo| {
        demo.current_actions()
            .entries
            .iter()
            .any(|entry| entry.action == Action::FocusPane(DRAFT))
    };
    assert!(has_draft(&mut demo));
    demo.draft_available = false;
    assert!(!has_draft(&mut demo));
    assert!(!demo.try_focus_pane(DRAFT).unwrap());
    demo.draft_available = true;
    assert!(has_draft(&mut demo));
}

#[test]
fn resize_cancels_capture_and_waits_for_reordered_hit_areas() {
    let mut demo = Demo::new();
    let override_ = parse(
        "swap.myr",
        "screen home [list preview] cols < 90 [preview list]",
    )
    .unwrap();
    demo.apply_config(App::definition().resolve(&override_.overrides).unwrap())
        .unwrap();
    Surface::new(100, 30).draw(|frame| terminal::draw(&mut demo, frame));
    let Event::Mouse(mouse) = press(10, MouseButton::Left) else {
        unreachable!()
    };
    demo.widgets.list.capture = true;
    terminal::dispatch(&mut demo, TerminalEvent::Mouse(mouse));
    assert_eq!(demo.message.take(), Some((LIST, 1)));
    terminal::dispatch(&mut demo, TerminalEvent::Resize(80, 30));
    assert_eq!(demo.message.take(), Some((LIST, 17)));
    assert!(demo.state.focus.areas().next().is_none());
    terminal::dispatch(&mut demo, TerminalEvent::Mouse(mouse));
    assert!(demo.message.is_none());
    Surface::new(80, 30).draw(|frame| terminal::draw(&mut demo, frame));
    terminal::dispatch(&mut demo, TerminalEvent::Mouse(mouse));
    assert_eq!(demo.message, Some((PREVIEW, 1)));
}

#[test]
fn resize_idle_tick_and_pane_placement_do_not_borrow_widgets() {
    let mut demo = Demo::new();
    demo.initialize().unwrap();
    demo.control_borrows = 0;
    assert!(terminal::dispatch(&mut demo, TerminalEvent::Resize(82, 25)));
    assert_eq!(demo.ui.size(), Size::new(82, 25));
    demo.tick(Instant::now());
    demo.focus_pane(PREVIEW);
    Surface::new(82, 25).draw(|frame| {
        assert_eq!(
            demo.prepare_screen(frame, 1, None)
                .panes
                .fixed_targets()
                .len(),
            2
        );
    });
    assert_eq!(demo.control_borrows, 0);
    assert_eq!(demo.state.focus.context().pane, PREVIEW);
    demo.current_actions();
    assert_eq!(demo.control_borrows, 1);
}

#[test]
fn runner_uses_session_theme_size_and_mode_aware_quit() {
    let mut demo = Demo::new();
    assert_eq!(demo.theme(), demo.ui.runtime.session().theme());
    assert_eq!(demo.mouse_tracking(), terminal::MouseTracking::Buttons);
    assert!(!demo.focus_reporting());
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
fn command_results_follow_the_origin_while_typing() {
    let mut demo = Demo::new();
    let render = |demo: &mut Demo| {
        let mut surface = Surface::new(100, 30);
        surface.draw(|frame| demo.draw_screen(frame, &[], |_, _, _, _| Line::default()));
        surface.text()
    };
    demo.focus_pane(COMMANDS);
    assert!(demo.input(Event::Paste("mark".into())));
    assert!(render(&mut demo).contains("Mark item"));
    demo.widgets.rule = Some((MARK, Availability::Unavailable));
    assert!(!render(&mut demo).contains("Mark item"));
    demo.widgets.rule = None;
    assert!(render(&mut demo).contains("Mark item"));
    assert!(demo.input(Event::Key(KeyCode::Enter.into())));
    assert_eq!(demo.message, Some((LIST, 1)));
}

#[test]
fn framework_panes_keep_local_input_and_respect_application_commands() {
    let mut demo = Demo::new();
    demo.action(Action::Custom("panes"), 1);
    Surface::new(100, 30).draw(|frame| terminal::draw(&mut demo, frame));
    assert_eq!(demo.ui.active_pane(&demo.state), PANE_CHOOSER);
    demo.widgets.rule = Some((OPEN, Availability::Unavailable));
    assert!(
        !demo
            .current_actions()
            .entries
            .iter()
            .any(|entry| entry.action == OPEN)
    );
    assert!(demo.action(OPEN, 1));
    assert_eq!(demo.action, None);
    assert!(terminal::dispatch(
        &mut demo,
        TerminalEvent::Key(KeyCode::Esc.into())
    ));
    assert_eq!(demo.ui.active_pane(&demo.state), LIST);
}

#[test]
fn disabled_actions_do_not_reach_direct_handlers_or_delegated_copy() {
    let mut demo = Demo::new();
    demo.widgets.rule = Some((OPEN, Availability::Unavailable));
    assert!(demo.action(OPEN, 4));
    assert!(demo.input(Event::Action(OPEN, 4)));
    assert_eq!(demo.action, None);
    demo.widgets.rule = Some((Action::Yank, Availability::Unavailable));
    demo.state.input.delegate_yank([LIST]);
    assert!(terminal::dispatch(
        &mut demo,
        TerminalEvent::Key(KeyCode::Char('y').into())
    ));
    assert_eq!(demo.action, None);
    assert!(demo.state.input.clipboard().take_copy().is_none());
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
    assert!(demo.ui.error().is_none());
    assert!(demo.action(Action::Custom("editPaneConfig"), 1));
    assert!(demo.ui.error().is_some());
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
fn editor_completion_consumes_only_the_request_that_started() {
    use std::io;
    let mut demo = Demo::new();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ui.myr");
    demo.ui.runtime = ConfigRuntime::load(App::definition(), Some(path), None, false).unwrap();

    demo.app_edit = true;
    demo.widgets.list.edit = true;
    let widget = demo.take_editor_request().unwrap();
    assert_eq!(widget.command.get_program(), "test-editor");
    demo.ui
        .runtime
        .open_editor(crate::layout::EditScope::File, None, "config-editor")
        .unwrap();
    assert!(demo.take_editor_request().is_none());
    assert!(demo.app_edit);
    demo.focus_pane(PREVIEW);
    demo.editor_finished(Err(io::Error::other("widget failed")));
    assert_eq!(demo.message.take(), Some((LIST, 42)));
    assert!(demo.ui.runtime.editor_active());

    let settings = demo.take_editor_request().unwrap();
    assert_eq!(settings.command.get_program(), "config-editor");
    assert!(demo.take_editor_request().is_none());
    assert!(demo.app_edit);
    demo.editor_finished(Err(io::Error::other("config failed")));
    assert!(!demo.ui.runtime.editor_active());
    assert!(demo.ui.error().unwrap().contains("config failed"));

    demo.focus_pane(HELP);
    let app = demo.take_editor_request().unwrap();
    assert_eq!(app.command.get_program(), "host-editor");
    assert!(demo.take_editor_request().is_none());
    demo.editor_finished(Err(io::Error::other("app failed")));
    demo.editor_finished(Err(io::Error::other("duplicate")));
    assert_eq!(demo.ui.error().as_deref(), Some("app failed"));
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
    assert!(demo.tick(Instant::now()));
    assert!(demo.ui.error().unwrap().contains("invalid.myr"));

    demo.ui.runtime = ConfigRuntime::load(App::definition(), None, None, true).unwrap();
    demo.ui.runtime.navigation_command("escapeEnter").unwrap();
    assert!(!demo.tick(Instant::now()));
    assert_eq!(
        demo.ui.runtime.configuration().app().navigation_keys.value,
        NavigationKeys::ShiftHjkl
    );
    assert_eq!(demo.widgets.list.configured, 0);

    demo.widgets.list.text = false;
    demo.state.focus.set_mode(Mode::Normal);
    assert!(demo.tick(Instant::now()));
    assert!(demo.ui.error().is_none());
    assert_eq!(
        demo.ui.runtime.configuration().app().navigation_keys.value,
        NavigationKeys::EscapeEnter
    );
    assert_eq!(demo.widgets.list.configured, 1);
    assert_eq!(demo.widgets.draft.configured, 1);
    assert!(!demo.tick(Instant::now()));
}

#[test]
fn rejected_widget_settings_preserve_capture_and_published_state() {
    let mut demo = Demo::new();
    demo.widgets.list.capture = true;
    assert!(demo.input(press(10, MouseButton::Left)));
    let before = demo.theme();
    let changes = parse("change.myr", "app {theme:'paper'}\nscreen home [preview]").unwrap();
    let busy = parse("change.myr", "screen home { title:\"Rejected\" } [preview]").unwrap();
    let rejected = App::definition().resolve(&busy.overrides).unwrap();
    let before_title = demo.state.screen().title().value.clone();
    assert!(
        demo.apply_config(rejected)
            .unwrap_err()
            .contains("Busy domain")
    );
    assert_eq!(demo.state.screen().title().value, before_title);
    assert_eq!(
        demo.state.input.captured_pointer(),
        Some((LIST, MouseButton::Left))
    );
    assert_eq!(demo.updates, 0);
    let bad = mismatched_preview().resolve(&changes.overrides).unwrap();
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
    assert_eq!(demo.updates, 0);
    let accepted = App::definition().resolve(&changes.overrides).unwrap();
    demo.apply_config(accepted).unwrap();
    assert_eq!(demo.updates, 1);
    assert!(demo.state.input.captured_pointer().is_none());
    assert_eq!(demo.message, Some((LIST, 17)));
    assert_eq!(demo.controls().active(), PREVIEW);
    assert_ne!(demo.theme(), before);
    assert_eq!(demo.widgets.list.configured, 0);
    assert_eq!(demo.widgets.preview.configured, 1);
}

struct Guarded {
    demo: Demo,
    diagnostic: Option<String>,
}

impl ConfiguredApplication for Guarded {
    type Message = (PaneId, usize);

    fn session(&self) -> &AppSession {
        &self.demo.ui
    }

    fn state(&mut self) -> (&mut AppSession, &mut ScreenSession<impl Sized>) {
        self.demo.state()
    }

    fn controls(&mut self) -> PaneControls<'_, impl PaneWidgets<Message = Self::Message>> {
        self.demo.controls()
    }

    fn render(&mut self, frame: &mut Frame) {
        self.demo.render(frame);
    }

    fn on_input(&mut self, event: Event) -> bool {
        if matches!(&event, Event::Key(key) if key.code == KeyCode::Char('y')) {
            self.demo
                .ui
                .switch_screen_with(
                    &mut self.demo.state,
                    "home",
                    |_, _| Ok(ScreenSetup::standard(ActionCatalog::default())?.focus(LIST)),
                    &mut self.demo.widgets,
                )
                .unwrap();
            return true;
        }
        self.widget_event(event)
    }

    fn message(&mut self, _: Self::Message) {
        panic!("Redirected press reached a widget")
    }

    fn set_error(&mut self, error: Option<String>) {
        self.diagnostic = error;
    }

    fn on_quit(&mut self) {
        self.set_error(Some("Save first".into()));
    }

    fn focus_pane(&mut self, id: PaneId) {
        if self.diagnostic.is_none() {
            return;
        }
        self.demo.state.screen = self
            .demo
            .ui
            .runtime
            .configuration()
            .screen("other")
            .unwrap()
            .clone();
        self.demo.focus_pane(id);
    }
}

#[test]
fn fallback_yank_cannot_start_again_after_a_same_name_switch_during_input() {
    let mut app = Guarded {
        demo: Demo::new(),
        diagnostic: None,
    };
    let context = app.demo.state.focus.context();
    terminal::dispatch(&mut app, TerminalEvent::Key(KeyCode::Char('y').into()));
    assert_eq!(app.demo.state.focus.context(), context);
    assert!(app.demo.widgets.list.configured > 0);
    assert!(!app.demo.state.input.clipboard().requested());
}

#[test]
fn rejected_and_redirected_presses_stop_even_when_the_new_screen_reuses_the_pane_id() {
    let mut app = Guarded {
        demo: Demo::new(),
        diagnostic: None,
    };
    assert!(app.input(press(74, MouseButton::Left)));
    assert_eq!(app.controls().active(), LIST);
    assert!(app.input(Event::Key(KeyCode::Char('q').into())));
    assert!(!app.finished());
    assert_eq!(app.diagnostic.as_deref(), Some("Save first"));
    assert!(app.session().error_line(None).is_none());
    assert!(app.input(press(74, MouseButton::Left)));
    assert_eq!(app.demo.state.screen.name(), "other");
    assert_eq!(app.controls().active(), PREVIEW);
    assert!(app.demo.widgets.list.presses.is_empty());
    assert!(app.demo.widgets.preview.presses.is_empty());
    app.session().finish();
    assert!(app.finished());
}
