use super::*;
use crate::{
    focus::{Kind, Mode},
    keys::Action,
    layout::*,
    screen::{ScreenDefinition, ScreenId},
};
use ratatui::layout::Size;
#[derive(Clone, Debug, PartialEq, Eq)]
struct Location(u8);
impl Route for Location {
    fn screen_id(&self) -> ScreenId {
        ScreenId(if self.0 == 0 { "library" } else { "reader" })
    }
}
struct Catalog;
impl ScreenCatalog for Catalog {
    type Route = Location;
    type State = String;
    fn definitions(&self) -> &[ScreenDefinition] {
        &[
            ScreenDefinition {
                id: ScreenId("library"),
                name: "library",
                description: "",
                parameters: &[],
            },
            ScreenDefinition {
                id: ScreenId("reader"),
                name: "reader",
                description: "",
                parameters: &[],
            },
        ]
    }
    fn load(&self, route: &Location) -> Result<String, String> {
        if route.0 == 99 {
            Err("Unavailable document".into())
        } else {
            Ok(format!("draft {}", route.0))
        }
    }
    fn title(&self, _: &Location, state: &String) -> String {
        state.clone()
    }
    fn resolve(&self, _: &str, _: &Location) -> Result<Location, String> {
        Err("unused".into())
    }
}
fn definition(details: bool) -> ApplicationDefinition {
    let panes = PaneCatalog::new(
        ["body", "details"]
            .map(|name| PaneSpec {
                id: PaneId(name),
                name: name.to_owned().into(),
                kind: Kind::Rows,
                minimum: Size::new(1, 1),
                widget: WidgetSettings::default(),
                defaults: PanePatch::default(),
            })
            .to_vec(),
    )
    .unwrap();
    let cells: &[&str] = if details {
        &["body", "details"]
    } else {
        &["body"]
    };
    ApplicationDefinition::new(
        panes,
        ["library", "reader"]
            .map(|name| ScreenSpec::new(name, LayoutSpec::new(GridSpec::rows(&[cells]))))
            .to_vec(),
    )
}
fn configuration(details: bool) -> Configuration {
    definition(details).resolve(&Overrides::default()).unwrap()
}
fn setup(_: &Location, _: &ResolvedScreen) -> Result<ScreenSetup, String> {
    Ok(ScreenSetup::new(
        ActionCatalog::default(),
        Keymap::new(vec![])?,
    ))
}

#[test]
fn standard_setup_extends_defaults_and_checks_numeric_shortcuts() {
    use crate::{
        actions::{ActionDefinition, Shortcut},
        event::{KeyCode, KeyEvent, KeyModifiers},
        focus::Context,
        keys::{Dispatch, Key, Keys},
    };
    let options = KeymapOptions {
        counted_motions: true,
    };
    let setup = ScreenSetup::standard_with(
        ActionCatalog::default(),
        options,
        [DefaultBindings::ScreenNavigation, DefaultBindings::Rows],
    )
    .unwrap();
    let context = Context {
        pane: PaneId("body"),
        kind: Kind::Rows,
        mode: Mode::Normal,
    };
    for action in [
        Action::QUIT,
        Action::Help,
        Action::FocusNext,
        Action::Parent,
    ] {
        assert!(
            setup.keymap.active(context).any(|b| b.action == action),
            "{action:?}"
        );
    }
    let mut keys = Keys::default();
    let mut press = |c| {
        keys.feed(
            &setup.keymap,
            context,
            KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE),
            std::time::Instant::now(),
        )
    };
    assert_eq!(press('3'), Dispatch::Pending);
    assert_eq!(press('j'), Dispatch::Action(Action::Down, Some(3)));
    let actions = ActionCatalog::new(vec![
        ActionDefinition::new(Action::Help, "Show help")
            .shortcut(Shortcut::new(vec![Key::char('3')])),
    ]);
    assert!(ScreenSetup::standard_with(actions, options, []).is_err());
}

#[cfg(feature = "layout-config")]
mod startup {
    use super::*;
    use crate::terminal::AppSession;

    const HELP: PaneId = PaneId("help");
    const COMMANDS: PaneId = PaneId("commands");
    const DETAILS: PaneId = PaneId("details");

    fn managed() -> (AppSession, RoutedSession<Location, String>) {
        let panes = PaneCatalog::new(
            ["body", "details", "confirm"]
                .map(|name| PaneSpec::new(PaneId(name), Kind::Rows, Size::new(1, 1)))
                .to_vec(),
        )
        .unwrap();
        let definition = parse("test.myr", "screen library { floating: ['details', 'confirm'] } [body]\nscreen reader [body details]")
            .unwrap().application(&panes).unwrap();
        let runtime = ConfigRuntime::load(definition, None, None, false).unwrap();
        let router = Router::new(Location(0), &Catalog).unwrap();
        AppSession::start_with_router(runtime, router, HELP, COMMANDS, |route, screen, _| {
            setup(route, screen)
        })
        .unwrap()
    }

    #[test]
    fn dismiss_reopens_an_outer_float_and_skips_unavailable_openers() {
        const CONFIRM: PaneId = PaneId("confirm");
        let (mut ui, mut screens) = managed();
        screens.focus.set_temporary_panes([DETAILS, CONFIRM]);
        for available in [true, false] {
            for id in [DETAILS, CONFIRM] {
                assert!(
                    ui.host
                        .open(id, screens.screen.layout(), ui.size(), &mut screens.focus)
                );
            }
            assert_eq!(screens.focus.origin(CONFIRM), Some(DETAILS));
            assert_eq!(screens.focus.origin(DETAILS), Some(PaneId("body")));
            assert!(!ui.host.open(
                PaneId("missing"),
                screens.screen.layout(),
                ui.size(),
                &mut screens.focus
            ));
            screens.focus.set_available(DETAILS, available);
            ui.dismiss_pane(&mut screens, CONFIRM);
            if available {
                assert_eq!(ui.host.floating(), Some(DETAILS));
                ui.dismiss_pane(&mut screens, DETAILS);
            }
            assert_eq!(ui.host.floating(), None);
            assert_eq!(ui.active_pane(&screens), PaneId("body"));
            assert_eq!(screens.focus.origin(DETAILS), None);
        }
    }

    #[test]
    fn only_a_completed_navigation_dismisses_an_opted_in_float() {
        use crate::terminal::PaneNavigation;
        use ScreenNavigation::*;
        for policy in [PaneNavigation::Restore, PaneNavigation::Dismiss] {
            let (mut ui, mut screens) = managed();
            let first = screens.current_id();
            let source = screens.screen().layout_source().clone();
            assert!(ui.host.open(
                DETAILS,
                screens.screen.layout(),
                ui.size(),
                &mut screens.focus
            ));
            let go =
                |ui: &mut AppSession, screens: &mut RoutedSession<Location, String>, target| {
                    ui.navigate(screens, target, &Catalog, |_, _, _| Ok(()))
                };
            assert!(go(&mut ui, &mut screens, Goto(Location(1))).is_err());
            ui.set_pane_navigation([DETAILS], policy);
            assert!(!go(&mut ui, &mut screens, Back).unwrap());
            assert!(!go(&mut ui, &mut screens, Goto(Location(0))).unwrap());
            assert!(go(&mut ui, &mut screens, Goto(Location(99))).is_err());
            assert!(
                ui.navigate(&mut screens, Goto(Location(2)), &Catalog, |_, _, _| Err(
                    Error::new(&source, "Invalid widgets")
                ))
                .is_err()
            );
            assert_eq!(screens.current_id(), first);
            assert_eq!(ui.host.floating(), Some(DETAILS));
            assert!(go(&mut ui, &mut screens, Goto(Location(1))).unwrap());
            assert_eq!(ui.host.floating(), None);
            ui.set_pane_navigation([DETAILS], PaneNavigation::DismissTo(PaneId("body")));
            assert!(screens.focus.focus(DETAILS));
            assert!(go(&mut ui, &mut screens, Back).unwrap());
            assert_eq!(
                ui.host.floating(),
                (policy == PaneNavigation::Restore).then_some(DETAILS)
            );
            assert!(go(&mut ui, &mut screens, Forward).unwrap());
            assert_eq!(ui.active_pane(&screens), PaneId("body"));
            assert!(
                ui.host
                    .open_floating(crate::focus::Target::new(DETAILS, Kind::Rows))
            );
            assert!(go(&mut ui, &mut screens, Back).is_err());
            assert_eq!(ui.host.floating(), Some(DETAILS));
        }
    }

    #[test]
    fn failed_destination_binding_preserves_focus_and_the_forward_branch() {
        use crate::{
            Widget,
            render::Frame,
            widget::{View, WidgetRef},
        };

        struct Wrong;
        impl Widget for Wrong {
            type Message = ();
            type Settings = bool;
            fn render(&mut self, _: &mut Frame, _: View) {}
            fn configure(&mut self, _: &bool) {}
        }
        struct Selector(bool);
        impl PaneWidgets for Selector {
            type Message = ();
            fn select(&mut self, id: PaneId) -> WidgetRef<'_, ()> {
                if id == DETAILS && self.0 {
                    WidgetRef::view(Wrong, std::convert::identity)
                } else {
                    WidgetRef::view(
                        crate::widget::Draw(|_: &mut Frame, _: View| {}),
                        crate::widget::no_message,
                    )
                }
            }
        }

        let router = Router::new(Location(0), &Catalog).unwrap();
        let runtime = ConfigRuntime::load(definition(true), None, None, false).unwrap();
        let setup = |route: &Location, screen: &ResolvedScreen, _| setup(route, screen);
        let (mut ui, mut screens) =
            AppSession::start_with_router(runtime, router, HELP, COMMANDS, setup).unwrap();
        let first = screens.current_id();
        screens.focus.focus(DETAILS);
        ui.navigate(
            &mut screens,
            ScreenNavigation::Visit(Location(1)),
            &Catalog,
            |_, _, settings| settings.configure(Selector(false)),
        )
        .unwrap();
        let second = screens.current_id();
        *screens.current_state_mut() = "saved".into();
        assert!(
            ui.navigate(
                &mut screens,
                ScreenNavigation::Back,
                &Catalog,
                |_, _, settings| settings.configure(Selector(false))
            )
            .unwrap()
        );
        for target in [
            ScreenNavigation::Goto(Location(2)),
            ScreenNavigation::Forward,
            ScreenNavigation::Jump(second),
        ] {
            let error = ui
                .navigate(&mut screens, target, &Catalog, |_, _, settings| {
                    settings.configure(Selector(true))
                })
                .unwrap_err();
            assert!(
                error.contains("reader")
                    && error.contains("details")
                    && error.contains("expected bool"),
                "{error}"
            );
            assert_eq!(screens.current_id(), first);
            assert_eq!(screens.history().count(), 2);
            assert!(screens.router().can_go_forward());
            assert_eq!(screens.screen.name(), "library");
            assert_eq!(screens.focus.context().pane, DETAILS);
        }
        assert!(
            ui.navigate(
                &mut screens,
                ScreenNavigation::Visit(Location(0)),
                &Catalog,
                |_, _, settings| settings.configure(Selector(true))
            )
            .is_err()
        );
        assert!(
            ui.navigate(
                &mut screens,
                ScreenNavigation::Forward,
                &Catalog,
                |_, state, settings| {
                    assert_eq!(state, "saved");
                    settings.configure(Selector(false))
                }
            )
            .unwrap()
        );
        assert_eq!(screens.current_id(), second);
    }

    #[test]
    fn managed_setup_sees_the_destination_and_reload_sees_the_current_route() {
        use ScreenNavigation::*;
        use std::{cell::RefCell, rc::Rc};
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ui.myr");
        let runtime = ConfigRuntime::load(definition(true), Some(path), None, false).unwrap();
        let router = Router::new(Location(0), &Catalog).unwrap();
        let seen = Rc::new(RefCell::new(Vec::new()));
        let log = seen.clone();
        let (mut ui, mut screens) = AppSession::start_with_router(
            runtime,
            router,
            HELP,
            COMMANDS,
            move |route, screen, has_path| {
                assert!(has_path);
                assert_eq!(route.screen_id().0, screen.name());
                log.borrow_mut().push(route.0);
                if route.0 == 42 {
                    return Err("Unavailable shortcuts".into());
                }
                setup(route, screen)
            },
        )
        .unwrap();
        let mut go = |screens: &mut RoutedSession<Location, String>, to| {
            ui.navigate(screens, to, &Catalog, |route, state, _| {
                assert_eq!(state, &format!("draft {}", route.0));
                Ok(())
            })
        };
        assert!(!go(&mut screens, Back).unwrap());
        assert!(!go(&mut screens, Goto(Location(0))).unwrap());
        for target in [Goto(Location(1)), Visit(Location(1)), Back, Back, Forward] {
            assert!(go(&mut screens, target).unwrap());
        }
        let first_reader = screens.current_id();
        assert!(go(&mut screens, Goto(Location(42))).is_err());
        assert!(go(&mut screens, Goto(Location(99))).is_err());
        assert_eq!(screens.current_id(), first_reader);
        assert!(screens.router().can_go_forward());
        let changed = configuration(false);
        let reader = changed.screen("reader").unwrap();
        let prepared = screens.prepare_reload(reader, true).unwrap();
        screens.install_reload(reader, prepared);
        assert_eq!(screens.current_id(), first_reader);
        assert_eq!(seen.borrow().as_slice(), [0, 1, 1, 1, 0, 1, 42, 99, 1]);
    }

    #[test]
    fn current_visit_wins_over_start_screen_and_keeps_its_state_and_focus() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ui.myr");
        std::fs::write(&path, "app { startScreen: 'library' }").unwrap();
        let runtime = ConfigRuntime::load(definition(true), Some(path), None, false).unwrap();
        assert_eq!(
            runtime.configuration().start_screen().unwrap().name(),
            "library"
        );
        let mut router = Router::new(Location(0), &Catalog).unwrap();
        router.visit(Location(1), &Catalog).unwrap();
        router.current_mut().state = "unsaved".into();
        let id = router.current_id();
        router.visit(Location(1), &Catalog).unwrap();
        assert!(router.back());

        let (ui, mut screens) = AppSession::start_with_router(
            runtime,
            router,
            HELP,
            COMMANDS,
            |route, screen, has_path| {
                assert_eq!(route, &Location(1));
                assert_eq!(screen.name(), "reader");
                assert!(has_path);
                Ok(setup(route, screen)?.focus(DETAILS))
            },
        )
        .unwrap();
        assert_eq!(ui.utilities.origin(), DETAILS);
        assert_eq!(screens.focus.context().pane, DETAILS);
        assert!(screens.router().can_go_back());
        for (direction, expected) in [
            (ScreenNavigation::Forward, PaneId("body")),
            (ScreenNavigation::Back, DETAILS),
        ] {
            assert!(
                screens
                    .navigate(
                        direction,
                        &Catalog,
                        ui.runtime.configuration(),
                        &ui.host,
                        setup,
                        |_, _, _| Ok(())
                    )
                    .unwrap()
            );
            assert_eq!(screens.focus.context().pane, expected);
        }
        assert_eq!(screens.current_id(), id);
        assert_eq!(screens.current().state, "unsaved");
    }

    #[test]
    fn utilities_return_to_the_first_available_pane_when_the_preferred_one_is_missing() {
        let runtime = ConfigRuntime::load(definition(false), None, None, false).unwrap();
        let router = Router::new(Location(0), &Catalog).unwrap();
        let (ui, screens) = AppSession::start_with_router(
            runtime,
            router,
            HELP,
            COMMANDS,
            |route, screen, has_path| {
                assert!(!has_path);
                Ok(setup(route, screen)?.focus(DETAILS))
            },
        )
        .unwrap();
        assert_eq!(screens.focus.context().pane, PaneId("body"));
        assert_eq!(ui.utilities.origin(), PaneId("body"));
    }

    #[test]
    fn startup_errors_identify_the_layout_or_missing_route() {
        let router = Router::new(Location(1), &Catalog).unwrap();
        let mut definition = definition(true);
        let runtime = ConfigRuntime::load(definition.clone(), None, None, false).unwrap();
        let source = runtime
            .configuration()
            .screen("reader")
            .unwrap()
            .layout_source()
            .clone();
        let failed = AppSession::start_with_router(runtime, router, HELP, COMMANDS, |_, _, _| {
            Err("Conflicting shortcuts".into())
        });
        assert_eq!(
            failed.err().unwrap(),
            Error::new(&source, "Conflicting shortcuts")
        );

        definition.screens.truncate(1);
        let runtime = ConfigRuntime::load(definition, None, None, false).unwrap();
        let router = Router::new(Location(1), &Catalog).unwrap();
        let missing = AppSession::start_with_router(runtime, router, HELP, COMMANDS, |_, _, _| {
            panic!("Resolve the route before setup")
        });
        let error = missing.err().unwrap();
        assert_eq!(error.source.name, "reader");
        assert!(error.message.contains("reader"));
    }
}

#[test]
fn refreshing_visits_checks_forward_history_before_changing_the_current_screen() {
    let router = Router::new(Location(0), &Catalog).unwrap();
    let config = configuration(true);
    let mut session = RoutedSession::new(router, &config, setup).unwrap();
    let host = PaneHost::default();
    session
        .navigate(
            ScreenNavigation::Visit(Location(1)),
            &Catalog,
            &config,
            &host,
            setup,
            |_, _, _| Ok(()),
        )
        .unwrap();
    session
        .navigate(
            ScreenNavigation::Back,
            &Catalog,
            &config,
            &host,
            setup,
            |_, _, _| Ok(()),
        )
        .unwrap();
    session.focus.focus(PaneId("details"));
    let reduced = configuration(false);
    let error = session
        .refresh_visits(&reduced, setup, |_, screen| {
            if screen.name() == "reader" {
                return Err(Error::new(
                    screen.layout_source(),
                    "Cannot apply reader settings",
                ));
            }
            Ok(|state: &mut String| state.clear())
        })
        .unwrap_err();
    assert!(error.contains("Cannot apply reader settings"));
    assert_eq!(session.current().state, "draft 0");
    assert_eq!(session.focus.context().pane, PaneId("details"));
    assert!(session.router().can_go_forward());

    session
        .refresh_visits(&reduced, setup, |_, screen| {
            let suffix = screen.name().to_owned();
            Ok(move |state: &mut String| state.push_str(&suffix))
        })
        .unwrap();
    assert_eq!(session.focus.context().pane, PaneId("body"));
    assert_eq!(
        session
            .history()
            .map(|v| v.screen.state.as_str())
            .collect::<Vec<_>>(),
        ["draft 0library", "draft 1reader"]
    );
}

#[test]
fn inactive_settings_cover_both_directions_without_rebinding_the_current_widget() {
    let config = configuration(true);
    let mut router = Router::new(Location(0), &Catalog).unwrap();
    router.visit(Location(1), &Catalog).unwrap();
    router.visit(Location(2), &Catalog).unwrap();
    assert!(router.back());
    let mut screens = RoutedSession::new(router, &config, setup).unwrap();
    let apply = screens
        .prepare_inactive(&config, |state, _| {
            assert_ne!(state, "draft 1");
            Ok(|value: &mut String| value.push('!'))
        })
        .unwrap();
    assert!(
        screens
            .history()
            .all(|visit| !visit.screen.state.ends_with('!'))
    );
    apply(&mut screens);
    assert_eq!(
        screens
            .history()
            .map(|visit| visit.screen.state.as_str())
            .collect::<Vec<_>>(),
        ["draft 0!", "draft 1", "draft 2!"]
    );
}

#[test]
fn screen_visits_restore_focus_and_modes_without_reloading_widgets() {
    let config = configuration(true);
    let router = Router::new(Location(0), &Catalog).unwrap();
    let mut session = RoutedSession::new(router, &config, setup).unwrap();
    let host = PaneHost::default();
    session.focus.focus(PaneId("details"));
    session.focus.set_mode(Mode::Visual);
    *session.current_state_mut() = "retained selection".into();
    session
        .navigate(
            ScreenNavigation::Goto(Location(1)),
            &Catalog,
            &config,
            &host,
            setup,
            |_, _, _| Ok(()),
        )
        .unwrap();
    assert_eq!(session.focus.context().pane, PaneId("body"));
    session
        .navigate(
            ScreenNavigation::Back,
            &Catalog,
            &config,
            &host,
            setup,
            |_, _, _| Ok(()),
        )
        .unwrap();
    assert_eq!(session.focus.context().pane, PaneId("details"));
    assert_eq!(session.focus.context().mode, Mode::Visual);
    assert_eq!(session.current().state, "retained selection");
    session
        .navigate(
            ScreenNavigation::Forward,
            &Catalog,
            &config,
            &host,
            setup,
            |_, _, _| Ok(()),
        )
        .unwrap();
    assert_eq!(session.screen.name(), "reader");
    assert_eq!(session.history().count(), 2);
    let root = session.history().next().unwrap().id;
    session
        .navigate(
            ScreenNavigation::Jump(root),
            &Catalog,
            &config,
            &host,
            setup,
            |_, _, _| Ok(()),
        )
        .unwrap();
    session
        .navigate(
            ScreenNavigation::Goto(Location(2)),
            &Catalog,
            &config,
            &host,
            setup,
            |_, _, _| Ok(()),
        )
        .unwrap();
    assert_eq!(session.history().count(), 2);
    assert!(session.state_mut(root).is_some());
}
#[test]
fn failed_navigation_and_failed_configuration_leave_the_active_ui_intact() {
    let config = configuration(true);
    let router = Router::new(Location(0), &Catalog).unwrap();
    let mut session = RoutedSession::new(router, &config, setup).unwrap();
    let host = PaneHost::default();
    session.focus.focus(PaneId("details"));
    let id = session.current_id();
    assert!(
        session
            .navigate(
                ScreenNavigation::Goto(Location(99)),
                &Catalog,
                &config,
                &host,
                setup,
                |_, _, _| Ok(())
            )
            .is_err()
    );
    assert!(
        session
            .navigate(
                ScreenNavigation::Goto(Location(1)),
                &Catalog,
                &config,
                &host,
                |_, _| Err("Bad bindings".into()),
                |_, _, _| Ok(())
            )
            .is_err()
    );
    assert!(
        session
            .refresh(&configuration(false), |_, _| Err("Bad bindings".into()))
            .is_err()
    );
    assert_eq!(session.current_id(), id);
    assert_eq!(session.history().count(), 1);
    assert_eq!(session.focus.context().pane, PaneId("details"));
    assert!(session.screen.pane(PaneId("details")).is_some());
    session.refresh(&configuration(false), setup).unwrap();
    assert_eq!(session.focus.context().pane, PaneId("body"));
    assert_eq!(session.current_id(), id);
}
#[test]
fn widget_edit_holds_the_visit_but_allows_local_focus_and_no_op_navigation() {
    struct Editor;
    impl crate::Widget for Editor {
        type Settings = ();
        type Message = ();
        fn render(&mut self, _: &mut crate::render::Frame, _: crate::widget::View) {}
        fn configure(&mut self, _: &()) {}
        fn take_editor_request(&mut self) -> Option<crate::editor::Request> {
            Some(crate::editor::Request::new(std::process::Command::new(
                "test-editor",
            )))
        }
    }

    let config = configuration(true);
    let host = PaneHost::default();
    let body = PaneId("body");
    let mut router = Router::new(Location(1), &Catalog).unwrap();
    let first = router.current_id();
    router.visit(Location(1), &Catalog).unwrap();
    let owner = router.current_id();
    router.visit(Location(2), &Catalog).unwrap();
    assert!(router.back());
    let mut session = RoutedSession::new(router, &config, setup).unwrap();
    let navigate = |s: &mut RoutedSession<Location, String>, to| {
        s.navigate(to, &Catalog, &config, &host, setup, |_, _, _| Ok(()))
    };
    session
        .input
        .take_editor_request(body, &mut Editor)
        .unwrap();
    session.focus.focus(PaneId("details"));
    for to in [
        ScreenNavigation::Goto(Location(1)),
        ScreenNavigation::Jump(owner),
    ] {
        assert!(!navigate(&mut session, to).unwrap());
    }
    for to in [
        ScreenNavigation::Back,
        ScreenNavigation::Forward,
        ScreenNavigation::Jump(first),
        ScreenNavigation::Goto(Location(3)),
    ] {
        assert!(navigate(&mut session, to).unwrap_err().contains("edit"));
    }
    assert!(
        session
            .navigate(
                ScreenNavigation::Visit(Location(1)),
                &Catalog,
                &config,
                &host,
                setup,
                |_, _, _| Ok(())
            )
            .is_err()
    );
    assert_eq!(session.current_id(), owner);
    assert_eq!(session.focus.context().pane, PaneId("details"));
    session
        .input
        .editor_finished(Err(std::io::Error::other("test")), |pane| {
            assert_eq!(pane, body);
            Editor
        })
        .unwrap();
    for to in [
        ScreenNavigation::Forward,
        ScreenNavigation::Back,
        ScreenNavigation::Jump(first),
        ScreenNavigation::Goto(Location(3)),
    ] {
        assert!(navigate(&mut session, to).unwrap());
    }
    session
        .navigate(
            ScreenNavigation::Visit(Location(3)),
            &Catalog,
            &config,
            &host,
            setup,
            |_, _, _| Ok(()),
        )
        .unwrap();
}

#[test]
fn navigation_requires_the_host_to_finish_its_floating_task() {
    let config = configuration(true);
    let router = Router::new(Location(0), &Catalog).unwrap();
    let mut session = RoutedSession::new(router, &config, setup).unwrap();
    let mut host = PaneHost::default();
    let panes = PaneCatalog::new(
        ["body", "details"]
            .map(|name| PaneSpec {
                id: PaneId(name),
                name: name.to_owned().into(),
                kind: Kind::Rows,
                minimum: Size::new(1, 1),
                widget: WidgetSettings::default(),
                defaults: PanePatch::default(),
            })
            .to_vec(),
    )
    .unwrap();
    let mut layout = LayoutSpec::new(GridSpec::rows(&[&["body"]]));
    layout.variants.push((
        Condition::Compare(Dimension::Cols, Comparison::Greater, 100).into(),
        GridSpec::rows(&[&["body", "details"]]).into(),
    ));
    let small = ApplicationDefinition::new(panes, vec![ScreenSpec::new("library", layout)])
        .resolve(&Overrides::default())
        .unwrap();
    host.open(
        PaneId("details"),
        small.screen("library").unwrap().layout(),
        Size::new(80, 24),
        &mut session.focus,
    );
    assert!(host.floating().is_some());
    assert!(
        session
            .navigate(
                ScreenNavigation::Goto(Location(1)),
                &Catalog,
                &config,
                &host,
                setup,
                |_, _, _| Ok(())
            )
            .is_err()
    );
    assert_eq!(session.current().route(), &Location(0));
    assert_eq!(session.screen().name(), "library");
    assert!(host.navigate(&mut session.focus, Action::Escape));
}

#[cfg(feature = "layout-config")]
#[test]
fn only_successful_navigation_expires_deferred_copies_and_preserves_committed_writes() {
    let config = configuration(true);
    let router = Router::new(Location(1), &Catalog).unwrap();
    let mut session = RoutedSession::new(router, &config, setup).unwrap();
    let host = PaneHost::default();
    let navigate = |session: &mut RoutedSession<Location, String>, to| {
        session.navigate(to, &Catalog, &config, &host, setup, |_, _, _| Ok(()))
    };
    let body = PaneId("body");
    let activation = session.input.activation();
    let clipboard = session.input.clipboard();
    clipboard.yank(body, || Some("already copied".into()));
    clipboard.request("reader", body);
    assert!(navigate(&mut session, ScreenNavigation::Visit(Location(99))).is_err());
    assert!(!navigate(&mut session, ScreenNavigation::Goto(Location(1))).unwrap());
    assert_eq!(session.input.activation(), activation);
    assert!(session.input.clipboard().requested());

    for step in [
        ScreenNavigation::Visit(Location(1)),
        ScreenNavigation::Back,
        ScreenNavigation::Forward,
    ] {
        let activation = session.input.activation();
        session.input.clipboard().request("reader", body);
        assert!(navigate(&mut session, step).unwrap());
        assert_ne!(session.input.activation(), activation);
        assert_eq!(session.screen().name(), "reader");
        assert!(!session.input.clipboard().requested());
        assert!(session.input.clipboard().take_yanked().is_none());
    }
    assert_eq!(
        session.input.clipboard().take_copy().as_deref(),
        Some("already copied")
    );
}

#[test]
fn explicit_repeat_visits_keep_navigation_guards_and_independent_state() {
    let config = configuration(true);
    let router = Router::new(Location(1), &Catalog)
        .unwrap()
        .protect_history_with(|state| state == "pending");
    let mut session = RoutedSession::new(router, &config, setup).unwrap();
    let host = PaneHost::default();
    let opening = session.current_id();
    *session.current_state_mut() = "halfway".into();
    session.focus.focus(PaneId("details"));
    assert!(
        !session
            .navigate(
                ScreenNavigation::Goto(Location(1)),
                &Catalog,
                &config,
                &host,
                setup,
                |_, _, _| Ok(()),
            )
            .unwrap()
    );
    assert!(
        session
            .navigate(
                ScreenNavigation::Visit(Location(1)),
                &Catalog,
                &config,
                &host,
                |_, _| Err("invalid setup".into()),
                |_, _, _| Ok(())
            )
            .is_err()
    );
    assert!(
        session
            .navigate(
                ScreenNavigation::Visit(Location(99)),
                &Catalog,
                &config,
                &host,
                setup,
                |_, _, _| Ok(())
            )
            .is_err()
    );
    assert_eq!(session.current_id(), opening);
    assert_eq!(session.history().count(), 1);
    session
        .navigate(
            ScreenNavigation::Visit(Location(1)),
            &Catalog,
            &config,
            &host,
            setup,
            |_, _, _| Ok(()),
        )
        .unwrap();
    let next = session.current_id();
    assert_ne!(opening, next);
    assert_eq!(session.current().state, "draft 1");
    assert_eq!(session.focus.context().pane, PaneId("body"));
    *session.current_state_mut() = "pending".into();
    assert!(
        session
            .navigate(
                ScreenNavigation::Back,
                &Catalog,
                &config,
                &host,
                setup,
                |_, _, _| Ok(())
            )
            .unwrap()
    );
    assert_eq!(session.current_id(), opening);
    assert_eq!(session.focus.context().pane, PaneId("details"));
    assert_eq!(session.current().state, "halfway");
    assert!(
        session
            .navigate(
                ScreenNavigation::Visit(Location(1)),
                &Catalog,
                &config,
                &host,
                setup,
                |_, _, _| Ok(())
            )
            .is_err()
    );
    assert!(
        session
            .navigate(
                ScreenNavigation::Forward,
                &Catalog,
                &config,
                &host,
                setup,
                |_, _, _| Ok(())
            )
            .unwrap()
    );
    assert_eq!(session.current_id(), next);
    assert_eq!(session.current().state, "pending");
}

#[test]
fn pruning_keeps_focus_and_updates_only_on_retained_visits() {
    let config = configuration(true);
    let router = Router::new(Location(0), &Catalog)
        .unwrap()
        .protect_history_with(|draft| draft == "protected")
        .with_history_limit(std::num::NonZeroUsize::new(2).unwrap());
    let mut session = RoutedSession::new(router, &config, setup).unwrap();
    let host = PaneHost::default();
    let navigate = |session: &mut RoutedSession<Location, String>, to| {
        session
            .navigate(to, &Catalog, &config, &host, setup, |_, _, _| Ok(()))
            .unwrap()
    };
    let first = session.current_id();
    session.focus.focus(PaneId("details"));
    *session.current_state_mut() = "protected".into();
    assert!(navigate(&mut session, ScreenNavigation::Goto(Location(1))));
    let pruned = session.current_id();
    assert!(navigate(&mut session, ScreenNavigation::Visit(Location(1))));
    assert!(navigate(&mut session, ScreenNavigation::Visit(Location(1))));
    assert!(session.state_mut(pruned).is_none());
    assert!(!navigate(&mut session, ScreenNavigation::Jump(pruned)));
    session.state_mut(first).unwrap().push_str(" update");
    assert!(navigate(&mut session, ScreenNavigation::Jump(first)));
    assert_eq!(session.focus.context().pane, PaneId("details"));
    assert_eq!(session.current().state, "protected update");
    assert_eq!(session.screen().name(), "library");
}
