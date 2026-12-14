use myr::screen::{Destination, Route, Router, ScreenCatalog, ScreenDefinition, ScreenId};
use std::cell::Cell;

#[derive(Clone, Debug, PartialEq, Eq)]
enum TestRoute {
    Home,
    Record(u8),
    MissingDefinition,
}
impl Route for TestRoute {
    fn screen_id(&self) -> ScreenId {
        ScreenId(match self {
            Self::Home => "home",
            Self::Record(_) => "record",
            Self::MissingDefinition => "missing",
        })
    }
}
struct Catalog {
    definitions: Vec<ScreenDefinition>,
    titles: Vec<&'static str>,
    loads: Cell<usize>,
    parent_override: Option<TestRoute>,
    completions: Option<Vec<Destination<TestRoute>>>,
}
impl Catalog {
    fn new() -> Self {
        Self {
            definitions: vec![
                ScreenDefinition {
                    id: ScreenId("home"),
                    name: "home",
                    description: "Home",
                    parameters: &[],
                },
                ScreenDefinition {
                    id: ScreenId("record"),
                    name: "record",
                    description: "Record",
                    parameters: &["id"],
                },
            ],
            titles: vec!["Same title", "Same title"],
            loads: Cell::new(0),
            parent_override: None,
            completions: None,
        }
    }
}
impl ScreenCatalog for Catalog {
    type Route = TestRoute;
    type State = String;
    fn definitions(&self) -> &[ScreenDefinition] {
        &self.definitions
    }
    fn load(&self, route: &TestRoute) -> Result<String, String> {
        self.loads.set(self.loads.get() + 1);
        match route {
            TestRoute::Home | TestRoute::Record(1..=2) => Ok(String::new()),
            _ => Err("Missing record".into()),
        }
    }
    fn parent(&self, route: &TestRoute) -> Option<TestRoute> {
        match route {
            TestRoute::Record(1) => Some(self.parent_override.clone().unwrap_or(TestRoute::Home)),
            TestRoute::Record(2) => Some(TestRoute::Record(1)),
            _ => None,
        }
    }
    fn title(&self, route: &TestRoute, _: &String) -> String {
        match route {
            TestRoute::Record(id) => self.titles[usize::from(*id) - 1].into(),
            _ => "Home".into(),
        }
    }
    fn resolve(&self, input: &str, _: &TestRoute) -> Result<TestRoute, String> {
        match input {
            "home" => Ok(TestRoute::Home),
            "record 1" => Ok(TestRoute::Record(1)),
            "record 2" => Ok(TestRoute::Record(2)),
            _ => Err("Use record <id>".into()),
        }
    }
    fn complete(&self, input: &str, _: &TestRoute) -> Vec<Destination<TestRoute>> {
        if let Some(completions) = &self.completions {
            return completions.clone();
        }
        if input == "record " {
            (1..=2)
                .map(|id| Destination {
                    input: format!("record {id}"),
                    description: self.titles[usize::from(id) - 1].into(),
                    route: Some(TestRoute::Record(id)),
                })
                .collect()
        } else {
            vec![Destination {
                input: "record ".into(),
                description: "Record <id>".into(),
                route: None,
            }]
        }
    }
}

#[test]
fn routes_load_atomically_and_retain_view_state_independently_of_titles() {
    let mut catalog = Catalog::new();
    let mut router = Router::new(TestRoute::Home, &catalog).unwrap();
    router.goto_input("record 1", &catalog).unwrap();
    router.current_mut().state = "draft and scroll state".into();
    assert!(!router.goto(TestRoute::Record(1), &catalog).unwrap());
    assert_eq!(catalog.loads.get(), 2, "The current route is not reloaded");
    router.goto_input("record 2", &catalog).unwrap();
    assert_eq!(router.title(&catalog), "Same title");
    assert_eq!(router.current().route(), &TestRoute::Record(2));
    assert!(router.back());
    assert_eq!(router.current().state, "draft and scroll state");
    assert!(router.can_go_forward());
    for route in [TestRoute::Record(99), TestRoute::MissingDefinition] {
        assert!(router.goto(route, &catalog).is_err());
        assert_eq!(router.current().route(), &TestRoute::Record(1));
        assert_eq!(router.current().state, "draft and scroll state");
        assert!(
            router.can_go_forward(),
            "Failed load must not erase forward history"
        );
    }
    assert!(router.goto_input("record invalid", &catalog).is_err());
    catalog.titles[0] = "Renamed record";
    assert_eq!(router.title(&catalog), "Renamed record");
    assert_eq!(router.current().route(), &TestRoute::Record(1));
    assert!(router.forward());
    assert_eq!(router.current().route(), &TestRoute::Record(2));
    assert!(router.back());
    router.goto(TestRoute::Home, &catalog).unwrap();
    assert!(!router.can_go_forward());
    assert!(router.back());
    assert_eq!(router.current().state, "draft and scroll state");
}

#[test]
fn definitions_validate_and_parameter_completion_stays_outside_commands() {
    let mut catalog = Catalog::new();
    assert_eq!(catalog.definitions()[1].usage(), "record <id>");
    let partial = catalog.complete("rec", &TestRoute::Home);
    assert!(partial[0].route.is_none());
    let targets = catalog.complete(&partial[0].input, &TestRoute::Home);
    assert_eq!(targets[0].route, Some(TestRoute::Record(1)));
    assert_eq!(targets[1].route, Some(TestRoute::Record(2)));
    assert_eq!(catalog.definitions().len(), 2);
    for (input, expected) in [
        ("goto", None),
        ("goto record 2", Some("record 2")),
        ("goto ", Some("")),
        (" goto\t record 1", Some("record 1")),
        ("gotorecord 2", None),
    ] {
        assert_eq!(myr::commands::arguments(input, "goto"), expected);
    }
    catalog.definitions[1].name = "home";
    assert!(Router::new(TestRoute::Home, &catalog).is_err());
    catalog.definitions[1].name = "record";
    catalog.definitions[1].id = ScreenId("home");
    assert!(Router::new(TestRoute::Home, &catalog).is_err());
    catalog.definitions[1].id = ScreenId("record");
    catalog.definitions[1].name = "Record with spaces";
    assert!(Router::new(TestRoute::Home, &catalog).is_err());
}

#[test]
fn history_jumps_restore_visits_without_loading_or_reusing_discarded_ids() {
    let catalog = Catalog::new();
    let mut router = Router::new(TestRoute::Home, &catalog).unwrap();
    router.goto(TestRoute::Record(1), &catalog).unwrap();
    router.current_mut().state = "retained draft".into();
    router.goto(TestRoute::Record(2), &catalog).unwrap();
    router.goto(TestRoute::Record(1), &catalog).unwrap();
    let visits = router.history().map(|entry| entry.id).collect::<Vec<_>>();
    assert_eq!(visits.len(), 4);
    assert!(router.jump(visits[1]));
    assert_eq!(router.current().state, "retained draft");
    assert_eq!(catalog.loads.get(), 4);
    assert_eq!(router.history().count(), 4);
    assert_eq!(router.history().filter(|entry| entry.is_current).count(), 1);
    assert!(!router.jump(visits[1]));
    assert!(router.forward());
    assert_eq!(router.current().route(), &TestRoute::Record(2));
    assert!(router.jump(visits[3]));
    assert!(router.current().state.is_empty());
    assert!(router.jump(visits[1]));
    router.goto(TestRoute::Home, &catalog).unwrap();
    let replacement = router.history().last().unwrap().id;
    assert!(!visits.contains(&replacement));
    for discarded in &visits[2..] {
        assert!(!router.jump(*discarded));
        assert_eq!(router.current().route(), &TestRoute::Home);
    }
    assert!(!router.can_go_forward());
    assert_eq!(router.history().count(), 3);
}

#[test]
fn command_aliases_resolve_to_one_canonical_row_and_reject_conflicts() {
    use myr::{
        commands::{Command, Commands},
        input::TextInput,
        keys::Action,
    };
    let history =
        || Command::new("history", "Browse visits", Action::Custom("history")).aliases(&["h"]);
    let commands = Commands::new(vec![
        history(),
        Command::new("help", "Show help", Action::Help),
    ])
    .unwrap();
    for input in ["h", " h ", "history"] {
        let picker = commands.complete(&TextInput::new(input));
        assert_eq!(picker.rows.ids().len(), 1);
        assert_eq!(picker.current().unwrap().label, "history");
        assert_eq!(picker.query.value(), input);
    }
    assert_eq!(commands.entries().len(), 2);
    assert!(
        Commands::new(vec![
            history(),
            Command::new("history", "Missing alias", Action::Custom("history"))
        ])
        .is_err()
    );
    for conflict in [
        Command::new("h", "Another name", Action::Help),
        Command::new("help", "Another alias", Action::Help).aliases(&["h"]),
        Command::new("help", "Invalid alias", Action::Help).aliases(&["not valid"]),
    ] {
        assert!(Commands::new(vec![history(), conflict]).is_err());
    }
}

#[test]
fn parent_navigation_uses_hierarchy_not_visit_order_and_records_the_visit() {
    let mut catalog = Catalog::new();
    let mut router = Router::new(TestRoute::Record(2), &catalog).unwrap();
    assert_eq!(
        router.ancestry(&catalog).unwrap(),
        vec![TestRoute::Home, TestRoute::Record(1), TestRoute::Record(2)]
    );
    assert_eq!(router.history().count(), 1);
    assert!(router.go_parent(&catalog).unwrap());
    assert_eq!(router.current().route(), &TestRoute::Record(1));
    assert_eq!(router.history().count(), 2);
    router.current_mut().state = "parent draft".into();
    router.goto(TestRoute::Record(2), &catalog).unwrap();
    assert!(router.back());
    let count = router.history().count();
    for invalid in [
        TestRoute::Record(1),
        TestRoute::Record(2),
        TestRoute::MissingDefinition,
        TestRoute::Record(99),
    ] {
        catalog.parent_override = Some(invalid);
        assert!(router.go_parent(&catalog).is_err());
        assert_eq!(router.current().route(), &TestRoute::Record(1));
        assert_eq!(router.current().state, "parent draft");
        assert_eq!(router.history().count(), count);
        assert!(router.can_go_forward());
    }
    catalog.parent_override = None;
    assert!(router.go_parent(&catalog).unwrap());
    assert_eq!(router.current().route(), &TestRoute::Home);
    assert!(!router.can_go_forward());
    let count = router.history().count();
    assert!(!router.go_parent(&catalog).unwrap());
    assert_eq!(router.history().count(), count);
    assert!(router.back());
    assert_eq!(router.current().route(), &TestRoute::Record(1));
}

#[test]
fn guarded_visits_preserve_forward_drafts_until_explicitly_saved_or_discarded() {
    let catalog = Catalog::new();
    let mut router = Router::new(TestRoute::Home, &catalog)
        .unwrap()
        .protect_history_with(|s| s == "dirty");
    let origin = router.current_id();
    router.goto(TestRoute::Record(1), &catalog).unwrap();
    router.current_mut().state = "dirty".into();
    let draft = router.current_id();
    router.back();
    assert!(router.goto(TestRoute::Record(2), &catalog).is_err());
    assert_eq!(router.current_id(), origin);
    assert_eq!(router.history().count(), 2);
    assert!(router.can_go_forward());
    assert_eq!(router.screen_mut(draft).unwrap().state, "dirty");
    router.screen_mut(draft).unwrap().state = "saved".into();
    assert!(router.goto(TestRoute::Record(2), &catalog).unwrap());
    assert!(router.screen_mut(draft).is_none());
}

#[test]
fn history_limit_keeps_protected_visits_until_the_next_successful_load_after_release() {
    let catalog = Catalog::new();
    let mut router = Router::new(TestRoute::Home, &catalog)
        .unwrap()
        .with_history_limit(std::num::NonZeroUsize::MIN)
        .protect_history_with(|s| !s.is_empty());
    let root = router.current_id();
    router.current_mut().state = "dirty".into();
    router.goto(TestRoute::Record(1), &catalog).unwrap();
    let pending = router.current_id();
    router.current_mut().state = "pending".into();
    router.goto(TestRoute::Record(2), &catalog).unwrap();
    let newest = router.current_id();
    assert!(router.jump(root));
    assert!(router.goto(TestRoute::Record(2), &catalog).is_err());
    assert!(router.forward());
    assert_eq!(router.current_id(), pending);
    router.current_mut().state.clear();
    assert!(router.forward());
    assert!(!router.goto(TestRoute::Record(2), &catalog).unwrap());
    assert!(router.goto(TestRoute::Record(99), &catalog).is_err());
    assert_eq!(router.history().count(), 3);
    router.goto(TestRoute::Record(1), &catalog).unwrap();
    assert!(router.current_id() > newest);
    assert!(!router.jump(pending));
    assert!(router.screen_mut(newest).is_none());
    assert!(router.back());
    assert_eq!(router.current_id(), root);
    assert_eq!(router.current().state, "dirty");
    router.current_mut().state.clear();
    assert!(router.forward());
    router.goto(TestRoute::Home, &catalog).unwrap();
    assert!(!router.can_go_back());
    assert!(!router.jump(root));
}

mod retention {
    use super::*;
    use std::{num::NonZeroUsize, rc::Rc};

    const BYTES: usize = 4096;

    struct Visit {
        payload: Box<[u8]>,
        live_bytes: Rc<Cell<usize>>,
        draft: bool,
    }
    impl Drop for Visit {
        fn drop(&mut self) {
            self.live_bytes
                .set(self.live_bytes.get() - self.payload.len());
        }
    }
    struct MeasuredCatalog {
        routes: Catalog,
        live_bytes: Rc<Cell<usize>>,
    }
    impl ScreenCatalog for MeasuredCatalog {
        type Route = TestRoute;
        type State = Visit;

        fn definitions(&self) -> &[ScreenDefinition] {
            self.routes.definitions()
        }
        fn load(&self, route: &TestRoute) -> Result<Visit, String> {
            self.routes.load(route)?;
            let payload = vec![0; BYTES].into_boxed_slice();
            self.live_bytes.set(self.live_bytes.get() + payload.len());
            Ok(Visit {
                payload,
                live_bytes: self.live_bytes.clone(),
                draft: false,
            })
        }
        fn title(&self, _: &TestRoute, _: &Visit) -> String {
            "Visit".into()
        }
        fn resolve(&self, input: &str, current: &TestRoute) -> Result<TestRoute, String> {
            self.routes.resolve(input, current)
        }
        fn complete(&self, input: &str, current: &TestRoute) -> Vec<Destination<TestRoute>> {
            self.routes.complete(input, current)
        }
    }

    #[test]
    fn history_payload_bytes_before_and_after_branching_halfway_back() {
        for visits in [100, 1_000, 5_000] {
            let half = visits / 2;
            for limit in [None, NonZeroUsize::new(half + 1)] {
                let catalog = MeasuredCatalog {
                    routes: Catalog::new(),
                    live_bytes: Rc::default(),
                };
                let mut router = Router::new(TestRoute::Home, &catalog)
                    .unwrap()
                    .protect_history_with(|visit| visit.draft);
                if let Some(limit) = limit {
                    router = router.with_history_limit(limit);
                }
                let root = router.current_id();
                router.current_mut().state.draft = true;
                for index in 1..visits {
                    let route = if index % 2 == 0 {
                        TestRoute::Home
                    } else {
                        TestRoute::Record(1)
                    };
                    assert!(router.goto(route, &catalog).unwrap());
                }
                let last = router.current_id();
                router.current_mut().state.draft = true;
                let before = catalog.live_bytes.get();
                let expected = if limit.is_some() { half + 2 } else { visits };
                assert_eq!(before, expected * BYTES);
                for _ in 0..half {
                    assert!(router.back());
                }
                let middle = router.current_id();
                assert!(router.goto(TestRoute::Record(2), &catalog).is_err());
                assert_eq!(router.current_id(), middle);
                assert_eq!(catalog.live_bytes.get(), before);
                assert!(router.jump(last));
                assert!(router.current().state.draft);
                router.current_mut().state.draft = false;
                assert!(router.jump(middle));
                assert!(router.goto(TestRoute::Record(2), &catalog).unwrap());
                let after = catalog.live_bytes.get();
                assert_eq!(after, before - half * BYTES + BYTES);
                assert_eq!(router.history().count() * BYTES, after);
                assert!(router.current_id() > last);
                assert!(!router.jump(last));
                assert!(router.back());
                assert_eq!(router.current_id(), middle);
                assert!(router.jump(root));
                assert!(router.current().state.draft);
                drop(router);
                assert_eq!(catalog.live_bytes.get(), 0);
                eprintln!("{visits} visits, limit {limit:?}, payload bytes {before} -> {after}");
            }
        }
    }
}

#[test]
fn command_dialog_control_jk_navigates_commands_and_destinations_without_editing() {
    use myr::{
        commands::{Command, Commands},
        crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers},
        interaction::{CommandDialog, CommandResult},
        keys::Action,
        theme::Theme,
    };
    let catalog = Catalog::new();
    let theme = Theme::new(false);
    let mut dialog = CommandDialog::new(
        Commands::new(vec![
            Command::go("Open a destination"),
            Command::new("help", "Show help", Action::Help),
        ])
        .unwrap(),
        &catalog,
        &TestRoute::Home,
        theme,
    );
    for (c, selected) in [('j', 1), ('j', 1), ('k', 0), ('k', 0)] {
        let result = dialog.key(
            KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL),
            &catalog,
            &TestRoute::Home,
            theme,
        );
        assert!(matches!(result, CommandResult::None));
        assert_eq!(dialog.selected(), Some(selected));
    }
    dialog.paste("goto record ", &catalog, &TestRoute::Home, theme);
    for (key, selected) in [
        (KeyEvent::new(KeyCode::Char('j'), KeyModifiers::CONTROL), 1),
        (KeyEvent::new(KeyCode::Home, KeyModifiers::NONE), 1),
        (KeyEvent::new(KeyCode::Char('k'), KeyModifiers::CONTROL), 0),
        (KeyEvent::new(KeyCode::Up, KeyModifiers::NONE), 0),
        (KeyEvent::new(KeyCode::Down, KeyModifiers::NONE), 1),
        (
            KeyEvent::new_with_kind(
                KeyCode::Char('k'),
                KeyModifiers::CONTROL,
                KeyEventKind::Release,
            ),
            1,
        ),
    ] {
        assert!(matches!(
            dialog.key(key, &catalog, &TestRoute::Home, theme),
            CommandResult::None
        ));
        assert_eq!(dialog.selected(), Some(selected));
    }
    assert!(matches!(
        dialog.key(
            KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE),
            &catalog,
            &TestRoute::Home,
            theme
        ),
        CommandResult::Destination(TestRoute::Record(2))
    ));
}

#[test]
fn destination_names_rank_before_description_matches_without_refiltering_provider_results() {
    use myr::{
        commands::Commands,
        input::TextInput,
        interaction::{CommandChoice, CommandMenu},
        theme::Theme,
    };
    let cases: &[(&str, &[&str], &[&str])] = &[
        (
            "rec",
            &["home", "recentDownloads", "records", "searchRecords"],
            &["recentDownloads", "records", "searchRecords", "home"],
        ),
        (
            "REC",
            &["home", "recentDownloads", "records", "searchRecords"],
            &["recentDownloads", "records", "searchRecords", "home"],
        ),
        (
            "records",
            &["recordSettings", "records", "home"],
            &["records", "recordSettings", "home"],
        ),
        (
            "record 1",
            &["record 10", "record 1", "record 12"],
            &["record 1", "record 10", "record 12"],
        ),
        (
            "Meadow",
            &["record 2", "record 1"],
            &["record 2", "record 1"],
        ),
        ("", &["home", "record "], &["home", "record "]),
    ];
    for &(query, candidates, expected) in cases {
        let mut catalog = Catalog::new();
        catalog.completions = Some(
            candidates
                .iter()
                .enumerate()
                .map(|(index, name)| Destination {
                    input: (*name).into(),
                    description: "Provider-matched description".into(),
                    route: Some(TestRoute::Record(index as u8)),
                })
                .collect(),
        );
        let mut menu = CommandMenu::new(Commands::new(vec![]).unwrap());
        let (picker, _) = menu.refresh(
            &TextInput::new(format!("goto {query}")),
            &catalog,
            &TestRoute::Home,
            Theme::new(false),
        );
        let destinations = menu
            .choices
            .iter()
            .map(|choice| match choice {
                CommandChoice::Destination(destination) => destination,
                _ => panic!("Expected destination completion"),
            })
            .collect::<Vec<_>>();
        assert_eq!(
            destinations
                .iter()
                .map(|d| d.input.as_str())
                .collect::<Vec<_>>(),
            expected,
            "{query}"
        );
        assert_eq!(picker.current().unwrap().label, expected[0]);
        for destination in destinations {
            let source_index = candidates
                .iter()
                .position(|name| *name == destination.input)
                .unwrap();
            assert_eq!(
                destination.route,
                Some(TestRoute::Record(source_index as u8))
            );
        }
    }
}

#[test]
fn command_arguments_are_explicit_and_preserved_for_host_validation() {
    use myr::{
        commands::{Command, Commands},
        crossterm::event::{KeyCode, KeyEvent, KeyModifiers},
        interaction::{CommandDialog, CommandResult},
        keys::Action,
        theme::Theme,
    };
    let theme = Theme::new(false);
    let catalog = Catalog::new();
    let mut dialog = CommandDialog::new(
        Commands::new(vec![
            Command::new("period", "Choose period", Action::Custom("period")).with_arguments(),
            Command::new("help", "Help", Action::Help),
        ])
        .unwrap(),
        &catalog,
        &TestRoute::Home,
        theme,
    );
    dialog.paste("period Jun - Nov 2025", &catalog, &TestRoute::Home, theme);
    assert!(
        matches!(dialog.key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE), &catalog, &TestRoute::Home, theme),
        CommandResult::Invocation(Action::Custom("period"), expression) if expression == "Jun - Nov 2025")
    );
    dialog.set_error("Invalid period");
    dialog.key(
        KeyEvent::new(KeyCode::Char('u'), KeyModifiers::CONTROL),
        &catalog,
        &TestRoute::Home,
        theme,
    );
    dialog.paste("help unexpected", &catalog, &TestRoute::Home, theme);
    assert!(matches!(
        dialog.key(
            KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE),
            &catalog,
            &TestRoute::Home,
            theme
        ),
        CommandResult::None
    ));
    dialog.key(
        KeyEvent::new(KeyCode::Char('u'), KeyModifiers::CONTROL),
        &catalog,
        &TestRoute::Home,
        theme,
    );
    dialog.paste("period", &catalog, &TestRoute::Home, theme);
    assert!(matches!(
        dialog.key(
            KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE),
            &catalog,
            &TestRoute::Home,
            theme
        ),
        CommandResult::Action(Action::Custom("period"))
    ));
}

#[test]
fn command_content_uses_host_pane_frame_focus_and_border_input() {
    use myr::{
        commands::{Command, Commands},
        input_area::InputPresentation,
        interaction::CommandDialog,
        keys::Action,
        pane::Pane,
        ratatui::{Frame, Terminal, backend::TestBackend},
        theme::Theme,
        widget::{Draw, View},
    };
    let catalog = Catalog::new();
    let theme = Theme::new(false);
    let mut dialog = CommandDialog::new(
        Commands::new(vec![Command::new("help", "Show help", Action::Help)]).unwrap(),
        &catalog,
        &TestRoute::Home,
        theme,
    );
    let mut terminal = Terminal::new(TestBackend::new(50, 8)).unwrap();
    terminal
        .draw(|frame| {
            Pane::new("docked commands")
                .focused(false)
                .with_widget(Draw(|frame: &mut Frame, view: View| {
                    dialog.render_content(frame, view, InputPresentation::BottomBorder);
                }))
                .draw(frame, frame.area(), theme);
        })
        .unwrap();
    let buffer = terminal.backend().buffer();
    let top = (0..50).map(|x| buffer[(x, 0)].symbol()).collect::<String>();
    assert!(top.contains("docked commands"));
    assert_eq!(buffer[(0, 7)].symbol(), "└");
    assert_eq!(buffer[(49, 7)].symbol(), "┘");
    assert_eq!(buffer[(2, 1)].symbol(), "h");
    assert_ne!(buffer[(2, 1)].bg, ratatui::style::Color::White);
}

#[test]
fn retained_commands_update_actions_and_preserve_query_and_selection() {
    use myr::{
        commands::{Command, Commands},
        crossterm::event::{KeyCode, KeyEvent, KeyModifiers},
        interaction::{CommandDialog, CommandResult},
        keys::Action,
        theme::Theme,
    };
    let catalog = Catalog::new();
    let theme = Theme::new(false);
    let mut dialog = CommandDialog::new(
        Commands::new(vec![Command::new("help", "Help", Action::Help)]).unwrap(),
        &catalog,
        &TestRoute::Home,
        theme,
    );
    dialog.paste("hel", &catalog, &TestRoute::Home, theme);
    dialog.update_commands(
        Commands::new(vec![
            Command::new("quit", "Quit", Action::Custom("quit")),
            Command::new("help", "Help", Action::Help),
        ])
        .unwrap(),
        &catalog,
        &TestRoute::Home,
        theme,
    );
    assert_eq!(dialog.selected(), Some(1));
    dialog.key(
        KeyEvent::new(KeyCode::Up, KeyModifiers::NONE),
        &catalog,
        &TestRoute::Home,
        theme,
    );
    assert_eq!(dialog.selected(), Some(1));
    assert!(matches!(
        dialog.key(
            KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE),
            &catalog,
            &TestRoute::Home,
            theme
        ),
        CommandResult::Action(Action::Help)
    ));
}

#[test]
fn command_widget_uses_host_catalog_and_framework_pane_defaults() {
    use myr::{
        Widget,
        commands::{Command, Commands},
        focus::PaneId,
        interaction::{CommandDialog, CommandResult, CommandSettings},
        keys::{Action, Keymap},
        layout::*,
        theme::Theme,
        widget::Event,
    };
    let id = PaneId("commands");
    let config = resolve(
        &PaneCatalog::new(vec![CommandDialog::<TestRoute>::spec("commands", id)]).unwrap(),
        &[ScreenSpec::new(
            "main",
            LayoutSpec::new(GridSpec::rows(&[&["commands"]])),
        )],
        &Overrides::default(),
    )
    .unwrap();
    let settings = config.screen("main").unwrap().pane(id).unwrap();
    assert_eq!(settings.title.value, "Commands");
    assert_eq!(
        settings.widget.get::<CommandSettings>().unwrap().input,
        myr::input_area::InputPresentation::Reserved
    );
    let catalog = Catalog::new();
    let theme = Theme::new(false);
    let mut dialog = CommandDialog::new(
        Commands::new(vec![Command::new("goto", "Open", Action::Custom("goto"))]).unwrap(),
        &catalog,
        &TestRoute::Home,
        theme,
    );
    let mut widget = dialog.view(&catalog, &TestRoute::Home, theme);
    settings.widget.configure(&mut widget).unwrap();
    Keymap::new(widget.bindings(id)).unwrap();
    widget.event(
        Event::Paste("goto record ".into()),
        std::time::Instant::now(),
    );
    widget.event(Event::Action(Action::Down, 1), std::time::Instant::now());
    assert!(matches!(
        widget
            .event(Event::Action(Action::Accept, 1), std::time::Instant::now())
            .message(),
        Some(CommandResult::Destination(TestRoute::Record(2)))
    ));
    assert_eq!(catalog.loads.get(), 0);
}

#[test]
fn command_reset_restores_commands_and_keeps_destination_completion() {
    use myr::{
        commands::{Command, Commands},
        crossterm::event::{KeyCode, KeyEvent, KeyModifiers},
        interaction::{CommandDialog, CommandResult},
        keys::Action,
        theme::Theme,
    };
    let catalog = Catalog::new();
    let theme = Theme::new(false);
    let current = TestRoute::Home;
    let mut dialog = CommandDialog::new(
        Commands::new(vec![
            Command::new("help", "Help", Action::Help),
            Command::new("goto", "Go to screen", Action::Custom("goto")),
        ])
        .unwrap(),
        &catalog,
        &current,
        theme,
    );
    dialog.paste("goto record ", &catalog, &current, theme);
    dialog.key(
        KeyEvent::new(KeyCode::Down, KeyModifiers::NONE),
        &catalog,
        &current,
        theme,
    );
    dialog.reset_input();
    let enter = KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE);
    assert!(matches!(
        dialog.key(enter, &catalog, &current, theme),
        CommandResult::Action(Action::Help)
    ));
    dialog.paste("goto record ", &catalog, &current, theme);
    dialog.key(
        KeyEvent::new(KeyCode::Down, KeyModifiers::NONE),
        &catalog,
        &current,
        theme,
    );
    assert!(matches!(
        dialog.key(enter, &catalog, &current, theme),
        CommandResult::Destination(TestRoute::Record(2))
    ));
    assert_eq!(catalog.loads.get(), 0);
}
