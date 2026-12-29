#[path = "interaction/pane_render.rs"]
mod pane_render;

#[path = "interaction/navigation.rs"]
mod navigation;

#[path = "interaction/clipboard.rs"]
mod clipboard;

#[path = "interaction/pointer.rs"]
mod pointer;

#[path = "interaction/themes.rs"]
mod themes;

#[path = "interaction/default_bindings.rs"]
mod default_bindings;

#[path = "interaction/input_dispatch.rs"]
mod input_dispatch;

#[path = "interaction/terminal_input.rs"]
mod terminal_input;

#[path = "interaction/table_composition.rs"]
mod table_composition;

#[path = "interaction/pane_access.rs"]
mod pane_access;

#[path = "interaction/actions.rs"]
mod actions;

#[path = "interaction/runtime_panes.rs"]
mod runtime_panes;

#[path = "interaction/table_session.rs"]
mod table_session;

#[path = "interaction/framework_panes.rs"]
mod framework_panes;

#[cfg(feature = "layout-config")]
#[path = "interaction/widget_settings.rs"]
mod widget_settings;

#[path = "interaction/widget.rs"]
mod widget;

#[path = "interaction/layout.rs"]
mod layout;

#[path = "interaction/history_pane.rs"]
mod history_pane;

#[path = "interaction/log_pane.rs"]
mod log_pane;

#[path = "interaction/logs.rs"]
mod logs;

#[cfg(feature = "json5")]
#[path = "interaction/json5_highlighting.rs"]
mod json5_highlighting;

#[path = "interaction/loading.rs"]
mod loading;

#[path = "interaction/compositions.rs"]
mod compositions;

#[path = "interaction/screens.rs"]
mod screens;

#[path = "interaction/row_click.rs"]
mod row_click;

#[path = "interaction/text_editing.rs"]
mod text_editing;

#[path = "interaction/choice_list.rs"]
mod choice_list;

#[path = "interaction/input_placement.rs"]
mod input_placement;

#[path = "interaction/screen_navigation.rs"]
mod screen_navigation;

#[path = "interaction/buttons.rs"]
mod buttons;

#[path = "interaction/commands.rs"]
mod commands;

use myr::{
    crossterm::event::{KeyCode, KeyEvent, KeyModifiers},
    focus::{Context, Direction, Focus, Kind, Mode, PaneId, Target},
    input::TextInput,
    keys::{Action, Binding, Dispatch, Key, Keymap, Keys},
    pane::Placement,
    picker::{Item, Picker, fuzzy_matches},
    ratatui::{
        Terminal,
        backend::TestBackend,
        layout::{Position, Rect},
        style::{Color, Modifier},
    },
    selection::{Motion, Rows},
    table::{Column, Table, clip},
    theme::{Role, Theme},
};
use std::{
    collections::BTreeSet,
    time::{Duration, Instant},
};

const TABLE: PaneId = PaneId("table");
const INPUT: PaneId = PaneId("input");
fn key(c: char) -> KeyEvent {
    KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE)
}
fn context(mode: Mode, kind: Kind) -> Context {
    Context {
        pane: TABLE,
        mode,
        kind,
    }
}

#[test]
fn marks_follow_identity_through_sort_filter_and_replacement() {
    let mut rows = Rows::new(vec!["a", "b", "c", "d"]).unwrap();
    rows.select(&"c");
    rows.toggle();
    rows.select(&"a");
    rows.toggle();
    rows.set_visible(vec!["d", "c", "b", "a"]).unwrap();
    assert_eq!(rows.current(), Some(&"a"));
    assert_eq!(rows.marked(), &BTreeSet::from(["a", "c"]));
    rows.set_visible(vec!["b", "d"]).unwrap();
    assert_eq!(rows.hidden_marks(), 2);
    rows.set_visible(vec!["c", "a"]).unwrap();
    assert!(rows.is_marked(&"c"));
    assert_eq!(rows.hidden_marks(), 0);
    rows.retain_marks(|id| *id != "a");
    assert_eq!(rows.marked(), &BTreeSet::from(["c"]));
    assert!(rows.set_visible(vec!["a", "a"]).is_err());
    assert_eq!(rows.ids(), ["c", "a"]);
}
#[test]
fn visual_range_is_transient_and_commits_inclusive_stable_ids() {
    let mut rows = Rows::new(vec![10, 20, 30, 40]).unwrap();
    rows.toggle();
    rows.select(&30);
    rows.begin_visual();
    rows.move_cursor(Motion::Up(1));
    assert!(rows.is_marked(&30));
    assert!(rows.is_marked(&20));
    rows.cancel_visual();
    assert!(!rows.is_marked(&30));
    assert_eq!(rows.marked(), &BTreeSet::from([10]));
    rows.begin_visual();
    rows.move_cursor(Motion::Down(2));
    rows.commit_visual();
    assert_eq!(rows.marked(), &BTreeSet::from([10, 20, 30, 40]));
}
#[test]
fn viewport_clamps_at_edges_and_keeps_cursor_visible() {
    for size in [0, 1, 20, 100_000] {
        let mut rows = Rows::new((0..size).collect()).unwrap();
        rows.move_cursor(Motion::Down(usize::MAX));
        let view = rows.viewport(7);
        assert!(view.len() <= 7);
        if size > 0 {
            assert!(view.contains(&rows.cursor()));
        }
        rows.move_cursor(Motion::First);
        assert_eq!(rows.viewport(7).start, 0);
        assert!(rows.viewport(0).is_empty());
    }
}
#[test]
fn focus_scope_restores_origin_and_mode_and_rejects_unsupported_modes() {
    let mut focus = Focus::new(vec![Target::new(TABLE, Kind::Rows)], TABLE).unwrap();
    assert!(!focus.set_mode(Mode::Insert));
    assert!(focus.set_mode(Mode::Filter));
    focus
        .push(vec![Target::new(INPUT, Kind::Input)], INPUT, Mode::Insert)
        .unwrap();
    assert!(!focus.set_mode(Mode::Visual));
    assert!(focus.pop());
    assert_eq!(focus.context(), context(Mode::Filter, Kind::Rows));
    assert!(!focus.pop());
    assert!(
        focus
            .push(
                vec![Target::new(INPUT, Kind::Input); 2],
                INPUT,
                Mode::Normal
            )
            .is_err()
    );
}
#[test]
fn directional_focus_uses_layout_and_only_current_scope() {
    let mut focus = Focus::new(
        vec![
            Target::new(TABLE, Kind::Rows),
            Target::new(INPUT, Kind::Input),
        ],
        TABLE,
    )
    .unwrap();
    focus.set_area(TABLE, Rect::new(0, 0, 30, 20));
    focus.set_area(INPUT, Rect::new(31, 0, 30, 20));
    focus.move_to(Direction::Right);
    assert!(focus.is_focused(INPUT));
    focus.set_mode(Mode::Insert);
    focus.cycle(false);
    assert_eq!(focus.context().mode, Mode::Normal);
}
#[test]
fn input_edits_graphemes_and_preserves_terminal_cell_cursor() {
    let mut input = TextInput::new("A界e\u{301}");
    input.edit(KeyEvent::new(KeyCode::Backspace, KeyModifiers::NONE));
    assert_eq!(input.value(), "A界");
    assert_eq!(input.viewport(3), ("界".into(), 2));
    input.edit(KeyEvent::new(KeyCode::Left, KeyModifiers::NONE));
    input.insert("👨‍👩‍👧‍👦");
    input.edit(KeyEvent::new(KeyCode::Backspace, KeyModifiers::NONE));
    assert_eq!(input.value(), "A界");
    input.set("hello world  ");
    input.edit(KeyEvent::new(KeyCode::Char('w'), KeyModifiers::CONTROL));
    assert_eq!(input.value(), "hello ");
    input.insert("q\u{1b}\n");
    assert_eq!(input.value(), "hello q");
    assert_eq!(input.viewport(0), (String::new(), 0));
}
#[test]
fn modal_keys_do_not_trigger_normal_actions_while_typing() {
    let mut bindings = Keymap::standard();
    bindings.push(Binding::new(
        vec![Key::char('q')],
        Action::Custom("quit"),
        "Quit",
    ));
    let map = Keymap::new(bindings).unwrap();
    let mut keys = Keys::default();
    let now = Instant::now();
    for mode in [Mode::Insert, Mode::Filter, Mode::Command] {
        for c in ['q', 'j', 'h', 'l', '5', 's', ':', '?', '/'] {
            assert_eq!(
                keys.feed(&map, context(mode, Kind::Input), key(c), now),
                Dispatch::Text(key(c))
            );
        }
    }
    assert_eq!(
        keys.feed(&map, context(Mode::Normal, Kind::Rows), key('q'), now),
        Dispatch::Action(Action::Custom("quit"), None)
    );
}
#[test]
fn counted_motions_prefix_hints_and_escape_share_registry() {
    let map = Keymap::with_options(
        Keymap::standard(),
        myr::keys::KeymapOptions {
            counted_motions: true,
        },
    )
    .unwrap();
    let mut keys = Keys::default();
    let now = Instant::now();
    let context = context(Mode::Normal, Kind::Rows);
    for (input, expected) in [
        ('5', Dispatch::Pending),
        ('j', Dispatch::Action(Action::Down, Some(5))),
        ('g', Dispatch::Pending),
        ('g', Dispatch::Action(Action::First, None)),
    ] {
        assert_eq!(keys.feed(&map, context, key(input), now), expected);
    }
    keys.feed(&map, context, key('g'), now);
    assert!(keys.hints(&map, context, now).is_empty());
    let hints = keys.hints(&map, context, now + Duration::from_millis(500));
    assert_eq!(hints.len(), 1);
    assert!(hints.iter().any(|b| b.action == Action::First));
    assert_eq!(
        keys.feed(
            &map,
            context,
            KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE),
            now
        ),
        Dispatch::Pending
    );
    assert!(keys.pending_label().is_empty());
    assert_eq!(
        keys.feed(
            &map,
            context,
            KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE),
            now
        ),
        Dispatch::Action(Action::Escape, None)
    );
}
#[test]
fn keymaps_reject_ambiguous_prefixes_but_allow_disjoint_contexts() {
    let a = Binding::new(vec![Key::char('x')], Action::Custom("x"), "X");
    let b = Binding::new(
        vec![Key::char('x'), Key::char('a')],
        Action::Custom("xa"),
        "XA",
    );
    assert!(Keymap::new(vec![a.clone(), b]).is_err());
    assert!(Keymap::new(vec![a.clone().pane(TABLE), a.pane(INPUT)]).is_ok());
}
#[test]
fn picker_is_native_stable_and_handles_unicode_and_empty_results() {
    let mut picker = Picker::new(vec![
        Item::new(1, "Aster guide", "one"),
        Item::new(2, "Azure guide", "two"),
        Item::new(3, "Café notes", "three"),
    ])
    .unwrap();
    picker.rows.toggle();
    picker.query.set("AG");
    picker.refresh();
    assert_eq!(picker.rows.ids(), [1, 2]);
    picker.query.set("cfé");
    picker.refresh();
    assert_eq!(picker.current().unwrap().id, 3);
    assert_eq!(picker.rows.hidden_marks(), 1);
    picker.query.set("nonexistent");
    picker.refresh();
    assert!(picker.current().is_none());
    for (q, c, expected) in [
        ("ag", "Aster Guide", true),
        ("ga", "Aster Guide", false),
        ("", "x", true),
    ] {
        assert_eq!(fuzzy_matches(q, c), expected);
    }
}
#[test]
fn placement_stays_inside_even_tiny_or_offset_viewports() {
    for area in [
        Rect::new(5, 6, 1, 1),
        Rect::new(2, 3, 80, 24),
        Rect::default(),
    ] {
        for placement in [
            Placement::Fill,
            Placement::Center {
                width: 100,
                height: 40,
            },
            Placement::Bottom { height: 100 },
        ] {
            let popup = placement.area(area);
            assert!(popup.x >= area.x && popup.y >= area.y);
            assert!(popup.right() <= area.right() && popup.bottom() <= area.bottom());
        }
    }
}
#[test]
fn table_marks_full_rows_with_colors_and_no_extra_cursor() {
    for color in [true, false] {
        for palette in [
            myr::theme::BuiltinTheme::Terminal,
            myr::theme::BuiltinTheme::Lavender,
            myr::theme::BuiltinTheme::Slate,
            myr::theme::BuiltinTheme::Paper,
        ] {
            let theme = Theme::builtin(palette, color);
            let table = Table::new(
                vec![
                    Column::text("Name", |_: &u8| "Aster".into())
                        .role(Role::Text)
                        .unsortable(),
                    Column::value("Count", |_: &u8| "12".into())
                        .role(Role::Warning)
                        .unsortable(),
                ],
                vec![(1, 1), (2, 2), (3, 3)],
                Some(vec!["Total".into(), "36".into()]),
            )
            .unwrap();
            let mut rows = Rows::new(vec![1, 2, 3]).unwrap();
            rows.mark(1);
            rows.mark(2);
            let mut terminal = Terminal::new(TestBackend::new(80, 8)).unwrap();
            for focused in [true, false] {
                for current in [Motion::First, Motion::Last] {
                    rows.move_cursor(current);
                    terminal
                        .draw(|frame| {
                            table.render(frame, frame.area(), &mut rows, focused, theme);
                        })
                        .unwrap();
                    let buffer = terminal.backend().buffer();
                    for y in 2..5 {
                        let cursor = focused && y == rows.cursor() as u16 + 2;
                        let marked = y < 4;
                        assert_eq!(buffer[(0, y)].symbol(), "A");
                        for x in 0..80 {
                            assert_eq!(
                                buffer[(x, y)].bg,
                                if marked || cursor {
                                    theme.cursor().bg.unwrap()
                                } else {
                                    Color::Reset
                                }
                            );
                        }
                        if marked {
                            let selected = if color {
                                theme.style(Role::Accent).fg.unwrap()
                            } else {
                                Color::Reset
                            };
                            for x in 0..80 {
                                assert_eq!(
                                    buffer[(x, y)].modifier.contains(Modifier::REVERSED),
                                    !color,
                                );
                            }
                            assert_eq!(buffer[(0, y)].fg, selected);
                            assert_eq!(buffer[(78, y)].fg, selected);
                        } else if color {
                            assert_eq!(buffer[(78, y)].fg, theme.style(Role::Warning).fg.unwrap());
                        }
                    }
                    assert_eq!(buffer[(0, 0)].symbol(), "N");
                    assert_eq!(buffer[(0, 2)].symbol(), "A");
                    assert_eq!(buffer[(79, 0)].symbol(), "t");
                    assert_eq!(buffer[(79, 7)].symbol(), "6");
                    assert_eq!(rows.row_at(Position::new(0, 2)), Some(&1));
                    assert_eq!(rows.marked(), &BTreeSet::from([1, 2]));
                    assert!(!buffer[(0, 3)].modifier.contains(Modifier::BOLD));
                }
            }
            rows.clear_marks();
            rows.move_cursor(Motion::First);
            rows.begin_visual();
            rows.move_cursor(Motion::Down(1));
            terminal
                .draw(|frame| {
                    table.render(frame, frame.area(), &mut rows, true, theme);
                })
                .unwrap();
            assert!(rows.marked().is_empty());
            for y in 2..4 {
                assert_eq!(
                    terminal.backend().buffer()[(0, y)].bg,
                    if color {
                        theme.cursor().bg.unwrap()
                    } else {
                        Color::Reset
                    }
                );
                assert_eq!(terminal.backend().buffer()[(0, y)].symbol(), "A");
            }
            rows.cancel_visual();
            terminal
                .draw(|frame| {
                    table.render(frame, frame.area(), &mut rows, true, theme);
                })
                .unwrap();
            assert_eq!(terminal.backend().buffer()[(0, 0)].symbol(), "N");
            assert_eq!(terminal.backend().buffer()[(0, 2)].symbol(), "A");
            assert!(
                !terminal
                    .backend()
                    .buffer()
                    .content
                    .iter()
                    .any(|cell| matches!(cell.symbol(), "›" | "✓"))
            );
        }
    }
}
#[test]
fn table_footer_rows_share_columns_and_never_become_selectable() {
    let theme = Theme::new(true);
    let table = Table::new(
        vec![
            Column::text("Name", |_: &()| "Item".into()).unsortable(),
            Column::value("Value", |_: &()| "1".into()).unsortable(),
        ],
        vec![(1, ())],
        None,
    )
    .unwrap()
    .with_footer_rows(vec![
        vec!["Total".into(), theme.line("-123,456 CAD", Role::Negative)],
        vec!["".into(), theme.line("+9 USD", Role::Positive)],
    ])
    .unwrap();
    assert_eq!(table.height_for_rows(1), 6);
    assert!(
        table
            .clone()
            .with_footer_rows(vec![vec!["Bad".into()]])
            .is_err()
    );
    assert_eq!(
        table
            .clone()
            .with_footer_rows(vec![])
            .unwrap()
            .height_for_rows(1),
        3
    );
    for height in [1, 4, 5, 8] {
        let mut rows = Rows::new(vec![1]).unwrap();
        let mut terminal = Terminal::new(TestBackend::new(40, height)).unwrap();
        terminal
            .draw(|frame| {
                table.render(frame, frame.area(), &mut rows, false, theme);
            })
            .unwrap();
        let buffer = terminal.backend().buffer();
        if height >= 5 {
            assert_eq!(buffer[(39, height - 2)].symbol(), "D");
            assert_eq!(buffer[(39, height - 1)].symbol(), "D");
            assert_eq!(buffer[(39, height - 2)].fg, Color::Red);
            assert_eq!(buffer[(39, height - 1)].fg, Color::Green);
            assert_eq!(buffer[(39, 0)].symbol(), "e");
            for y in height - 3..height {
                assert_eq!(rows.row_at(Position::new(0, y)), None);
            }
        }
        assert_eq!(
            rows.row_at(Position::new(0, 2)),
            if height > 5 { Some(&1) } else { None }
        );
    }
}

#[test]
fn narrow_tables_do_not_truncate_required_values_and_clip_whole_graphemes() {
    let theme = Theme::new(true);
    let table = Table::new(
        vec![
            Column::text("Name", |r: &Vec<ratatui::text::Line<'static>>| r[0].clone()).unsortable(),
            Column::value("Value", |r: &Vec<ratatui::text::Line<'static>>| {
                r[1].clone()
            })
            .unsortable(),
        ],
        vec![(
            1,
            vec![
                theme.line("Long name", Role::Text),
                theme.line("123,456.78", Role::Text),
            ],
        )],
        None,
    )
    .unwrap();
    let mut rows = Rows::new(vec![1]).unwrap();
    for width in [1, 10, 20, 80, 120] {
        let mut terminal = Terminal::new(TestBackend::new(width, 8)).unwrap();
        terminal
            .draw(|f| {
                table.render(f, f.area(), &mut rows, true, theme);
            })
            .unwrap();
        if width >= 20 {
            let text: String = terminal
                .backend()
                .buffer()
                .content
                .iter()
                .map(|c| c.symbol())
                .collect();
            assert!(text.contains("123,456.78"));
        }
    }
    let line = theme.line("界e\u{301}abcdef", Role::Text);
    assert_eq!(clip(&line, 4).to_string(), "界e\u{301}…");
}

#[test]
fn command_lists_cannot_enter_visual_or_mark_multiple_actions() {
    let mut focus = Focus::new(vec![Target::new(TABLE, Kind::List)], TABLE).unwrap();
    assert!(!focus.set_mode(Mode::Visual));
    let map = Keymap::new(Keymap::standard()).unwrap();
    let mut keys = Keys::default();
    for c in ['V', ' '] {
        assert_eq!(
            keys.feed(&map, focus.context(), key(c), Instant::now()),
            Dispatch::Ignored
        );
    }
    assert_eq!(
        keys.feed(&map, focus.context(), key('j'), Instant::now()),
        Dispatch::Action(Action::Down, None)
    );
}

#[test]
fn invalid_sequence_clears_pending_display_and_requests_a_redraw() {
    let map = Keymap::with_options(
        Keymap::standard(),
        myr::keys::KeymapOptions {
            counted_motions: true,
        },
    )
    .unwrap();
    let mut keys = Keys::default();
    let context = context(Mode::Normal, Kind::Rows);
    let now = Instant::now();
    for prefix in ['g', '5'] {
        keys.feed(&map, context, key(prefix), now);
        assert_eq!(keys.feed(&map, context, key('z'), now), Dispatch::Pending);
        assert!(keys.pending_label().is_empty());
    }
}

#[test]
fn history_preserves_entry_state_and_truncates_only_the_forward_branch() {
    use myr::navigation::History;
    let mut history = History::new(("records", Rows::new(vec![1, 2, 3]).unwrap()));
    history.current_mut().1.select(&2);
    history.current_mut().1.toggle();
    assert!(!history.back());
    assert!(!history.forward());
    history.visit(("details", Rows::new(vec![4, 5]).unwrap()));
    history.current_mut().1.select(&5);
    history.visit(("related", Rows::new(vec![6]).unwrap()));
    assert!(history.back());
    assert_eq!(history.current().1.current(), Some(&5));
    assert!(history.back());
    assert_eq!(history.current().0, "records");
    assert!(history.current().1.is_marked(&2));
    assert!(history.forward());
    assert_eq!(history.current().0, "details");
    history.visit(("other", Rows::new(vec![7]).unwrap()));
    assert!(!history.can_go_forward());
    assert!(!history.forward());
    assert!(history.back());
    assert_eq!(history.current().0, "details");
    assert!(history.forward());
    assert_eq!(history.current().0, "other");
}
#[test]
fn pane_mode_has_distinct_keys_and_preserves_text_editing() {
    let map = Keymap::new(Keymap::standard()).unwrap();
    let mut keys = Keys::default();
    let now = Instant::now();
    let ctrl_w = KeyEvent::new(KeyCode::Char('w'), KeyModifiers::CONTROL);
    assert_eq!(
        keys.feed(&map, context(Mode::Normal, Kind::Rows), key('p'), now),
        Dispatch::Action(Action::PaneMode, None)
    );
    assert_eq!(
        keys.feed(&map, context(Mode::Normal, Kind::Rows), ctrl_w, now),
        Dispatch::Ignored
    );
    assert_eq!(
        keys.feed(&map, context(Mode::Normal, Kind::Rows), key('P'), now),
        Dispatch::Ignored
    );
    for mode in [Mode::Insert, Mode::Filter, Mode::Command] {
        assert_eq!(
            keys.feed(&map, context(mode, Kind::Input), key('p'), now),
            Dispatch::Text(key('p'))
        );
    }
    for (input, normal, pane) in [
        ('h', Action::Parent, Action::FocusLeft),
        ('l', Action::Accept, Action::FocusRight),
        ('j', Action::Down, Action::FocusDown),
        ('k', Action::Up, Action::FocusUp),
    ] {
        for (mode, expected) in [(Mode::Normal, normal), (Mode::Pane, pane)] {
            assert_eq!(
                keys.feed(&map, context(mode, Kind::Rows), key(input), now),
                Dispatch::Action(expected, None)
            );
        }
    }
    for input in [
        KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE),
        KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE),
        key('p'),
    ] {
        assert_eq!(
            keys.feed(&map, context(Mode::Pane, Kind::Input), input, now),
            Dispatch::Action(Action::NormalMode, None)
        );
    }
    assert_eq!(
        keys.feed(&map, context(Mode::Insert, Kind::Input), ctrl_w, now),
        Dispatch::Text(ctrl_w)
    );
}

#[test]
fn normal_l_matches_enter_and_stays_literal_in_text_modes() {
    let map = Keymap::new(Keymap::standard()).unwrap();
    let mut keys = Keys::default();
    let now = Instant::now();
    for kind in [
        Kind::Rows,
        Kind::List,
        Kind::Input,
        Kind::Preview,
        Kind::Display,
    ] {
        let context = context(Mode::Normal, kind);
        let enter = KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE);
        assert_eq!(
            keys.feed(&map, context, key('l'), now),
            keys.feed(&map, context, enter, now)
        );
        assert!(
            !map.active(context)
                .any(|binding| binding.action == Action::Forward)
        );
    }
    for mode in [Mode::Insert, Mode::Filter, Mode::Command] {
        for letter in ['h', 'l'] {
            assert_eq!(
                keys.feed(&map, context(mode, Kind::Input), key(letter), now),
                Dispatch::Text(key(letter))
            );
        }
    }
}

#[test]
fn pane_navigation_prefers_aligned_neighbours_and_skips_hidden_panes() {
    let right = PaneId("right");
    let diagonal = PaneId("diagonal");
    let hidden = PaneId("hidden");
    let mut focus = Focus::new(
        vec![
            Target::new(TABLE, Kind::Rows),
            Target::new(diagonal, Kind::Input),
            Target::new(right, Kind::Preview),
            Target::new(hidden, Kind::Input),
        ],
        TABLE,
    )
    .unwrap();
    focus.set_area(TABLE, Rect::new(0, 0, 20, 20));
    focus.set_area(diagonal, Rect::new(20, 21, 10, 5));
    focus.set_area(right, Rect::new(25, 0, 60, 40));
    focus.set_mode(Mode::Pane);
    focus.move_to(Direction::Right);
    assert!(focus.is_focused(right));
    assert_eq!(focus.context().mode, Mode::Pane);
    focus.cycle(false);
    assert!(focus.is_focused(TABLE));
    focus.cycle(true);
    assert!(focus.is_focused(right));
    focus.clear_areas();
    focus.cycle(false);
    focus.move_to(Direction::Left);
    assert!(focus.is_focused(right));
}

#[test]
fn directional_focus_prefers_aligned_edges_over_centres() {
    let preview = PaneId("preview");
    let chart = PaneId("chart");
    for (areas, across, along, back, up) in [
        (
            [
                Rect::new(0, 0, 60, 30),
                Rect::new(60, 0, 40, 6),
                Rect::new(60, 6, 40, 24),
            ],
            Direction::Right,
            Direction::Down,
            Direction::Left,
            Direction::Up,
        ),
        (
            [
                Rect::new(0, 0, 30, 60),
                Rect::new(0, 60, 6, 40),
                Rect::new(6, 60, 24, 40),
            ],
            Direction::Down,
            Direction::Right,
            Direction::Up,
            Direction::Left,
        ),
    ] {
        // The larger chart is closer by centre; the aligned preview must still win.
        let mut focus = Focus::new(
            vec![
                Target::new(TABLE, Kind::Rows),
                Target::new(chart, Kind::Display),
                Target::new(preview, Kind::Preview),
            ],
            TABLE,
        )
        .unwrap();
        for (id, area) in [TABLE, preview, chart].into_iter().zip(areas) {
            focus.set_area(id, area);
        }
        focus.set_mode(Mode::Pane);
        for (direction, expected) in [
            (across, preview),
            (along, chart),
            (back, TABLE),
            (across, preview),
            (along, chart),
            (up, preview),
        ] {
            focus.move_to(direction);
            assert!(focus.is_focused(expected));
            assert_eq!(focus.context().mode, Mode::Pane);
        }
        focus.focus(chart);
        focus.set_area(chart, Rect::default());
        focus.ensure_visible();
        assert!(focus.is_focused(TABLE));
        focus.cycle(false);
        assert!(focus.is_focused(preview));
    }
}

#[test]
fn display_panes_support_focus_without_record_actions() {
    use myr::keys::CommandScope;
    let mut focus = Focus::new(vec![Target::new(TABLE, Kind::Display)], TABLE).unwrap();
    assert!(!focus.set_mode(Mode::Insert));
    assert!(!focus.set_mode(Mode::Visual));
    assert!(!focus.set_mode(Mode::Filter));
    let map = Keymap::new(Keymap::standard()).unwrap();
    let mut keys = Keys::default();
    for event in [
        key('j'),
        key('k'),
        key('/'),
        key(' '),
        KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE),
    ] {
        assert_eq!(
            keys.feed(&map, focus.context(), event, Instant::now()),
            Dispatch::Ignored
        );
    }
    assert_eq!(map.commands(focus.context(), CommandScope::Pane).count(), 0);
    assert_eq!(
        keys.feed(&map, focus.context(), key('p'), Instant::now()),
        Dispatch::Action(Action::PaneMode, None)
    );
    assert!(focus.set_mode(Mode::Pane));
    assert_eq!(
        keys.feed(&map, focus.context(), key('h'), Instant::now()),
        Dispatch::Action(Action::FocusLeft, None)
    );
}

#[test]
fn hit_testing_includes_borders_but_never_reaches_behind_a_floating_scope() {
    let mut focus = Focus::new(vec![Target::new(TABLE, Kind::Rows)], TABLE).unwrap();
    focus.set_area(TABLE, Rect::new(0, 0, 80, 24));
    assert_eq!(focus.target_at(Position::new(79, 23)), Some(TABLE));
    assert_eq!(focus.target_at(Position::new(80, 23)), None);
    focus.set_mode(Mode::Pane);
    focus
        .push(vec![Target::new(INPUT, Kind::Input)], INPUT, Mode::Insert)
        .unwrap();
    focus.set_area(INPUT, Rect::new(20, 10, 40, 3));
    assert_eq!(focus.target_at(Position::new(20, 10)), Some(INPUT));
    assert_eq!(focus.target_at(Position::new(0, 0)), None);
    focus.clear_areas();
    assert_eq!(focus.target_at(Position::new(20, 10)), None);
    focus.pop();
    assert_eq!(focus.context().mode, Mode::Pane);
    assert_eq!(focus.target_at(Position::new(20, 10)), Some(TABLE));
}

#[test]
fn form_values_and_dirty_state_do_not_depend_on_placement() {
    use myr::form::{Field, Form};
    let mut form = Form::new(vec![
        Field::new(TABLE, "Title", "Draft"),
        Field::new(INPUT, "Count", "12"),
    ])
    .unwrap();
    assert!(!form.is_dirty());
    form.input_mut(INPUT).unwrap().set("bad input");
    assert!(form.is_dirty());
    assert_eq!(form.value(INPUT), Some("bad input"));
    for placement in [
        Placement::Fill,
        Placement::Center {
            width: 60,
            height: 16,
        },
    ] {
        let mut focus = Focus::new(form.targets(), INPUT).unwrap();
        focus.set_mode(Mode::Insert);
        let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
        terminal
            .draw(|frame| {
                form.render(
                    frame,
                    placement.area(frame.area()),
                    &mut focus,
                    true,
                    Theme::new(true),
                )
            })
            .unwrap();
        assert!(focus.is_focused(INPUT));
        assert_eq!(focus.context().mode, Mode::Insert);
        assert_eq!(form.value(INPUT), Some("bad input"));
    }
    assert!(Form::new(vec![]).is_err());
    assert!(
        Form::new(vec![
            Field::new(TABLE, "One", ""),
            Field::new(TABLE, "Two", "")
        ])
        .is_err()
    );
}

#[test]
fn editor_command_parses_quotes_without_interpreting_shell_syntax() {
    use myr::editor::{Editor, command};
    use std::{ffi::OsStr, path::Path};
    let command = command(
        "'/editor with spaces' --wait '$HOME;not-a-shell'",
        Path::new("/draft file.json5"),
    )
    .unwrap();
    assert_eq!(command.get_program(), OsStr::new("/editor with spaces"));
    assert_eq!(
        command.get_args().collect::<Vec<_>>(),
        ["--wait", "$HOME;not-a-shell", "/draft file.json5"]
    );
    assert!(myr::editor::command("'", Path::new("draft")).is_err());
    assert!(myr::editor::command("", Path::new("draft")).is_err());
    for filename in ["", "..", "../draft", "/draft", "nested/draft"] {
        assert!(Editor::new(filename, "text").is_err());
    }
}

#[cfg(unix)]
#[test]
fn external_editor_retains_failed_drafts_and_removes_private_files_on_drop() {
    use myr::editor::Editor;
    use std::{
        fs,
        os::unix::{fs::PermissionsExt, process::ExitStatusExt},
        process::ExitStatus,
    };
    let path;
    {
        let mut editor = Editor::new("draft.json5", "original").unwrap();
        let command = editor.prepare_with("unused-editor --wait").unwrap();
        path = std::path::PathBuf::from(command.get_args().last().unwrap());
        assert_eq!(
            fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
        assert_eq!(
            fs::metadata(path.parent().unwrap())
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o700
        );
        fs::write(&path, "modified but editor failed").unwrap();
        assert!(editor.complete(Ok(ExitStatus::from_raw(256))).is_err());
        assert_eq!(editor.text(), "modified but editor failed");
        assert!(editor.is_dirty());
        let retry = editor.prepare_with("unused-editor").unwrap();
        assert_eq!(retry.get_args().last().unwrap(), path.as_os_str());
        assert_eq!(fs::read_to_string(&path).unwrap(), editor.text());
        fs::write(&path, "corrected").unwrap();
        editor.complete(Ok(ExitStatus::from_raw(0))).unwrap();
        assert_eq!(editor.text(), "corrected");
        for invalid in [vec![255], vec![b'x'; 65537]] {
            fs::write(&path, invalid).unwrap();
            assert!(editor.complete(Ok(ExitStatus::from_raw(0))).is_err());
            assert_eq!(editor.text(), "corrected");
            assert!(editor.is_dirty());
        }
    }
    assert!(!path.exists());
    assert!(!path.parent().unwrap().exists());
}

#[test]
fn action_targets_prefer_marks_and_visual_ranges_even_when_hidden() {
    let mut rows = Rows::new(vec![1, 2, 3, 4]).unwrap();
    assert_eq!(rows.action_targets(), vec![1]);
    rows.mark(2);
    rows.select(&4);
    assert_eq!(rows.action_targets(), vec![2]);
    rows.mark(3);
    rows.set_visible(vec![1, 4]).unwrap();
    assert_eq!(rows.action_targets(), vec![2, 3]);
    rows.begin_visual();
    rows.move_cursor(Motion::First);
    assert_eq!(rows.action_targets(), vec![1, 2, 3, 4]);
    rows.cancel_visual();
    assert_eq!(rows.action_targets(), vec![2, 3]);
    rows.clear_marks();
    assert_eq!(rows.action_targets(), vec![1]);
    rows.set_visible(vec![]).unwrap();
    assert!(rows.action_targets().is_empty());
}

#[test]
fn form_motions_are_bounded_and_never_capture_insert_mode_text() {
    use myr::form::{self, Field, Form};
    let form = Form::new(vec![
        Field::new(TABLE, "Name", ""),
        Field::new(INPUT, "Count", ""),
    ])
    .unwrap();
    for (current, backwards, expected) in [
        (TABLE, true, TABLE),
        (TABLE, false, INPUT),
        (INPUT, true, TABLE),
        (INPUT, false, INPUT),
    ] {
        assert_eq!(form.adjacent_field(current, backwards), Some(expected));
    }
    let unrelated = PaneId("search");
    assert_eq!(form.adjacent_field(unrelated, false), None);
    let map = Keymap::new(
        Keymap::standard()
            .into_iter()
            .chain(form::bindings(&[TABLE, INPUT]))
            .collect(),
    )
    .unwrap();
    let mut keys = Keys::default();
    let now = Instant::now();
    for (character, expected) in [('j', Action::NextField), ('k', Action::PreviousField)] {
        assert_eq!(
            keys.feed(
                &map,
                context(Mode::Normal, Kind::Input),
                key(character),
                now
            ),
            Dispatch::Action(expected, None)
        );
        assert_eq!(
            keys.feed(
                &map,
                context(Mode::Insert, Kind::Input),
                key(character),
                now
            ),
            Dispatch::Text(key(character))
        );
        assert_eq!(
            keys.feed(
                &map,
                Context {
                    pane: unrelated,
                    ..context(Mode::Normal, Kind::Input)
                },
                key(character),
                now
            ),
            Dispatch::Ignored
        );
    }
}

#[test]
fn input_scope_and_presentation_are_independent_host_choices() {
    use myr::input_area::*;
    let app = InputPlacement::reserved(InputScope::Screen);
    for scope in [InputScope::Screen, InputScope::Pane] {
        for presentation in [
            InputPresentation::Reserved,
            InputPresentation::BottomBorder,
            InputPresentation::Overlay(OverlayStyle::Bottom),
            InputPresentation::Overlay(OverlayStyle::Floating),
        ] {
            let chosen = InputPlacement {
                scope,
                presentation,
            };
            let config = InputConfig::new(app, [("special", chosen)]);
            assert_eq!(config.placement_for(&"records"), app);
            assert_eq!(config.placement_for(&"special"), chosen);
            for area in [
                Rect::new(2, 3, 80, 30),
                Rect::new(1, 1, 1, 1),
                Rect::default(),
            ] {
                let mut regions = InputRegions::new(chosen, area);
                let screen = regions.screen_content();
                let pane = regions.pane_content(&[TABLE], area);
                let reserved = u16::from(matches!(
                    presentation,
                    InputPresentation::Reserved | InputPresentation::BottomBorder
                ))
                .min(area.height);
                assert_eq!(
                    screen.height,
                    area.height
                        - if scope == InputScope::Screen {
                            reserved
                        } else {
                            0
                        }
                );
                assert_eq!(
                    pane.height,
                    area.height
                        - if scope == InputScope::Pane {
                            reserved
                        } else {
                            0
                        }
                );
                assert_eq!(regions.bounds(scope, TABLE), area);
                assert_eq!(
                    regions.bounds(InputScope::Pane, PaneId("hidden")),
                    Rect::default()
                );
            }
        }
    }
}

#[test]
fn command_presentations_share_results_and_restore_the_originating_focus() {
    use myr::{
        commands::{Command, Commands},
        input_area::{InputPresentation, OverlayStyle},
        picker_view::PickerView,
    };
    const RESULTS: PaneId = PaneId("results");
    for presentation in [
        InputPresentation::Reserved,
        InputPresentation::BottomBorder,
        InputPresentation::Overlay(OverlayStyle::Bottom),
        InputPresentation::Overlay(OverlayStyle::Floating),
    ] {
        for (width, height) in [(120, 34), (80, 24), (24, 8), (1, 1)] {
            let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
            let theme = Theme::new(false);
            let area = if width >= 80 {
                Rect::new(3, 2, width - 8, height - 6)
            } else {
                Rect::new(0, 0, width, height)
            };
            let catalog = Commands::new(vec![
                Command::new("save", "Save draft", Action::Custom("save")),
                Command::new("cancel", "Cancel draft", Action::Escape),
            ])
            .unwrap();
            let mut picker = catalog.picker();
            let table = catalog.table(theme);
            let mut focus = Focus::new(vec![Target::new(TABLE, Kind::Rows)], TABLE).unwrap();
            focus.set_mode(Mode::Visual);
            let origin = focus.context();
            focus
                .push(
                    vec![
                        Target::new(RESULTS, Kind::List),
                        Target::new(INPUT, Kind::Input),
                    ],
                    INPUT,
                    Mode::Command,
                )
                .unwrap();
            for query in ["save", "draft", "nothing-matches"] {
                picker.query = TextInput::new(query);
                picker.refresh();
                terminal
                    .draw(|frame| {
                        focus.clear_areas();
                        PickerView {
                            title: "Commands",
                            hint: theme.hint_line(&[("Enter", "run"), ("Esc", "cancel")]),
                            prompt_title: "Search",
                            prompt: INPUT,
                            results: RESULTS,
                            preview: PaneId("picker-preview"),
                            preview_scroll: &mut myr::scroll::ScrollState::default(),
                            presentation,
                            active: true,
                        }
                        .render(
                            frame,
                            area,
                            &mut picker,
                            &table,
                            &mut focus,
                            theme,
                        );
                    })
                    .unwrap();
                assert_eq!(
                    picker.rows.current().copied(),
                    if query == "nothing-matches" {
                        None
                    } else {
                        Some(0)
                    }
                );
                if query == "save" && width >= 80 {
                    let selected =
                        terminal.backend().buffer().content.iter().find(|cell| {
                            cell.symbol() == "s" && cell.bg == theme.cursor().bg.unwrap()
                        });
                    assert!(
                        selected.is_some(),
                        "The current result stays visible while typing"
                    );
                }
                if presentation != InputPresentation::Overlay(OverlayStyle::Floating) && height >= 8
                {
                    assert_eq!(
                        terminal.backend().buffer()[(area.x, area.bottom() - 1)].symbol(),
                        ":"
                    );
                    assert_eq!(
                        focus.target_at(Position::new(area.right() - 1, area.bottom() - 1)),
                        Some(INPUT)
                    );
                }
            }
            focus.pop();
            assert_eq!(focus.context(), origin);
        }
    }
}

#[test]
fn completions_stay_in_bounds_and_preserve_the_input_row() {
    use myr::input_area::CompletionLayout;
    for area in [
        Rect::new(4, 3, 40, 20),
        Rect::new(50, 6, 28, 12),
        Rect::new(2, 2, 1, 1),
        Rect::default(),
    ] {
        for results in [0, 1, 100] {
            let layout = CompletionLayout::new(area, results);
            assert_eq!(layout.input.bottom(), area.bottom());
            assert_eq!(layout.input.height, area.height.min(1));
            for part in [layout.surface, layout.input] {
                assert_eq!(part.x, area.x);
                assert_eq!(part.width, area.width);
                assert!(part.y >= area.y && part.bottom() <= area.bottom());
            }
        }
    }
}

#[test]
fn command_and_filter_surfaces_clear_underlying_content_without_touching_neighbors() {
    use myr::input_area::*;
    use myr::ratatui::widgets::Paragraph;
    for presentation in [
        InputPresentation::Reserved,
        InputPresentation::BottomBorder,
        InputPresentation::Overlay(OverlayStyle::Bottom),
        InputPresentation::Overlay(OverlayStyle::Floating),
    ] {
        for prefix in [": ", "/ "] {
            let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
            let mut surface = Rect::default();
            for value in ["Long input that used to leave content behind", "d"] {
                terminal
                    .draw(|frame| {
                        frame.render_widget(
                            Paragraph::new(
                                (0..24)
                                    .map(|_| "X".repeat(80))
                                    .collect::<Vec<_>>()
                                    .join("\n"),
                            ),
                            frame.area(),
                        );
                        surface = InputLine {
                            title: "Input",
                            prefix,
                            presentation,
                            active: true,
                        }
                        .render(
                            frame,
                            Rect::new(4, 3, 30, 12),
                            &TextInput::new(value),
                            Theme::new(false),
                        );
                    })
                    .unwrap();
                let buffer = terminal.backend().buffer();
                for y in 0..24 {
                    for x in 0..80 {
                        assert_eq!(
                            buffer[(x, y)].symbol() == "X",
                            !surface.contains(Position::new(x, y))
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn pane_commands_exclude_app_actions_even_when_their_keybindings_are_pane_scoped() {
    use myr::keys::CommandScope;
    let mut bindings = Keymap::standard();
    bindings.push(Binding::new(vec![Key::char('q')], Action::Custom("quit"), "Quit").pane(TABLE));
    bindings.push(
        Binding::new(vec![Key::char('s')], Action::Custom("sort"), "Sort")
            .pane(TABLE)
            .command_scope(CommandScope::Pane),
    );
    let map = Keymap::new(bindings).unwrap();
    let origin = context(Mode::Normal, Kind::Rows);
    let commands = map
        .commands(origin, CommandScope::Pane)
        .map(|b| b.action)
        .collect::<Vec<_>>();
    assert!(commands.contains(&Action::Filter));
    assert!(commands.contains(&Action::Custom("sort")));
    for action in [
        Action::Help,
        Action::Parent,
        Action::FocusNext,
        Action::PaneMode,
        Action::Custom("quit"),
    ] {
        assert!(!commands.contains(&action));
        assert!(map.active(origin).any(|b| b.action == action));
    }
}

#[test]
fn pane_shortcuts_are_normal_only_scoped_and_visible_to_keymap_validation() {
    use myr::pane_set;
    let panes = pane_set![
        (TABLE, "Records", 'r'),
        (INPUT, "Preview", 'w'),
        (PaneId("notes"), "Notes")
    ];
    assert_eq!(panes.get(PaneId("notes")).shortcut(), None);
    let mut bindings = Keymap::standard();
    bindings.extend(panes.bindings());
    let map = Keymap::new(bindings.clone()).unwrap();
    let mut keys = Keys::default();
    for (mode, kind, expected) in [
        (
            Mode::Normal,
            Kind::Rows,
            Dispatch::Action(Action::FocusPane(INPUT), None),
        ),
        (Mode::Insert, Kind::Input, Dispatch::Text(key('w'))),
        (Mode::Filter, Kind::Rows, Dispatch::Text(key('w'))),
        (Mode::Command, Kind::Input, Dispatch::Text(key('w'))),
        (Mode::Visual, Kind::Rows, Dispatch::Ignored),
        (
            Mode::Pane,
            Kind::Rows,
            Dispatch::Action(Action::FocusNext, None),
        ),
    ] {
        assert_eq!(
            keys.feed(&map, context(mode, kind), key('w'), Instant::now()),
            expected
        );
    }
    assert_eq!(
        keys.feed(
            &map,
            Context {
                pane: PaneId("floating"),
                ..context(Mode::Normal, Kind::Preview)
            },
            key('w'),
            Instant::now()
        ),
        Dispatch::Ignored
    );
    assert!(
        map.active(context(Mode::Normal, Kind::Rows))
            .any(|binding| binding.label == "Focus Preview")
    );
    bindings
        .push(Binding::new(vec![Key::char('r')], Action::Custom("replace"), "Replace").pane(TABLE));
    assert!(Keymap::new(bindings).unwrap_err().contains("Focus Records"));
}

#[test]
fn hotkey_focus_cannot_reach_hidden_panes_or_escape_the_active_scope() {
    let mut focus = Focus::new(
        vec![
            Target::new(TABLE, Kind::Rows),
            Target::new(INPUT, Kind::Input),
        ],
        TABLE,
    )
    .unwrap();
    focus.set_area(TABLE, Rect::new(0, 0, 20, 10));
    assert!(!focus.focus_visible(INPUT));
    focus.set_area(INPUT, Rect::new(20, 0, 20, 10));
    assert!(focus.focus_visible(INPUT));
    let modal = PaneId("modal");
    focus
        .push(vec![Target::new(modal, Kind::Input)], modal, Mode::Insert)
        .unwrap();
    assert!(!focus.focus_visible(TABLE));
    assert!(focus.is_focused(modal));
    focus.pop();
    assert!(focus.is_focused(INPUT));
    assert!(focus.focus_visible(TABLE));
}

#[test]
fn pane_title_marks_exactly_its_declared_letter_in_color_and_monochrome() {
    use myr::{pane::Pane, pane_set};
    let unicode = PaneId("unicode");
    let plain = PaneId("plain");
    let panes = pane_set![
        (TABLE, "Records", 'R'),
        (INPUT, "Records", 'r'),
        (PaneId("unicode"), "Résumé", 'm'),
        (PaneId("plain"), "Preview")
    ];
    let mut bindings = Keymap::standard();
    bindings.extend(panes.bindings());
    let map = Keymap::new(bindings).unwrap();
    for id in [TABLE, INPUT, unicode] {
        let definition = panes.get(id);
        let shortcut = definition.shortcut().unwrap();
        for modifiers in [KeyModifiers::NONE, KeyModifiers::SHIFT] {
            assert_eq!(
                Keys::default().feed(
                    &map,
                    context(Mode::Normal, Kind::Rows),
                    KeyEvent::new(KeyCode::Char(shortcut), modifiers),
                    Instant::now()
                ),
                Dispatch::Action(Action::FocusPane(id), None)
            );
        }
        for color in [true, false] {
            for focused in [true, false] {
                let mut terminal = Terminal::new(TestBackend::new(40, 12)).unwrap();
                terminal
                    .draw(|frame| {
                        Pane::from_definition(definition).focused(focused).render(
                            frame,
                            Rect::new(2, 1, 32, 5),
                            Theme::new(color),
                        );
                        Pane::from_definition(panes.get(plain)).render(
                            frame,
                            Rect::new(2, 6, 32, 5),
                            Theme::new(color),
                        );
                    })
                    .unwrap();
                let buffer = terminal.backend().buffer();
                let mnemonic: Vec<_> = (2..34)
                    .map(|x| &buffer[(x, 1)])
                    .filter(|cell| cell.modifier.contains(Modifier::BOLD))
                    .collect();
                assert_eq!(mnemonic.len(), 1);
                assert_eq!(mnemonic[0].symbol(), shortcut.to_string());
                assert!(!mnemonic[0].modifier.contains(Modifier::DIM));
                assert_eq!(mnemonic[0].fg, Color::Reset);
                assert!(
                    buffer
                        .content()
                        .iter()
                        .all(|cell| !cell.modifier.contains(Modifier::UNDERLINED))
                );
                assert!((2..34).all(|x| !buffer[(x, 6)].modifier.contains(Modifier::BOLD)));
            }
        }
    }
}

#[test]
fn contextual_help_groups_active_bindings_and_coalesces_alternate_keys() {
    use myr::{help::Help, keys::CommandScope, pane_set};
    let panes = pane_set![(TABLE, "Table", 'T')];
    let mut bindings = Keymap::standard();
    bindings.extend(panes.bindings());
    let map = Keymap::new(bindings).unwrap();
    let ctx = context(Mode::Normal, Kind::Rows);
    let groups = [
        ("Focused pane", CommandScope::Pane),
        ("Screen", CommandScope::Screen),
        ("Application", CommandScope::Application),
    ]
    .map(|(title, scope)| (title, map.commands(ctx, scope).collect()));
    let lines = Help::new(&groups).lines(Theme::new(false), 80);
    let text = lines
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join("\n");
    let (pane, rest) = text.split_once("\nScreen\n").unwrap();
    let (screen, application) = rest.split_once("\nApplication\n").unwrap();
    assert!(pane.contains("j / Down"));
    assert_eq!(pane.matches("Next row").count(), 1);
    assert_eq!(pane.matches("Movement").count(), 1);
    let first = pane
        .lines()
        .find(|line| line.starts_with("Movement"))
        .unwrap();
    let next = pane.lines().find(|line| line.contains("Next row")).unwrap();
    assert_eq!(first.find("First row"), next.find("Next row"));
    assert_eq!(first.find("g g"), next.find("j / Down"));
    assert!(pane.contains("Enter") && pane.contains("Open / accept"));
    assert!(!pane.contains("Parent screen") && !pane.contains("Focus Table"));
    assert!(screen.contains("Focus Table"));
    assert!(application.contains("Parent screen") && application.contains("Contextual help"));
    assert!(!text.contains("Finish pane navigation"));
    let chart = context(Mode::Normal, Kind::Display);
    assert_eq!(map.commands(chart, CommandScope::Pane).count(), 0);
    let empty = Help::new(&[("Focused pane", vec![])]).lines(Theme::new(false), 80);
    assert_eq!(empty[1].to_string(), "No bindings in this context");
}

#[test]
fn help_filters_keys_descriptions_groups_and_scopes_without_losing_headings() {
    use myr::{help::Help, keys::BindingGroup};
    let bindings = [
        Binding::new(vec![Key::char('s')], Action::Custom("save"), "Save draft")
            .group(BindingGroup::Editing),
        Binding::new(vec![Key::char('j')], Action::Down, "Next row"),
        Binding::new(vec![Key::ctrl('d')], Action::HalfDown, "Half-page down"),
        Binding::new(vec![Key::char(' ')], Action::Toggle, "Toggle mark"),
    ];
    let mut help = Help::new(&[("Focused pane", bindings.iter().collect())]);
    let text = |help: &Help| {
        help.lines(Theme::new(false), 80)
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join("\n")
    };
    let full = text(&help);
    assert!(full.find("Movement").unwrap() < full.find("Selection").unwrap());
    assert!(full.find("Selection").unwrap() < full.find("Editing").unwrap());
    for (query, wanted, unwanted) in [
        ("Ctrl-d", "Half-page down", "Save draft"),
        ("save", "Save draft", "Half-page down"),
        ("Movement", "Next row", "Save draft"),
        ("Focused pane", "Save draft", "No matching keybindings"),
    ] {
        help.set_query(query.into());
        let result = text(&help);
        assert!(
            result.contains("Focused pane") && result.contains(wanted),
            "{result}"
        );
        assert!(!result.contains(unwanted), "{result}");
    }
    help.set_query("no-such-action-xyz".into());
    assert_eq!(text(&help), "No matching keybindings");
    help.set_query(String::new());
    assert_eq!(text(&help), full);
}

#[test]
fn help_scrolls_to_wrapped_end_and_clamps_after_filtering_and_resize() {
    use myr::help::Help;
    let labels = [
        "01 first item",
        "02 second item",
        "03 third item",
        "04 fourth item",
        "05 fifth item",
        "06 sixth item",
        "07 seventh item",
        "08 eighth item",
        "09 ninth item",
        "10 final sentinel",
    ];
    let bindings =
        labels.map(|label| Binding::new(vec![Key::char('x')], Action::Custom("sample"), label));
    let mut help = Help::new(&[("Example", bindings.iter().collect())]);
    let mut terminal = Terminal::new(TestBackend::new(80, 10)).unwrap();
    let render = |help: &mut Help, terminal: &mut Terminal<TestBackend>, width| {
        terminal
            .draw(|frame| help.render(frame, Rect::new(0, 0, width, 4), Theme::new(false)))
            .unwrap();
    };
    render(&mut help, &mut terminal, 80);
    assert_eq!(help.page_height(), 4);
    for (motion, expected) in [
        (Motion::Down(3), 3),
        (Motion::Up(2), 1),
        (Motion::Line(5), 4),
        (Motion::Last, 8),
        (Motion::Down(usize::MAX), 8),
        (Motion::First, 0),
    ] {
        help.move_view(motion);
        assert_eq!(help.offset(), expected);
    }
    render(&mut help, &mut terminal, 25);
    help.move_view(Motion::Last);
    render(&mut help, &mut terminal, 25);
    assert!(help.offset() > 8);
    let buffer = terminal.backend().buffer();
    let text = (0..4)
        .map(|y| (0..25).map(|x| buffer[(x, y)].symbol()).collect::<String>())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(text.contains("sentinel"), "{text}");
    render(&mut help, &mut terminal, 80);
    assert_eq!(help.offset(), 8);
    help.set_query("first item".into());
    render(&mut help, &mut terminal, 80);
    help.move_view(Motion::Last);
    assert_eq!(help.offset(), 0);
}

#[test]
fn textarea_preserves_lines_and_navigates_graphemes_and_wrapped_rows() {
    use myr::input::TextArea;
    for (raw, expected) in [
        ("one\r\ntwo\rthree", "one\ntwo\nthree"),
        ("界e\u{301}\n👨‍👩‍👧‍👦\u{1b}", "界e\u{301}\n👨‍👩‍👧‍👦"),
        ("\n\n", "\n\n"),
    ] {
        let mut input = TextArea::new("");
        input.insert(raw);
        assert_eq!(input.value(), expected);
    }
    let mut input = TextArea::new("ab界\nx\nab界");
    input.viewport(20, 2);
    for code in [
        KeyCode::Right,
        KeyCode::Right,
        KeyCode::Right,
        KeyCode::Down,
        KeyCode::Down,
    ] {
        input.edit(KeyEvent::new(code, KeyModifiers::NONE));
    }
    let view = input.viewport(20, 2);
    assert_eq!(view.lines, ["x", "ab界"]);
    assert_eq!(view.cursor, (4, 1));
    input.edit(KeyEvent::new(KeyCode::Backspace, KeyModifiers::NONE));
    assert_eq!(input.value(), "ab界\nx\nab");
    input.edit(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
    input.insert("last");
    assert_eq!(input.value(), "ab界\nx\nab\nlast");
    let mut wrapped = TextArea::new("abcdefghij");
    wrapped.viewport(5, 2);
    wrapped.edit(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE));
    wrapped.edit(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE));
    let view = wrapped.viewport(5, 2);
    assert_eq!(view.lines, ["cd", "ef"]);
    assert_eq!(view.cursor, (0, 1));
    let resized = wrapped.viewport(20, 3);
    assert_eq!(resized.lines, ["abcdefghij"]);
    assert_eq!(resized.cursor, (4, 0));
    wrapped.viewport(5, 2);
    wrapped.edit(KeyEvent::new(KeyCode::Home, KeyModifiers::NONE));
    assert_eq!(wrapped.viewport(5, 2).cursor, (0, 0));
    wrapped.edit(KeyEvent::new(KeyCode::End, KeyModifiers::NONE));
    assert_eq!(wrapped.viewport(5, 2).cursor, (2, 1));
}

#[test]
fn select_uses_valid_values_and_only_commits_confirmed_choices() {
    use myr::form::{SelectInput, SelectOption};
    let options = || {
        vec![
            SelectOption::new("a", "First"),
            SelectOption::new("b", "Second"),
        ]
    };
    assert!(SelectInput::new(vec![], "").is_err());
    assert!(SelectInput::new(options(), "missing").is_err());
    assert!(
        SelectInput::new(
            vec![
                SelectOption::new("a", "First"),
                SelectOption::new("a", "Duplicate")
            ],
            "a"
        )
        .is_err()
    );
    for motion in [KeyCode::Down, KeyCode::Char('j'), KeyCode::End] {
        let mut select = SelectInput::new(options(), "a").unwrap();
        select.begin();
        select.edit(KeyEvent::new(motion, KeyModifiers::NONE));
        assert_eq!(select.value(), "a");
        select.cancel();
        select.accept();
        assert_eq!(select.value(), "a");
        select.begin();
        select.edit(KeyEvent::new(motion, KeyModifiers::NONE));
        select.accept();
        assert_eq!(select.value(), "b");
    }
}

#[test]
fn mixed_form_controls_preserve_drafts_and_fit_both_placements() {
    use myr::form::{Field, Form, SelectInput, SelectOption};
    const SELECT: PaneId = PaneId("select");
    let mut form = Form::new(vec![
        Field::new(TABLE, "Name", "Draft"),
        Field::textarea(INPUT, "Notes", "first\nsecond", 3),
        Field::select(
            SELECT,
            "Type",
            SelectInput::new(
                vec![
                    SelectOption::new("guide", "Guide"),
                    SelectOption::new("notes", "Notes"),
                ],
                "guide",
            )
            .unwrap(),
        ),
    ])
    .unwrap();
    assert!(!form.is_dirty());
    form.begin_edit(SELECT);
    form.edit(SELECT, KeyEvent::new(KeyCode::Down, KeyModifiers::NONE));
    assert!(!form.is_dirty());
    for placement in [
        Placement::Fill,
        Placement::Center {
            width: 60,
            height: 20,
        },
    ] {
        let mut focus = Focus::new(form.targets(), SELECT).unwrap();
        focus.set_mode(Mode::Insert);
        let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
        terminal
            .draw(|frame| {
                form.render(
                    frame,
                    placement.area(frame.area()),
                    &mut focus,
                    true,
                    Theme::new(true),
                )
            })
            .unwrap();
        let buffer = terminal.backend().buffer();
        let row = buffer
            .content()
            .iter()
            .find(|cell| cell.symbol() == "N" && cell.bg == Color::Rgb(43, 39, 63))
            .unwrap();
        assert_eq!(row.fg, Color::Reset);
        assert!(row.modifier.contains(Modifier::BOLD));
        assert!(focus.is_focused(SELECT));
        assert_eq!(form.value(INPUT), Some("first\nsecond"));
    }
    assert!(!form.accept(SELECT));
    assert_eq!(form.value(SELECT), Some("notes"));
    assert!(form.is_dirty());
    assert!(form.accept(INPUT));
    assert_eq!(form.value(INPUT), Some("\nfirst\nsecond"));
}

#[test]
fn pane_footers_reserve_bottom_rows_and_preserve_styling() {
    use myr::{
        pane::{Footer, Pane},
        ratatui::{text::Line, widgets::Paragraph},
    };
    let theme = Theme::new(true);
    for (area, bordered) in [
        (Rect::new(3, 2, 28, 10), true),
        (Rect::new(4, 5, 38, 14), false),
    ] {
        let mut terminal = Terminal::new(TestBackend::new(60, 24)).unwrap();
        let mut content = Rect::default();
        terminal
            .draw(|frame| {
                let mut pane = Pane::new("Example")
                    .controls(Line::from("Controls"))
                    .footer(Footer::new(vec![
                        theme.line("First", Role::Muted),
                        theme.line("Last", Role::Accent),
                    ]));
                if !bordered {
                    pane = pane.borderless();
                }
                content = pane.render(frame, area, theme);
                frame.render_widget(Paragraph::new("body\n".repeat(30)), content);
            })
            .unwrap();
        let bottom = area.bottom() - u16::from(bordered);
        assert_eq!(content.bottom(), bottom - 2);
        let buffer = terminal.backend().buffer();
        assert_eq!(buffer[(content.x, bottom - 2)].symbol(), "F");
        assert!(
            buffer[(content.x, bottom - 2)]
                .modifier
                .contains(Modifier::DIM)
        );
        assert_eq!(buffer[(content.x, bottom - 1)].symbol(), "L");
        assert_eq!(buffer[(content.x, bottom - 1)].fg, Color::Magenta);
        assert_eq!(buffer[(content.x, content.bottom() - 1)].symbol(), "b");
    }
    for area in [
        Rect::new(2, 3, 7, 6),
        Rect::new(2, 3, 7, 1),
        Rect::new(2, 3, 0, 0),
    ] {
        let mut terminal = Terminal::new(TestBackend::new(20, 12)).unwrap();
        terminal
            .draw(|frame| {
                let body = Footer::new("one two three").render(frame, area);
                assert_eq!(body.x, area.x);
                assert_eq!(body.y, area.y);
                assert_eq!(body.width, area.width);
                assert_eq!(body.height, area.height.saturating_sub(2));
            })
            .unwrap();
        if area.height == 6 {
            let buffer = terminal.backend().buffer();
            assert_eq!(buffer[(area.x, area.bottom() - 2)].symbol(), "o");
            assert_eq!(buffer[(area.x, area.bottom() - 1)].symbol(), "t");
        }
    }
}

#[test]
fn footer_composes_with_reserved_pane_input_without_overlap() {
    use myr::{
        input_area::{InputPlacement, InputRegions, InputScope},
        pane::{Footer, Pane},
        ratatui::widgets::Paragraph,
    };
    let mut terminal = Terminal::new(TestBackend::new(40, 20)).unwrap();
    terminal
        .draw(|frame| {
            let mut inputs =
                InputRegions::new(InputPlacement::reserved(InputScope::Pane), frame.area());
            let inner = Pane::new("Form").render(frame, frame.area(), Theme::new(false));
            let available = inputs.pane_content(&[INPUT], inner);
            let body = Footer::new("Footer").render(frame, available);
            frame.render_widget(Paragraph::new("body\n".repeat(30)), body);
            let input = inputs.bounds(InputScope::Pane, INPUT);
            assert_eq!(input.bottom(), inner.bottom());
            assert_eq!(body.bottom(), inner.bottom() - 2);
        })
        .unwrap();
    let buffer = terminal.backend().buffer();
    assert_eq!(buffer[(2, 17)].symbol(), "F");
    assert_eq!(buffer[(2, 18)].symbol(), " ");
}

#[test]
fn scroll_metrics_and_wheel_events_are_bounded_and_directional() {
    use myr::{
        crossterm::event::{MouseEvent, MouseEventKind},
        scroll::{ScrollMetrics, ScrollState, wheel_delta},
    };
    for (offset, total, visible, expected) in [
        (0, 0, 20, 0..0),
        (0, 20, 20, 0..0),
        (0, 100, 20, 0..2),
        (40, 100, 20, 4..6),
        (80, 100, 20, 8..10),
        (usize::MAX, 100, 20, 8..10),
    ] {
        assert_eq!(
            ScrollMetrics {
                offset,
                total,
                visible
            }
            .thumb(10),
            expected
        );
    }
    let mut state = ScrollState::default();
    state.update(25, 5);
    assert!(!state.scroll(-3));
    assert!(state.scroll(i32::MAX));
    assert_eq!(state.offset(), 20);
    assert!(!state.scroll(3));
    state.update(2, 5);
    assert_eq!(state.offset(), 0);
    for (kind, expected) in [
        (MouseEventKind::ScrollDown, Some(3)),
        (MouseEventKind::ScrollUp, Some(-3)),
        (MouseEventKind::ScrollLeft, None),
        (MouseEventKind::ScrollRight, None),
    ] {
        let event = MouseEvent {
            kind,
            column: 2,
            row: 3,
            modifiers: KeyModifiers::NONE,
        };
        assert_eq!(wheel_delta(event), expected);
        assert_eq!(
            wheel_delta(MouseEvent {
                modifiers: KeyModifiers::SHIFT,
                ..event
            }),
            None
        );
    }
}

#[test]
fn text_scroll_matches_full_measurement_at_scrollbar_boundaries() {
    use myr::{
        render::{Paragraph, Surface, Wrap},
        scroll::{ScrollMetrics, ScrollState},
    };

    let mut surface = Surface::new(12, 4);
    for text in [
        "",
        "a\nb\nc",
        "a\nb\nc\n\nd",
        "中\n\n中\n中",
        "ab cd ef\n中\n🦀",
        "abcde fghij klmno",
    ] {
        for wrap in [false, true] {
            let paragraph = Paragraph::new(text);
            let paragraph = if wrap {
                paragraph.wrap(Wrap { trim: false })
            } else {
                paragraph
            };
            for width in 1..=12 {
                for height in 1..=4 {
                    let area = Rect::new(0, 0, width, height);
                    let mut state = ScrollState::default();
                    state.restore_offset(usize::MAX);
                    surface.draw(|frame| {
                        state.render_text_with_wrap(frame, area, text, Theme::new(false), wrap);
                    });
                    let visible = usize::from(height);
                    let mut expected = ScrollMetrics {
                        offset: 0,
                        visible,
                        total: paragraph.line_count(width),
                    };
                    let content = expected.content_area(area);
                    assert_eq!(state.text_area(), (!content.is_empty()).then_some(content));
                    if !content.is_empty() {
                        expected.total = paragraph.line_count(content.width);
                        expected.offset = expected.total.saturating_sub(visible);
                        assert_eq!(state.metrics(), expected, "{text:?}, {area:?}, wrap={wrap}");
                    }
                }
            }
        }
    }
}

#[test]
fn wrapped_text_scroll_stays_at_the_end_and_hides_marker_when_it_fits() {
    use myr::scroll::ScrollState;
    let mut terminal = Terminal::new(TestBackend::new(30, 10)).unwrap();
    let mut state = ScrollState::default();
    let text = (0..20)
        .map(|i| format!("row {i}: long wrapped sentence\n"))
        .collect::<String>();
    let render = |terminal: &mut Terminal<TestBackend>, state: &mut ScrollState, text: &str| {
        terminal
            .draw(|frame| state.render_text(frame, Rect::new(2, 1, 14, 4), text, Theme::new(false)))
            .unwrap();
    };
    render(&mut terminal, &mut state, &text);
    state.scroll(i32::MAX);
    let end = state.offset();
    for _ in 0..3 {
        render(&mut terminal, &mut state, &text);
        assert_eq!(state.offset(), end);
    }
    assert_eq!(terminal.backend().buffer()[(15, 4)].symbol(), "┃");
    render(&mut terminal, &mut state, "fits");
    assert_eq!(state.offset(), 0);
    assert!(
        terminal
            .backend()
            .buffer()
            .content()
            .iter()
            .all(|c| c.symbol() != "┃")
    );
}

#[test]
fn scrolling_rows_keeps_cursor_visible_and_preserves_marks() {
    let mut rows = Rows::new((0..20).collect::<Vec<_>>()).unwrap();
    rows.mark(1);
    rows.mark(18);
    rows.viewport(5);
    assert!(rows.scroll(3));
    assert_eq!(rows.viewport(5), 3..8);
    assert_eq!(rows.cursor(), 3);
    assert!(rows.scroll(i32::MAX));
    assert_eq!(rows.viewport(5), 15..20);
    assert_eq!(rows.marked(), &BTreeSet::from([1, 18]));
    assert!(!rows.scroll(3));
    rows.set_visible(vec![1, 18]).unwrap();
    assert_eq!(rows.viewport(5), 0..2);
    assert!(!rows.scroll(3));
}

#[test]
fn textarea_wheel_does_not_edit_text_or_move_its_caret() {
    use myr::input::TextArea;
    let value = (0..20)
        .map(|i| format!("Line {i}"))
        .collect::<Vec<_>>()
        .join("\n");
    let mut input = TextArea::new(&value);
    input.viewport(30, 4);
    assert!(input.scroll(3));
    let view = input.viewport(30, 4);
    assert_eq!(view.lines[0], "Line 3");
    assert!(!view.cursor_visible);
    assert!(view.scroll.overflows());
    assert_eq!(input.value(), value);
    input.focus_cursor();
    let view = input.viewport(30, 4);
    assert_eq!(view.lines[0], "Line 0");
    assert_eq!(view.cursor, (0, 0));
    assert!(view.cursor_visible);
}

#[test]
fn overflowing_forms_and_selects_remain_reachable_without_changing_saved_values() {
    use myr::form::{Field, Form, SelectInput, SelectOption};
    let last = PaneId("last");
    let mut form = Form::new(vec![
        Field::new(TABLE, "First", "one"),
        Field::new(INPUT, "Middle", "two"),
        Field::new(last, "Last", "three"),
    ])
    .unwrap();
    let mut focus = Focus::new(form.targets(), TABLE).unwrap();
    let mut terminal = Terminal::new(TestBackend::new(30, 8)).unwrap();
    let render = |form: &mut Form, focus: &mut Focus, terminal: &mut Terminal<TestBackend>| {
        terminal
            .draw(|frame| {
                focus.clear_areas();
                form.render(
                    frame,
                    Rect::new(0, 0, 30, 6),
                    focus,
                    true,
                    Theme::new(false),
                );
            })
            .unwrap();
    };
    render(&mut form, &mut focus, &mut terminal);
    assert!(form.scroll_at(Position::new(29, 2), 3));
    render(&mut form, &mut focus, &mut terminal);
    assert!(focus.is_focused(TABLE));
    assert_eq!(focus.target_at(Position::new(2, 4)), Some(last));
    assert_eq!(form.cycle_field(TABLE, true), Some(last));
    assert_eq!(form.cycle_field(last, false), Some(TABLE));
    focus.focus(form.cycle_field(last, false).unwrap());
    assert!(!form.is_dirty());
    form.begin_edit(TABLE);
    render(&mut form, &mut focus, &mut terminal);
    assert_eq!(focus.target_at(Position::new(2, 1)), Some(TABLE));
    let mut select = SelectInput::new(
        (0..12)
            .map(|i| SelectOption::new(i.to_string(), format!("Option {i}")))
            .collect(),
        "0",
    )
    .unwrap();
    assert!(!select.scroll(3));
    select.begin();
    assert!(select.scroll(3));
    assert_eq!(select.value(), "0");
    select.accept();
    assert_eq!(select.value(), "3");
}

#[test]
fn sortable_tables_require_one_valid_default_even_without_rows() {
    use myr::table::{Direction as SortDirection, Sort};
    let sortable = || Column::value("Value", |n: &i32| n.to_string().into()).sort_by(|n| *n);
    let plain = || Column::text("Action", |_: &i32| "Open".into()).unsortable();
    for rows in [vec![], vec![(1, 10)]] {
        for (columns, error) in [
            (
                vec![sortable()],
                "A sortable table requires a default sort column and direction",
            ),
            (
                vec![
                    sortable().default_sort(SortDirection::Ascending),
                    sortable().default_sort(SortDirection::Descending),
                ],
                "A table must not have multiple default sort columns",
            ),
            (
                vec![plain().default_sort(SortDirection::Ascending)],
                "Default sort column must be sortable",
            ),
        ] {
            assert_eq!(Table::new(columns, rows.clone(), None).unwrap_err(), error);
        }
        let table = Table::new(vec![plain()], rows, None).unwrap();
        assert_eq!(table.default_sort(), None);
        assert_eq!(table.sort_label(None), None);
        assert!(table.sort_choices().is_empty());
    }
    let table = Table::new(
        vec![plain(), sortable().default_sort(SortDirection::Descending)],
        vec![(1, 10), (2, 30), (3, 20)],
        None,
    )
    .unwrap();
    assert_eq!(
        table.default_sort(),
        Some(Sort {
            column: 1,
            direction: SortDirection::Descending
        })
    );
    assert_eq!(table.sort_label(None).as_deref(), Some("Value ↓"));
    let mut rows = Rows::new(vec![1, 2, 3]).unwrap();
    rows.mark(1);
    table.sort(&mut rows, None).unwrap();
    assert_eq!(rows.ids(), &[2, 3, 1]);
    assert_eq!(rows.current(), Some(&1));
    assert!(rows.is_marked(&1));
    table.sort(&mut rows, Sort::ascending(1)).unwrap();
    assert_eq!(rows.ids(), &[1, 3, 2]);
    assert_eq!(
        table.sort_label(Some(Sort::ascending(1))).as_deref(),
        Some("Value ↑")
    );
    rows.set_visible(vec![1, 3]).unwrap();
    table.sort(&mut rows, None).unwrap();
    assert_eq!(rows.ids(), &[3, 1]);
}

#[test]
fn every_column_sorts_both_ways_using_raw_keys_and_preserves_identity() {
    use myr::table::{Direction, Sort};
    let theme = Theme::new(false);
    let names = ["Zulu", "alpha", "Alpha", "Beta"];
    let types = ["Guide", "Notes", "Guide", "Reference"];
    let cents: [i128; 4] = [9007199254740993, -125, 9007199254740992, 200];
    let amounts = ["large A", "-$1.25 CAD", "large B", "$2.00 CAD"];
    let table = Table::new(
        vec![
            Column::text("Name", |id: &usize| theme.line(names[*id], Role::Text))
                .sort_by(|id| names[*id].to_lowercase())
                .default_sort(myr::table::Direction::Ascending),
            Column::text("Type", |id: &usize| theme.line(types[*id], Role::Muted))
                .sort_by(|id| types[*id].to_lowercase())
                .optional(),
            Column::value("Amount", |id: &usize| {
                theme.line(amounts[*id], Role::Strong)
            })
            .sort_by(|id| cents[*id]),
        ],
        (0..4).map(|id| (id, id)).collect(),
        None,
    )
    .unwrap();
    assert_eq!(table.sort_choices().len(), 6);
    assert_eq!(
        table.sort_label(Sort::ascending(1)).as_deref(),
        Some("Type ↑")
    );
    for (column, direction, expected) in [
        (0, Direction::Ascending, vec![1, 2, 3, 0]),
        (0, Direction::Descending, vec![0, 3, 1, 2]),
        (1, Direction::Ascending, vec![0, 2, 1, 3]),
        (1, Direction::Descending, vec![3, 1, 0, 2]),
        (2, Direction::Ascending, vec![1, 3, 2, 0]),
        (2, Direction::Descending, vec![0, 2, 3, 1]),
    ] {
        let mut rows = Rows::new(vec![0, 1, 2, 3]).unwrap();
        rows.select(&2);
        rows.mark(0);
        table.sort(&mut rows, Sort { column, direction }).unwrap();
        assert_eq!(rows.ids(), expected);
        assert_eq!(rows.current(), Some(&2));
        assert_eq!(rows.marked(), &BTreeSet::from([0]));
        rows.set_visible(vec![1, 2]).unwrap();
        table.sort(&mut rows, Sort { column, direction }).unwrap();
        assert_eq!(rows.current(), Some(&2));
        assert_eq!(rows.hidden_marks(), 1);
        assert_eq!(rows.ids().len(), 2);
    }
    let mut rows = Rows::new(vec![0, 1]).unwrap();
    assert!(table.sort(&mut rows, Sort::ascending(3)).is_err());
    assert_eq!(rows.ids(), &[0, 1]);
    rows.set_visible(vec![99]).unwrap();
    assert!(table.sort(&mut rows, Sort::ascending(0)).is_err());
    assert_eq!(rows.ids(), &[99]);
    let mut empty = Rows::default();
    table.sort(&mut empty, Sort::ascending(0)).unwrap();
    assert!(empty.ids().is_empty());
}

#[test]
fn column_sorting_policy_is_explicit_and_values_are_cached() {
    use myr::table::{Direction, Sort};
    use std::cell::Cell;
    let formats = Cell::new(0);
    let keys = Cell::new(0);
    let table = {
        let records = [
            ("Dec 31", 20251231u32),
            ("Jan 01", 20260101),
            ("Feb 02", 20260202),
        ];
        Table::new(
            vec![
                Column::text("Action", |_: &&(&str, u32)| "Open".into()).unsortable(),
                Column::content("Date", |r: &&(&str, u32)| {
                    formats.set(formats.get() + 1);
                    r.0.to_string().into()
                })
                .sort_by(|r| {
                    keys.set(keys.get() + 1);
                    r.1
                })
                .default_sort(Direction::Ascending)
                .optional(),
            ],
            records.iter().enumerate().collect(),
            None,
        )
        .unwrap()
    };
    assert_eq!((formats.get(), keys.get()), (3, 3));
    assert_eq!(
        table
            .sort_choices()
            .iter()
            .map(|c| c.sort.column)
            .collect::<Vec<_>>(),
        [1, 1]
    );
    assert_eq!(table.sort_label(Sort::ascending(0)), None);
    let mut rows = Rows::new(vec![1, 0, 2]).unwrap();
    rows.mark(0);
    assert_eq!(
        table.sort(&mut rows, Sort::ascending(0)),
        Err("Column is not sortable")
    );
    assert_eq!(rows.ids(), &[1, 0, 2]);
    for (direction, expected) in [
        (Direction::Ascending, [0, 1, 2]),
        (Direction::Descending, [2, 1, 0]),
    ] {
        table
            .sort(
                &mut rows,
                Sort {
                    column: 1,
                    direction,
                },
            )
            .unwrap();
        assert_eq!(rows.ids(), expected);
        assert_eq!(rows.marked(), &BTreeSet::from([0]));
    }
    let mut terminal = Terminal::new(TestBackend::new(40, 10)).unwrap();
    terminal
        .draw(|frame| {
            table.render(frame, frame.area(), &mut rows, true, Theme::new(false));
        })
        .unwrap();
    assert_eq!((formats.get(), keys.get()), (3, 3));
    let empty = Table::<usize>::new(
        vec![
            Column::text("Action", |_: &String| "Open".into()).unsortable(),
            Column::value("Length", |r: &String| r.len().to_string().into())
                .sort_by(|r| r.len())
                .default_sort(Direction::Ascending),
        ],
        vec![],
        None,
    )
    .unwrap();
    assert_eq!(empty.sort_choices().len(), 2);
    assert_eq!(
        empty.sort(&mut Rows::default(), Sort::ascending(0)),
        Err("Column is not sortable")
    );
    empty
        .sort(&mut Rows::default(), Sort::ascending(1))
        .unwrap();
}

#[test]
fn table_sort_binding_is_contextual_and_does_not_capture_typed_s() {
    use myr::table::sort_binding;
    let mut bindings = Keymap::standard();
    bindings.push(sort_binding(TABLE));
    let map = Keymap::new(bindings).unwrap();
    let mut keys = Keys::default();
    let now = Instant::now();
    assert_eq!(
        keys.feed(&map, context(Mode::Normal, Kind::Rows), key('s'), now),
        Dispatch::Action(Action::Sort, None)
    );
    assert_eq!(
        keys.feed(
            &map,
            Context {
                pane: INPUT,
                ..context(Mode::Normal, Kind::Input)
            },
            key('s'),
            now
        ),
        Dispatch::Ignored
    );
    assert_eq!(
        keys.feed(&map, context(Mode::Filter, Kind::Rows), key('s'), now),
        Dispatch::Text(key('s'))
    );
}

#[test]
fn keybind_hints_override_parent_emphasis_and_remain_readable_on_cursor() {
    use myr::ratatui::widgets::Paragraph;
    for color in [true, false] {
        let theme = Theme::new(color);
        for parent in [Role::Muted, Role::Accent] {
            for cursor in [false, true] {
                let mut line = theme.hint_line(&[("/", "Filter"), ("s", "Sort")]);
                line.style = theme.style(parent);
                if cursor {
                    theme.on_cursor(&mut line);
                }
                let mut terminal = Terminal::new(TestBackend::new(24, 1)).unwrap();
                terminal
                    .draw(|frame| frame.render_widget(Paragraph::new(line), frame.area()))
                    .unwrap();
                let buffer = terminal.backend().buffer();
                for x in [0, 11] {
                    let key = &buffer[(x, 0)];
                    assert_eq!(key.fg, Color::Reset);
                    assert!(key.modifier.contains(Modifier::BOLD));
                    assert!(
                        !key.modifier
                            .intersects(Modifier::DIM | Modifier::UNDERLINED)
                    );
                    assert_eq!(
                        key.bg,
                        if cursor {
                            if color {
                                Color::Rgb(43, 39, 63)
                            } else {
                                Color::Reset
                            }
                        } else {
                            Color::Reset
                        }
                    );
                }
                assert_eq!(buffer[(0, 0)].symbol(), "/");
                assert_eq!(buffer[(11, 0)].symbol(), "s");
                assert!(buffer[(2, 0)].modifier.contains(Modifier::DIM));
                assert_eq!(
                    buffer[(0, 0)].modifier.contains(Modifier::REVERSED),
                    cursor && !color,
                );
            }
        }
    }
}

#[test]
fn row_marker_joins_border_and_padding_without_shifting_table_cells() {
    use myr::pane::{self, Pane};
    let theme = Theme::new(true);
    let table = Table::new(
        vec![
            Column::text("Name", |r: &Vec<ratatui::text::Line<'static>>| r[0].clone()).unsortable(),
        ],
        vec![
            (1, vec![theme.line("Aster", Role::Text)]),
            (2, vec![theme.line("Birch", Role::Text)]),
        ],
        None,
    )
    .unwrap();
    let mut rows = Rows::new(vec![1, 2]).unwrap();
    let mut terminal = Terminal::new(TestBackend::new(32, 12)).unwrap();
    let outer = Rect::new(2, 1, 26, 8);
    for (motion, focused, marker_y) in [
        (Motion::First, true, Some(4)),
        (Motion::Last, true, Some(5)),
        (Motion::Last, false, None),
    ] {
        rows.move_cursor(motion);
        terminal
            .draw(|frame| {
                let inner = Pane::new("Table")
                    .focused(focused)
                    .render(frame, outer, theme);
                let row = table.render(frame, inner, &mut rows, focused, theme);
                assert_eq!(row.map(|r| r.y), marker_y);
                pane::row_marker(frame, outer, row, theme);
            })
            .unwrap();
        let buffer = terminal.backend().buffer();
        assert_eq!(buffer[(4, 2)].symbol(), "N");
        assert_eq!(buffer[(4, 4)].symbol(), "A");
        assert_eq!(buffer[(4, 5)].symbol(), "B");
        for y in [4, 5] {
            assert_eq!(buffer[(1, y)].symbol(), " ");
            assert_eq!(buffer[(1, y)].bg, Color::Reset);
            assert_eq!(buffer[(2, y)].bg, Color::Reset);
            assert_eq!(
                buffer[(2, y)].symbol(),
                if marker_y == Some(y) { "▐" } else { "│" }
            );
            assert_eq!(buffer[(3, y)].symbol(), " ");
            assert_eq!(buffer[(3, y)].bg, buffer[(4, y)].bg);
            assert_eq!(
                buffer[(4, y)].bg,
                if marker_y == Some(y) {
                    Color::Rgb(43, 39, 63)
                } else {
                    Color::Reset
                }
            );
        }
    }
}

#[test]
fn configured_pane_title_keeps_the_exact_hotkey_after_unicode_text() {
    use myr::{pane::Pane, pane_set};
    let panes = pane_set![(TABLE, "records", 'r')];
    let mut terminal = Terminal::new(TestBackend::new(40, 8)).unwrap();
    terminal
        .draw(|frame| {
            Pane::from_definition(panes.get(TABLE))
                .with_title("écran records")
                .render(frame, frame.area(), Theme::new(true));
        })
        .unwrap();
    let hints: Vec<_> = (0..40)
        .map(|x| &terminal.backend().buffer()[(x, 0)])
        .filter(|cell| cell.modifier.contains(Modifier::BOLD))
        .collect();
    assert_eq!(hints.len(), 1);
    assert_eq!(hints[0].symbol(), "r");
}

#[path = "interaction/form_session.rs"]
mod form_session;

#[path = "interaction/action_buttons.rs"]
mod action_buttons;

#[path = "interaction/confirmation.rs"]
mod confirmation;
