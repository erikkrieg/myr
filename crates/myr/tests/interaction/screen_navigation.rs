use super::*;
use myr::{
    keys::KeymapOptions,
    screen_navigation::{ScreenLink, ScreenNavigation},
};

fn links() -> Vec<ScreenLink<u8>> {
    vec![
        ScreenLink {
            route: 1,
            title: "One",
            hotkey: '1',
            action: Action::Custom("one"),
        },
        ScreenLink {
            route: 2,
            title: "Two",
            hotkey: '2',
            action: Action::Custom("two"),
        },
    ]
}

#[test]
fn numeric_hotkeys_and_counted_motions_are_mutually_exclusive_app_settings() {
    let navigation = ScreenNavigation::new(links()).unwrap();
    let mut bindings = Keymap::standard();
    bindings.extend(navigation.bindings());
    let map = Keymap::new(bindings.clone()).unwrap();
    let mut keys = Keys::default();
    let normal = context(Mode::Normal, Kind::Rows);
    let now = Instant::now();
    assert_eq!(
        keys.feed(&map, normal, key('1'), now),
        Dispatch::Action(Action::Custom("one"), None)
    );
    assert_eq!(keys.feed(&map, normal, key('5'), now), Dispatch::Ignored);
    assert!(keys.pending_label().is_empty());
    assert_eq!(
        keys.feed(&map, normal, key('j'), now),
        Dispatch::Action(Action::Down, None)
    );
    for mode in [Mode::Insert, Mode::Command, Mode::Filter] {
        assert_eq!(
            keys.feed(&map, context(mode, Kind::Input), key('2'), now),
            Dispatch::Text(key('2'))
        );
    }
    let options = KeymapOptions {
        counted_motions: true,
    };
    let error = Keymap::with_options(bindings, options).unwrap_err();
    assert!(error.contains("Numeric hotkey 1 (One)"), "{error}");
    let panes = myr::pane_set![(TABLE, "Table 3", '3')];
    assert!(Keymap::new(panes.bindings()).is_ok());
    assert!(Keymap::with_options(panes.bindings(), options).is_err());
    let map = Keymap::with_options(Keymap::standard(), options).unwrap();
    for mode in [Mode::Normal, Mode::Visual] {
        for digit in ['1', '2'] {
            assert_eq!(
                keys.feed(&map, context(mode, Kind::Rows), key(digit), now),
                Dispatch::Pending
            );
        }
        assert_eq!(
            keys.feed(&map, context(mode, Kind::Rows), key('j'), now),
            Dispatch::Action(Action::Down, Some(12))
        );
    }
}

#[test]
fn screen_navigation_shares_labels_bindings_and_clipped_click_targets() {
    let mut navigation = ScreenNavigation::new(links()).unwrap();
    let mut terminal = Terminal::new(TestBackend::new(24, 4)).unwrap();
    for (width, enabled, selected) in [
        (20, true, 1),
        (3, true, 1),
        (20, false, 1),
        (20, true, 3),
        (20, true, 2),
    ] {
        terminal
            .draw(|frame| {
                navigation.render(
                    frame,
                    Rect::new(2, 1, width, 1),
                    &selected,
                    enabled,
                    Theme::new(true),
                )
            })
            .unwrap();
        let buffer = terminal.backend().buffer();
        assert_eq!(buffer[(2, 1)].symbol(), "1");
        assert!(buffer[(2, 1)].modifier.contains(Modifier::BOLD));
        assert!(!buffer[(4, 1)].modifier.contains(Modifier::BOLD));
        assert_eq!(
            buffer[(4, 1)].fg == Color::Magenta,
            enabled && selected == 1
        );
        if width > 3 {
            assert_eq!(
                buffer[(12, 1)].fg == Color::Magenta,
                enabled && selected == 2
            );
        }
        assert_eq!(
            navigation.target_at(Position::new(2, 1)),
            enabled.then_some(1)
        );
        assert_eq!(navigation.target_at(Position::new(7, 1)), None);
        assert_eq!(
            navigation.target_at(Position::new(10, 1)),
            (enabled && width > 3).then_some(2)
        );
        assert_eq!(navigation.target_at(Position::new(2, 2)), None);
        assert_eq!(navigation.target_at(Position::new(23, 1)), None);
    }
    assert!(ScreenNavigation::new(vec![links().remove(0), links().remove(0)]).is_err());
    let mut conflict = Keymap::standard();
    conflict.extend(
        ScreenNavigation::new(vec![ScreenLink {
            route: 1,
            title: "One",
            hotkey: 'h',
            action: Action::Custom("one"),
        }])
        .unwrap()
        .bindings(),
    );
    assert!(Keymap::new(conflict).is_err());
}
