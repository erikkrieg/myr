use super::*;
use myr::keys::DefaultBindings;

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
