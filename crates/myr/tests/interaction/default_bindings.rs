use super::*;
use myr::keys::DefaultBindings;

#[test]
fn application_quit_is_discoverable_and_yields_to_widget_bindings() {
    use myr::{actions::ActionCatalog, focus::NavigationKeys, interaction::InputDispatcher};
    assert_eq!(Action::QUIT, Action::Custom("quit"));
    for profile in [
        NavigationKeys::Hl,
        NavigationKeys::EscapeEnter,
        NavigationKeys::ShiftHjkl,
    ] {
        let mut input = InputDispatcher::default();
        let mut focus = Focus::new(vec![Target::new(TABLE, Kind::Rows)], TABLE).unwrap();
        input.configure_navigation(profile, true, &mut focus);
        for mode in [
            Mode::Normal,
            Mode::Pane,
            Mode::Insert,
            Mode::Command,
            Mode::Filter,
            Mode::Visual,
        ] {
            let active = input.active(context(mode, Kind::Rows), vec![]).unwrap();
            let catalog = active.actions(&ActionCatalog::default());
            let quit = catalog
                .entries
                .iter()
                .find(|e| e.action == Action::QUIT)
                .unwrap();
            assert_eq!(quit.group, myr::keys::BindingGroup::Application);
            assert_eq!(
                quit.shortcuts.iter().any(|s| s.keys == [Key::char('q')]),
                matches!(mode, Mode::Normal | Mode::Pane)
            );
            assert!(quit.shortcuts.iter().any(|s| s.keys == [Key::ctrl('c')]));
            assert!(
                catalog
                    .commands()
                    .unwrap()
                    .entries()
                    .iter()
                    .any(|command| command.action == Action::QUIT && command.aliases == ["q"])
            );
            assert_eq!(
                catalog
                    .commands()
                    .unwrap()
                    .entries()
                    .iter()
                    .filter(|c| c.name == "quit")
                    .count(),
                1
            );
        }
        let active = input
            .active(
                context(Mode::Normal, Kind::Rows),
                vec![Binding::new(
                    vec![Key::char('q')],
                    Action::Custom("queue"),
                    "Queue",
                )],
            )
            .unwrap();
        let catalog = active.actions(&ActionCatalog::default());
        let quit = catalog
            .entries
            .iter()
            .find(|e| e.action == Action::QUIT)
            .unwrap();
        assert_eq!(quit.shortcuts.len(), 1);
        assert_eq!(quit.shortcuts[0].keys, [Key::ctrl('c')]);
        assert!(
            active
                .bindings()
                .any(|b| b.action == Action::Custom("queue"))
        );
    }
}

#[test]
fn application_controls_support_counted_motions_and_validate_digit_conflicts() {
    let options = myr::keys::KeymapOptions {
        counted_motions: true,
    };
    let digit = Binding::new(vec![Key::char('3')], Action::Help, "Help");
    assert!(Keymap::application_with_options(vec![digit], options).is_err());
    let map = Keymap::application_with_options(vec![], options)
        .unwrap()
        .with_defaults([DefaultBindings::Rows])
        .unwrap();
    let mut keys = Keys::default();
    let normal = context(Mode::Normal, Kind::Rows);
    let now = Instant::now();
    assert_eq!(keys.feed(&map, normal, key('3'), now), Dispatch::Pending);
    assert_eq!(
        keys.feed(&map, normal, key('j'), now),
        Dispatch::Action(Action::Down, Some(3))
    );
    assert_eq!(
        keys.feed(&map, normal, key('q'), now),
        Dispatch::Action(Action::QUIT, None)
    );
}

#[test]
fn application_controls_keep_explicit_command_names_and_survive_changing_sets() {
    let keys = Keymap::application(vec![
        Binding::new(vec![Key::char('x')], Action::Custom("queue"), "Queue").command("q"),
    ])
    .unwrap()
    .with_defaults([DefaultBindings::Common])
    .unwrap()
    .with_defaults([DefaultBindings::PaneNavigation])
    .unwrap();
    let context = context(Mode::Normal, Kind::Rows);
    let commands = keys.command_catalog(context, myr::keys::CommandScope::Application);
    assert!(
        commands
            .entries()
            .iter()
            .any(|c| c.action == Action::QUIT && c.aliases.is_empty())
    );
    assert!(
        commands
            .entries()
            .iter()
            .any(|c| c.name == "q" && c.action == Action::Custom("queue"))
    );
    assert!(
        keys.active(context)
            .any(|b| b.keys == [Key::char('q')] && b.action == Action::QUIT)
    );
    assert!(!keys.active(context).any(|b| b.action == Action::Help));
}

#[test]
fn default_sets_cover_standard_metadata_without_duplicates_or_order_dependence() {
    use DefaultBindings::*;
    let sets = [
        Common,
        PaneNavigation,
        ScreenNavigation,
        Rows,
        List,
        Input,
        Preview,
        Button,
    ];
    let selected = Keymap::defaults(sets);
    assert_eq!(format!("{selected:?}"), format!("{:?}", Keymap::standard()));
    assert_eq!(
        format!("{:?}", Keymap::defaults(sets.into_iter().rev().chain(sets))),
        format!("{selected:?}")
    );
    Keymap::new(selected).unwrap();
    assert!(Keymap::defaults([]).is_empty());
    for set in sets {
        Keymap::new(Keymap::defaults([set])).unwrap();
    }
}

#[test]
fn host_defaults_leave_widget_and_screen_actions_opt_in() {
    let map = Keymap::new(Keymap::defaults([
        DefaultBindings::Common,
        DefaultBindings::PaneNavigation,
    ]))
    .unwrap();
    for kind in [
        Kind::Rows,
        Kind::List,
        Kind::Input,
        Kind::Preview,
        Kind::Button,
        Kind::Display,
    ] {
        let ctx = context(Mode::Normal, kind);
        let mut keys = Keys::default();
        for (key, action) in [
            ('?', Action::Help),
            (':', Action::Commands),
            ('p', Action::PaneMode),
        ] {
            assert_eq!(
                keys.feed(&map, ctx, super::key(key), Instant::now()),
                Dispatch::Action(action, None)
            );
        }
        for key in ['h', 'l', 'i', 'j', 'k', '/', 'V', ' '] {
            assert_eq!(
                keys.feed(&map, ctx, super::key(key), Instant::now()),
                Dispatch::Ignored
            );
        }
        let pane = context(Mode::Pane, kind);
        assert_eq!(
            keys.feed(&map, pane, super::key('h'), Instant::now()),
            Dispatch::Action(Action::FocusLeft, None)
        );
        assert_eq!(
            keys.feed(&map, pane, super::key('p'), Instant::now()),
            Dispatch::Action(Action::NormalMode, None)
        );
    }
    let mut bindings = Keymap::defaults([DefaultBindings::Common]);
    bindings.push(Binding::new(
        vec![Key::char('?')],
        Action::Custom("conflict"),
        "Conflicting help",
    ));
    assert!(
        Keymap::new(bindings)
            .unwrap_err()
            .contains("Conflicting keys")
    );
}

#[test]
fn opt_in_screen_and_widget_sets_keep_their_modes_and_scopes() {
    let screen = Keymap::new(Keymap::defaults([DefaultBindings::ScreenNavigation])).unwrap();
    let mut keys = Keys::default();
    assert_eq!(
        keys.feed(
            &screen,
            context(Mode::Normal, Kind::Display),
            key('h'),
            Instant::now()
        ),
        Dispatch::Action(Action::Parent, None)
    );
    assert!(
        screen
            .active(context(Mode::Pane, Kind::Display))
            .next()
            .is_none()
    );
    for (set, kind) in [
        (DefaultBindings::Rows, Kind::Rows),
        (DefaultBindings::List, Kind::List),
    ] {
        let map = Keymap::new(Keymap::defaults([set])).unwrap();
        assert!(
            map.active(context(Mode::Normal, kind))
                .all(|b| b.command_scope == myr::keys::CommandScope::Pane)
        );
        assert_eq!(
            keys.feed(&map, context(Mode::Normal, kind), key('j'), Instant::now()),
            Dispatch::Action(Action::Down, None)
        );
        assert_eq!(
            map.active(context(Mode::Visual, kind)).next().is_some(),
            kind == Kind::Rows
        );
        assert!(
            map.active(context(Mode::Normal, Kind::Display))
                .next()
                .is_none()
        );
    }
}

#[test]
fn scoped_overrides_preserve_defaults_in_other_panes_kinds_and_modes() {
    let page = PaneId("page");
    let custom = Action::Custom("previousPage");
    let map = Keymap::new(vec![
        Binding::new(vec![Key::char('h')], custom, "Previous page")
            .pane(page)
            .kind(Kind::Display)
            .modes(&[Mode::Pane]),
    ])
    .unwrap()
    .with_defaults([
        DefaultBindings::PaneNavigation,
        DefaultBindings::ScreenNavigation,
    ])
    .unwrap();
    for (pane, kind, mode, expected) in [
        (page, Kind::Display, Mode::Pane, custom),
        (TABLE, Kind::Display, Mode::Pane, Action::FocusLeft),
        (page, Kind::Rows, Mode::Pane, Action::FocusLeft),
        (page, Kind::Display, Mode::Normal, Action::Parent),
    ] {
        let ctx = Context { pane, kind, mode };
        let matches: Vec<_> = map
            .active(ctx)
            .filter(|b| b.keys == [Key::char('h')])
            .collect();
        assert_eq!(matches.len(), 1);
        assert_eq!(matches[0].action, expected);
        assert_eq!(
            Keys::default().feed(&map, ctx, key('h'), Instant::now()),
            Dispatch::Action(expected, None)
        );
    }
}

#[test]
fn scoped_overrides_resolve_prefixes_without_losing_sequences_elsewhere() {
    let page = PaneId("page");
    let map = Keymap::new(vec![
        Binding::new(vec![Key::char('g')], Action::Custom("go"), "Go").pane(page),
        Binding::new(
            vec![Key::char('h'), Key::char('h')],
            Action::Custom("home"),
            "Home",
        )
        .pane(page)
        .modes(&[Mode::Pane]),
    ])
    .unwrap()
    .with_defaults([DefaultBindings::Rows, DefaultBindings::PaneNavigation])
    .unwrap();
    let ctx = Context {
        pane: page,
        ..context(Mode::Normal, Kind::Rows)
    };
    let mut keys = Keys::default();
    assert_eq!(
        keys.feed(&map, ctx, key('g'), Instant::now()),
        Dispatch::Action(Action::Custom("go"), None)
    );
    for ctx in [
        context(Mode::Normal, Kind::Rows),
        Context {
            mode: Mode::Visual,
            ..ctx
        },
    ] {
        assert!(matches!(
            keys.feed(&map, ctx, key('g'), Instant::now()),
            Dispatch::Pending
        ));
        assert_eq!(
            keys.feed(&map, ctx, key('g'), Instant::now()),
            Dispatch::Action(Action::First, None)
        );
    }
    let ctx = Context {
        mode: Mode::Pane,
        ..ctx
    };
    assert!(matches!(
        keys.feed(&map, ctx, key('h'), Instant::now()),
        Dispatch::Pending
    ));
    assert_eq!(
        keys.feed(&map, ctx, key('h'), Instant::now()),
        Dispatch::Action(Action::Custom("home"), None)
    );
}

#[test]
fn default_overrides_keep_explicit_conflicts_and_command_names_validated() {
    let a = Binding::new(vec![Key::char('?')], Action::Custom("a"), "A");
    assert!(Keymap::new(vec![a.clone(), a.pane(TABLE)]).is_err());
    let map = Keymap::new(vec![
        Binding::new(vec![Key::char('?')], Action::Custom("help"), "Custom help")
            .command("help")
            .pane(TABLE),
    ])
    .unwrap()
    .with_defaults([DefaultBindings::Common])
    .unwrap();
    assert_eq!(
        map.command_catalog(
            context(Mode::Normal, Kind::Rows),
            myr::keys::CommandScope::Application
        )
        .entries()
        .iter()
        .filter(|c| c.name == "help")
        .count(),
        1
    );
    assert!(
        Keymap::new(vec![
            Binding::new(
                vec![Key::char('x')],
                Action::Custom("help"),
                "Conflicting help"
            )
            .command("help")
        ])
        .unwrap()
        .with_defaults([DefaultBindings::Common])
        .is_err()
    );
}

#[test]
fn default_overrides_share_effective_bindings_with_widgets_help_and_profiles() {
    use myr::{actions::ActionCatalog, focus::NavigationKeys, interaction::InputDispatcher};
    let page = PaneId("page");
    for profile in [NavigationKeys::Hl, NavigationKeys::EscapeEnter] {
        let map = Keymap::new(vec![
            Binding::new(
                vec![Key::char('h')],
                Action::Custom("previousPage"),
                "Previous page",
            )
            .pane(page)
            .modes(&[Mode::Pane]),
        ])
        .unwrap()
        .with_defaults([DefaultBindings::Common, DefaultBindings::PaneNavigation])
        .unwrap();
        let mut input = InputDispatcher::new(map);
        let mut focus = Focus::new(vec![Target::new(page, Kind::Display)], page).unwrap();
        input.configure_navigation(profile, true, &mut focus);
        let ctx = Context {
            pane: page,
            mode: Mode::Pane,
            kind: Kind::Display,
        };
        let active = input.active(ctx, vec![]).unwrap();
        assert_eq!(
            active
                .bindings()
                .find(|b| b.keys == [Key::char('h')])
                .unwrap()
                .action,
            Action::Custom("previousPage")
        );
        let help = active.actions(&ActionCatalog::default());
        assert!(
            help.entries
                .iter()
                .any(|a| a.action == Action::Custom("previousPage"))
        );
        assert!(!help.entries.iter().any(|a| a.action == Action::FocusLeft
            && a.bindings().iter().any(|b| b.keys == [Key::char('h')])));
        let active = input
            .active(Context { pane: TABLE, ..ctx }, vec![])
            .unwrap();
        assert_eq!(
            active
                .bindings()
                .find(|b| b.keys == [Key::char('h')])
                .unwrap()
                .action,
            Action::FocusLeft
        );
        let ctx = Context {
            mode: Mode::Normal,
            ..ctx
        };
        let active = input
            .active(
                ctx,
                vec![
                    Binding::new(
                        vec![Key::char('?')],
                        Action::Custom("widgetHelp"),
                        "Widget help",
                    )
                    .pane(page),
                ],
            )
            .unwrap();
        assert_eq!(
            active
                .bindings()
                .find(|b| b.keys == [Key::char('?')])
                .unwrap()
                .action,
            Action::Custom("widgetHelp")
        );
    }
}
