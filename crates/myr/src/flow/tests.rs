use super::*;
use crate::{
    focus::{Focus, Target},
    interaction::{InputDispatcher, InputResult},
    keys::Keymap,
    pane::PaneHost,
    theme::{BuiltinTheme, Theme},
};
use crossterm::event::{KeyEvent, KeyModifiers, MouseEvent};
use ratatui::{Terminal, backend::TestBackend, buffer::Buffer};
const PANE: PaneId = PaneId("flow");
fn nodes() -> Vec<Node<u8>> {
    vec![
        Node::new(1, "Services", "120 units", Some(120.0)).children(vec![
            Node::new(2, "Cloud", "90 units", Some(90.0)),
            Node::new(3, "Support", "30 units", Some(30.0)),
        ]),
    ]
}
fn flow() -> Flow<u8> {
    Flow::new(
        Summary::new("Work", vec!["120 units received".into()]),
        nodes(),
        vec![
            Node::new(4, "Delivered", "70 units", Some(70.0)).value_role(Role::Positive),
            Node::new(5, "Unmeasured", "? units", None).value_role(Role::Warning),
            Node::new(6, "Idle", "0 units", Some(0.0)),
        ],
    )
    .unwrap()
}
fn draw<Id: Clone + Ord>(flow: &mut Flow<Id>, width: u16, height: u16, theme: Theme) -> Buffer {
    draw_with_focus(flow, width, height, theme, true)
}
fn draw_with_focus<Id: Clone + Ord>(
    flow: &mut Flow<Id>,
    width: u16,
    height: u16,
    theme: Theme,
    focused: bool,
) -> Buffer {
    let mut terminal = Terminal::new(TestBackend::new(width + 4, height + 4)).unwrap();
    terminal
        .draw(|frame| {
            let area = Rect::new(2, 2, width, height);
            flow.render(
                frame,
                View {
                    area,
                    outer: area,
                    theme,
                    focused,
                    bordered: false,
                },
            );
        })
        .unwrap();
    terminal.backend().buffer().clone()
}
#[test]
fn validates_replacement_and_retains_surviving_focus_and_expansion() {
    let mut f = flow();
    assert!(f.select(&3));
    assert!(f.is_expanded(&1));
    assert_eq!(f.copy_text().as_deref(), Some("Support\t30 units"));
    for weight in [f64::NAN, f64::INFINITY, -1.0] {
        assert_eq!(
            f.replace(
                Summary::new("bad", vec![]),
                vec![Node::new(7, "bad", "", Some(weight))],
                vec![]
            ),
            Err(Error::InvalidWeight)
        );
        assert_eq!(f.selected(), Some(&3));
    }
    assert_eq!(
        f.replace(
            Summary::new("bad", vec![]),
            nodes(),
            vec![Node::new(3, "duplicate", "", None)]
        ),
        Err(Error::DuplicateId)
    );
    f.replace(Summary::new("new", vec![]), nodes(), vec![])
        .unwrap();
    assert_eq!(f.selected(), Some(&3));
    assert!(f.is_expanded(&1));
    f.set_expanded(&1, false);
    assert_eq!(f.selected(), Some(&1));
    assert!(!f.select(&99));
    f.replace(Summary::new("empty", vec![]), vec![], vec![])
        .unwrap();
    assert_eq!(f.selected(), None);
    assert_eq!(f.copy_text().as_deref(), Some(""));
}
#[test]
fn shared_input_discovers_tree_commands_and_preserves_host_navigation() {
    let mut f = flow();
    let mut host = PaneHost::<()>::default();
    let mut focus = Focus::new(vec![Target::new(PANE, Kind::List)], PANE).unwrap();
    let mut input = InputDispatcher::new(
        Keymap::new(vec![Binding::new(
            vec![Key::char('h')],
            Action::Parent,
            "Parent",
        )])
        .unwrap(),
    );
    input.configure_navigation(crate::focus::NavigationKeys::Hl, true, &mut focus);
    let active = input.active_for(focus.context(), &f).unwrap();
    assert!(
        active
            .bindings()
            .any(|b| b.command_name == Some("toggleChildren"))
    );
    let mut send = |code| {
        input
            .event(
                &mut host,
                &mut focus,
                &mut f,
                Event::Key(KeyEvent::new(code, KeyModifiers::NONE)),
                Instant::now(),
            )
            .unwrap()
    };
    assert_eq!(
        send(KeyCode::Char('h')),
        InputResult::Action(Action::Parent, 1)
    );
    assert_eq!(send(KeyCode::Char(' ')), InputResult::Handled);
    assert_eq!(send(KeyCode::Char('j')), InputResult::Handled);
    assert_eq!(send(KeyCode::Enter), InputResult::Message(2));
    send(KeyCode::Char('y'));
    assert_eq!(
        input.clipboard().take_copy().as_deref(),
        Some("Cloud\t90 units")
    );
    assert_eq!(
        f.event(Event::Action(Action::Back, 1), Instant::now()),
        Outcome::Ignored
    );
    assert_eq!(
        f.event(Event::Action(Action::Escape, 1), Instant::now()),
        Outcome::Ignored
    );
    f.event(Event::Action(Action::Left, 1), Instant::now());
    assert_eq!(f.selected(), Some(&1));
}
#[test]
fn pointer_hits_copy_regions_and_responsive_rendering_keep_node_identity() {
    let mut f = flow();
    for (width, height) in [(120, 24), (80, 24), (24, 12), (4, 3), (0, 0)] {
        for color in [true, false] {
            let buffer = draw(
                &mut f,
                width,
                height,
                Theme::builtin(BuiltinTheme::Paper, color),
            );
            for hit in &f.hits {
                assert_eq!(hit.row.intersection(f.area), hit.row);
                assert_eq!(hit.text.intersection(f.area), hit.text);
            }
            for cell in buffer.content.iter().filter(|_| !color) {
                assert_eq!(cell.fg, ratatui::style::Color::Reset);
            }
        }
    }
    let buffer = draw(&mut f, 120, 24, Theme::new(true));
    let text: String = buffer.content.iter().map(|c| c.symbol()).collect();
    for value in ["120 units", "70 units", "? units", "0 units"] {
        assert!(text.contains(value), "{text}");
    }
    let hit = f.hits.iter().find(|h| h.id == 1).unwrap();
    let click = |x, y| {
        Event::Mouse(MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: x,
            row: y,
            modifiers: KeyModifiers::NONE,
        })
    };
    assert_eq!(
        f.event(click(hit.disclosure.x, hit.disclosure.y), Instant::now()),
        Outcome::Handled
    );
    assert!(f.is_expanded(&1));
    assert!(f.hits.is_empty());
    draw(&mut f, 80, 24, Theme::new(true));
    let hit = f.hits.iter().find(|h| h.id == 3).unwrap();
    let copied = hit.text;
    assert_eq!(
        f.event(click(hit.text.x + 3, hit.text.y), Instant::now()),
        Outcome::Message(3)
    );
    assert_eq!(f.copy_regions(), Some(vec![copied]));
    assert_eq!(f.copy_text().as_deref(), Some("Support\t30 units"));
    draw(&mut f, 120, 24, Theme::new(true));
    assert_eq!(f.selected(), Some(&3));
    assert!(f.is_expanded(&1));
    draw(&mut f, 0, 0, Theme::new(true));
    assert!(f.copy_regions().unwrap().is_empty());
    assert_eq!(
        f.event(click(copied.x, copied.y), Instant::now()),
        Outcome::Ignored
    );
}

#[test]
fn group_click_focuses_then_toggles_and_enter_activates() {
    let mut f = flow();
    f.select(&4);
    let click = |f: &mut Flow<u8>, pos: Position| {
        f.event(
            Event::Mouse(MouseEvent {
                kind: MouseEventKind::Down(MouseButton::Left),
                column: pos.x,
                row: pos.y,
                modifiers: KeyModifiers::NONE,
            }),
            Instant::now(),
        )
    };
    let caption = |f: &mut Flow<u8>| {
        draw(f, 120, 24, Theme::new(true));
        f.hits.iter().find(|hit| hit.id == 1).unwrap().text
    };
    let label = caption(&mut f);
    assert_eq!(
        click(&mut f, Position::new(label.x + 2, label.y)),
        Outcome::Handled
    );
    assert_eq!(f.selected(), Some(&1));
    assert!(!f.is_expanded(&1));

    let label = caption(&mut f);
    assert_eq!(
        click(&mut f, Position::new(label.x, label.y + 1)),
        Outcome::Handled
    );
    assert!(f.is_expanded(&1));
    draw(&mut f, 120, 24, Theme::new(true));
    let area = f.ribbons.area;
    let ribbon = (area.y..area.bottom())
        .flat_map(|y| (area.x..area.right()).map(move |x| Position::new(x, y)))
        .find(|&pos| {
            f.ribbons.at(pos) == Some(&1) && f.hits.iter().all(|hit| !hit.row.contains(pos))
        })
        .unwrap();
    assert_eq!(click(&mut f, ribbon), Outcome::Handled);
    assert!(!f.is_expanded(&1));
    assert_eq!(
        f.event(Event::Action(Action::Accept, 1), Instant::now()),
        Outcome::Message(1)
    );
}

#[test]
fn wheel_scroll_keeps_focus_and_keyboard_motion_reveals_it() {
    let mut f = Flow::new(
        Summary::new("Work", vec![]),
        (0..40)
            .map(|id| Node::new(id, format!("Node {id}"), "1", Some(1.0)))
            .collect(),
        vec![],
    )
    .unwrap();
    draw(&mut f, 80, 16, Theme::new(true));
    f.event(Event::Action(Action::HalfDown, 1), Instant::now());
    assert_eq!(f.selected(), Some(&3));
    draw(&mut f, 80, 16, Theme::new(true));
    let before = f.scroll.offset();
    for _ in 0..5 {
        f.event(
            Event::Mouse(MouseEvent {
                kind: MouseEventKind::ScrollDown,
                column: 3,
                row: 8,
                modifiers: KeyModifiers::NONE,
            }),
            Instant::now(),
        );
    }
    draw(&mut f, 80, 16, Theme::new(true));
    assert!(f.scroll.offset() > before);
    assert_eq!(f.selected(), Some(&3));
    assert!(f.copy_regions().unwrap().is_empty());
    assert_eq!(f.copy_text().as_deref(), Some("Node 3\t1"));
    f.event(Event::Action(Action::Last, 1), Instant::now());
    draw(&mut f, 120, 16, Theme::new(true));
    assert_eq!(f.selected(), Some(&39));
    assert!(!f.copy_regions().unwrap().is_empty());
}

#[test]
fn snapshot_restores_focus_expansion_scroll_and_full_copy_after_empty_filter() {
    let mut f = flow();
    f.select(&3);
    draw(&mut f, 80, 10, Theme::new(true));
    let snapshot = f.clone();
    let offset = f.scroll.offset();
    let regions = f.copy_regions();
    let copied = f.copy_text();
    f.replace(Summary::new("Filtered", vec![]), vec![], vec![])
        .unwrap();
    draw(&mut f, 80, 10, Theme::new(true));
    assert!(f.selected().is_none());
    f = snapshot;
    assert_eq!(f.selected(), Some(&3));
    assert!(f.is_expanded(&1));
    assert_eq!(f.scroll.offset(), offset);
    assert_eq!(f.copy_text(), copied);
    assert_eq!(f.copy_regions(), regions);
    draw(&mut f, 120, 24, Theme::new(true));
    assert_eq!(f.selected(), Some(&3));
    assert!(!f.copy_regions().unwrap().is_empty());
}

#[test]
fn sankey_thickness_and_shared_ports_connect_children_to_the_correct_parent() {
    let mut f = flow();
    f.set_expanded(&1, true);
    let nodes = visible(&f.incoming, &f.outgoing, &f.expanded);
    let g = geometry::Geometry::new(&nodes, 24, false);
    let s = &g.stations;
    // Services 120 = Cloud 90 + Support 30. Their adjacent ports exactly tile Services.
    assert_eq!(s[1].parent, Some(0));
    assert_eq!(s[2].stage, -2);
    assert!((s[1].port.height / s[2].port.height - 3.).abs() < 1e-8);
    assert!((s[1].attachment.top - s[0].port.top).abs() < 1e-8);
    assert!((s[1].attachment.top + s[1].attachment.height - s[2].attachment.top).abs() < 1e-8);
    assert!(
        (s[2].attachment.top + s[2].attachment.height - s[0].port.top - s[0].port.height).abs()
            < 1e-8
    );
    draw(&mut f, 120, 24, Theme::new(true));
    let r = &f.ribbons;
    let covered: Vec<_> = (r.area.x..r.area.right())
        .filter_map(|x| {
            (r.area.y..r.area.bottom()).find_map(|y| {
                let p = Position::new(x, y);
                (r.at(p) == Some(&2) && f.hits.iter().all(|h| !h.row.contains(p))).then_some(p)
            })
        })
        .collect();
    assert!(covered.len() > 12 && covered.windows(2).any(|p| p[0].y != p[1].y));
    let p = covered[covered.len() / 2];
    let event = Event::Mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: p.x,
        row: p.y,
        modifiers: KeyModifiers::NONE,
    });
    assert_eq!(f.event(event, Instant::now()), Outcome::Handled);
    assert_eq!(f.selected(), Some(&2));
    assert_eq!(
        f.event(Event::Action(Action::Accept, 1), Instant::now()),
        Outcome::Message(2)
    );
}

fn expanded_color_flow() -> Flow<u8> {
    use ratatui::style::Color::Rgb;
    let mut f = Flow::new(
        Summary::new("Pool", vec![]).color(Rgb(60, 140, 240)),
        vec![
            Node::new(1, "Source", "100", Some(100.))
                .color(Rgb(40, 180, 100))
                .children(vec![Node::new(2, "Channel", "100", Some(100.))]),
        ],
        vec![
            Node::new(3, "Use", "100", Some(100.))
                .color(Rgb(220, 80, 80))
                .children(vec![
                    Node::new(4, "Special", "100", Some(100.)).color(Rgb(160, 160, 160)),
                ]),
        ],
    )
    .unwrap();
    f.set_expanded(&1, true);
    f.set_expanded(&3, true);
    f
}

#[test]
fn ribbon_colors_follow_actual_left_and_right_nodes_across_the_pool() {
    use ratatui::style::Color::{Reset, Rgb};
    let green = Rgb(40, 180, 100);
    let blue = Rgb(60, 140, 240);
    let red = Rgb(220, 80, 80);
    let grey = Rgb(160, 160, 160);
    let mut f = expanded_color_flow();
    let dark = draw_with_focus(&mut f, 121, 28, Theme::new(true), false);
    let light = draw_with_focus(
        &mut f,
        121,
        28,
        Theme::builtin(BuiltinTheme::Paper, true),
        false,
    );
    let row = 18;
    // Four links: inherited green → green, green → blue, blue → red, red → grey.
    for (x, expected_dark, expected_light) in [
        (22, green, green),
        (32, Rgb(36, 148, 85), Rgb(81, 192, 127)),
        (42, green, green),
        (43, Rgb(36, 148, 85), Rgb(81, 192, 127)),
        (52, Rgb(44, 132, 141), Rgb(89, 176, 183)),
        (61, Rgb(52, 116, 197), Rgb(97, 160, 239)),
        (62, blue, blue),
        (63, Rgb(52, 116, 197), Rgb(97, 160, 239)),
        (72, Rgb(116, 92, 133), Rgb(161, 136, 175)),
        (81, Rgb(180, 68, 69), Rgb(225, 112, 111)),
        (82, red, red),
        (83, Rgb(180, 68, 69), Rgb(225, 112, 111)),
        (92, Rgb(156, 100, 101), Rgb(201, 144, 143)),
        (101, Rgb(132, 132, 133), Rgb(177, 176, 175)),
        (102, grey, grey),
    ] {
        assert_eq!(dark[(x, row)].fg, expected_dark, "dark column {x}");
        assert_eq!(light[(x, row)].fg, expected_light, "light column {x}");
    }
    assert!(!dark.content.iter().any(|c| {
        c.symbol()
            .chars()
            .any(|ch| ('\u{2800}'..='\u{28ff}').contains(&ch))
    }));
    let mono = draw(&mut f, 121, 28, Theme::new(false));
    assert!(mono.content.iter().all(|c| c.fg == Reset && c.bg == Reset));
}

#[test]
fn group_labels_take_the_ribbon_ink_and_leave_short_line_padding_visible() {
    use ratatui::style::{Color::Rgb, Modifier};

    let mut flow = expanded_color_flow();
    flow.incoming[0].children[0].color = Some(Rgb(220, 190, 85));
    flow.incoming[0].label = "Input channels".into();
    flow.incoming[0].value = "水".into();
    let theme = Theme::builtin(BuiltinTheme::Slate, true);
    let mut bare = flow.clone();
    bare.incoming[0].label.clear();
    bare.incoming[0].value.clear();
    for focused in [false, true] {
        let underlay = draw_with_focus(&mut bare, 121, 33, theme, focused);
        let labeled = draw_with_focus(&mut flow, 121, 33, theme, focused);
        let rect = flow.hits.iter().find(|h| h.id == 1).unwrap().text;
        let mut colors = std::collections::HashSet::new();
        for x in rect.x..rect.right() - 2 {
            let raw = &underlay[(x, rect.y)];
            assert_eq!(raw.symbol(), "█");
            let text = &labeled[(x, rect.y)];
            assert_eq!(text.bg, raw.fg);
            colors.insert(text.bg);
            assert_eq!(text.modifier.contains(Modifier::BOLD), focused);
        }
        assert!(colors.len() > 1);
        assert_eq!(labeled[(rect.x, rect.y + 1)].symbol(), "水");
        assert_eq!(
            labeled[(rect.x, rect.y + 1)].bg,
            underlay[(rect.x, rect.y + 1)].fg
        );
        for x in rect.x + 2..rect.right() {
            assert_eq!(labeled[(x, rect.y + 1)], underlay[(x, rect.y + 1)]);
        }
    }
}

#[test]
fn caption_preserves_readable_value_roles_and_avoids_identical_terminal_colors() {
    for theme in [Theme::builtin(BuiltinTheme::Slate, true), Theme::new(true)] {
        let warning = theme.style(Role::Warning).fg.unwrap();
        let (band, backing) = match warning {
            Color::Rgb(..) => (Color::Rgb(200, 190, 75), Color::Rgb(200, 190, 75)),
            _ => (warning, theme.base_style().bg.unwrap_or(Color::Reset)),
        };
        let mut flow = expanded_color_flow();
        flow.incoming[0].color = Some(band);
        flow.incoming[0].value_role = Role::Warning;
        flow.select(&2);
        let buffer = draw(&mut flow, 121, 33, theme);
        let caption = flow.hits.iter().find(|h| h.id == 1).unwrap().text;
        let value = &buffer[(caption.x, caption.y + 1)];
        assert_eq!(value.bg, backing);
        assert_eq!(value.fg, warning);
    }
}

#[test]
fn full_color_follows_the_focused_nodes_own_ribbon() {
    use ratatui::style::Color::Rgb;
    let mut f = expanded_color_flow();
    let theme = Theme::new(true);
    // Midpoints from the incoming leaf across the pool to the outgoing leaf.
    let inks = |b: &Buffer| [32, 52, 72, 92].map(|x| b[(x, 18)].fg);
    let normal = inks(&draw_with_focus(&mut f, 121, 28, theme, false));
    let [leaf, source, destination, child] = normal;
    let focused = draw(&mut f, 121, 28, theme);
    assert_eq!(
        inks(&focused),
        [leaf, Rgb(50, 160, 170), destination, child]
    );
    assert_eq!(focused[(43, 18)].fg, Rgb(40, 180, 100));
    assert_eq!(focused[(61, 18)].fg, Rgb(60, 140, 240));

    f.event(Event::Action(Action::Down, 1), Instant::now());
    assert_eq!(
        inks(&draw(&mut f, 121, 28, theme)),
        [Rgb(40, 180, 100), source, destination, child]
    );
    let click = Event::Mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: 72,
        row: 18,
        modifiers: KeyModifiers::NONE,
    });
    assert_eq!(f.event(click, Instant::now()), Outcome::Handled);
    assert_eq!(f.selected(), Some(&3));
    let outgoing_focused = [leaf, source, Rgb(140, 110, 160), child];
    assert_eq!(inks(&draw(&mut f, 121, 28, theme)), outgoing_focused);
    assert_eq!(
        inks(&draw_with_focus(&mut f, 121, 28, theme, false)),
        normal
    );
    assert_eq!(inks(&draw(&mut f, 121, 28, theme)), outgoing_focused);
}

#[test]
fn expanded_child_stays_level_with_its_parent_away_from_the_center() {
    let f = Flow::new(
        Summary::new("Pool", vec![]),
        vec![],
        vec![
            Node::new(1, "First", "10", Some(10.)).children(vec![Node::new(
                2,
                "Child",
                "10",
                Some(10.),
            )]),
            Node::new(3, "Second", "90", Some(90.)),
        ],
    )
    .unwrap();
    let nodes = visible(&f.incoming, &f.outgoing, &[1].into());
    let g = geometry::Geometry::new(&nodes, 28, false);
    assert!(g.stations[0].port.middle() < 10.);
    assert!((g.stations[1].port.middle() - g.stations[0].port.middle()).abs() < 1e-8);
}

#[test]
fn interior_leaf_caption_clears_a_neighboring_expanded_ribbon() {
    let mut f = Flow::new(
        Summary::new("Pool", vec!["60 units".into()]),
        vec![Node::new(0, "Source", "60", Some(60.))],
        vec![
            Node::new(1, "First", "18", Some(18.)).children(vec![
                Node::new(2, "Smaller", "6", Some(6.)),
                Node::new(3, "Larger", "12", Some(12.)),
            ]),
            Node::new(4, "Another destination", "10", Some(10.)),
            Node::new(5, "Third", "14", Some(14.)),
            Node::new(6, "Fourth", "18", Some(18.)),
        ],
    )
    .unwrap();
    f.set_expanded(&1, true);
    for width in [74, 114] {
        draw(&mut f, width, 25, Theme::new(true));
        let label = f.hits.iter().find(|hit| hit.id == 4).unwrap().text;
        assert!((label.y..label.bottom()).all(|y| {
            (label.x..label.right()).all(|x| f.ribbons.at(Position::new(x, y)) != Some(&3))
        }));
    }
}

#[test]
fn bar_edges_match_the_ribbon_at_each_port() {
    use ratatui::style::Modifier;

    let mut f = Flow::new(
        Summary::new("Pool", vec![]),
        vec![Node::new(1, "Input", "100", Some(100.))],
        vec![Node::new(2, "Output", "100", Some(100.))],
    )
    .unwrap();
    let mut partial_edges = 0;
    for height in [15, 24, 37] {
        let buffer = draw(&mut f, 121, height, Theme::new(true));
        for y in 3..height + 2 {
            let shape = |x| {
                let cell = &buffer[(x, y)];
                (cell.symbol(), cell.modifier.contains(Modifier::REVERSED))
            };
            let expected = shape(23);
            partial_edges += usize::from(expected.0 != "█" && expected.0 != " ");
            for x in [22, 61, 62, 63, 101, 102] {
                assert_eq!(shape(x), expected, "height {height}, ({x}, {y})");
            }
        }
    }
    assert!(
        partial_edges >= 2,
        "the fixtures must exercise sub-row boundaries"
    );
    f.replace(
        Summary::new("Pool", vec![]),
        vec![Node::new(1, "Input", "100", Some(100.))],
        vec![
            Node::new(2, "Tiny", "1", Some(1.)),
            Node::new(3, "Other", "99", Some(99.)),
        ],
    )
    .unwrap();
    let buffer = draw(&mut f, 121, 24, Theme::new(true));
    let mut seen = false;
    for y in 3..26 {
        if f.ribbons.at(Position::new(102, y)) == Some(&2) {
            seen = true;
            assert_ne!(buffer[(102, y)].symbol(), "█");
            assert_eq!(buffer[(102, y)].symbol(), buffer[(101, y)].symbol());
            assert_eq!(buffer[(102, y)].modifier, buffer[(101, y)].modifier);
        }
    }
    assert!(seen);
}

#[test]
fn incoming_groups_meet_at_one_captioned_pool() {
    let mut flow = Flow::new(
        Summary::new("Throughput", vec![]),
        vec![
            Node::new(1, "Line A", "80", Some(80.)).children(vec![
                Node::new(2, "Intake", "50", Some(50.)),
                Node::new(3, "Rework", "30", Some(30.)),
            ]),
            Node::new(4, "Line B", "20", Some(20.)).children(vec![Node::new(
                5,
                "Rework",
                "20",
                Some(20.),
            )]),
        ],
        vec![Node::new(6, "Complete", "100", Some(100.))],
    )
    .unwrap();
    flow.set_expanded(&1, true);
    flow.set_expanded(&4, true);
    let theme = Theme::builtin(BuiltinTheme::Paper, true);
    let before = draw(&mut flow, 120, 28, theme);
    flow.summary = flow.summary.pool_caption("All items", "100");
    let after = draw(&mut flow, 120, 28, theme);
    let changed_rows = (flow.area.y..flow.area.bottom())
        .filter_map(|y| {
            let mut line = String::new();
            for x in flow.area.x..flow.area.right() {
                if after[(x, y)] != before[(x, y)] {
                    line.push_str(after[(x, y)].symbol());
                    assert_eq!(after[(x, y)].bg, before[(x, y)].fg);
                }
            }
            (!line.is_empty()).then_some(line)
        })
        .collect::<Vec<_>>();
    assert_eq!(changed_rows, ["All items", "100"]);
    for (id, expected) in [(3, "Rework\t30"), (5, "Rework\t20")] {
        flow.select(&id);
        assert_eq!(flow.copy_text().as_deref(), Some(expected));
        assert_eq!(
            flow.event(Event::Action(Action::Accept, 1), Instant::now()),
            Outcome::Message(id)
        );
    }
    draw(&mut flow, 20, 10, theme);
}

#[test]
fn thin_links_stay_connected_and_the_pool_caption_follows_the_painted_cells() {
    use ratatui::style::{Color, Modifier};
    let make_side = |first: u8, weights: &[u16]| {
        weights
            .iter()
            .enumerate()
            .map(|(i, &n)| {
                Node::new(first + i as u8, "Station", n.to_string(), Some(n.into()))
                    .color(Color::Rgb(40, 160, 120))
            })
            .collect()
    };
    for (width, height) in [(80, 34), (120, 42)] {
        let mut f = Flow::new(
            Summary::new("Work", vec![]).color(Color::Rgb(65, 165, 245)),
            make_side(0, &[12, 2, 3600, 3, 3, 8000, 414]),
            make_side(10, &[7, 4400, 3400, 1510, 8, 2709]),
        )
        .unwrap();
        let theme = Theme::builtin(BuiltinTheme::Slate, true);
        let plain = draw_with_focus(&mut f, width, height, theme, false);
        // Inspect the leading hairline before it joins its neighbor at the pool.
        // A shared painted half-row at each column boundary connects a stroke
        // even where the curve moves more than a terminal half-row per column.
        let id = 0;
        let area = f.ribbons.area;
        let start = (area.x..area.right())
            .find(|&x| {
                (area.y..area.bottom()).any(|y| f.ribbons.at(Position::new(x, y)) == Some(&id))
            })
            .unwrap();
        let pool_x = (area.x..area.right())
            .find(|&x| {
                (area.y..area.bottom()).any(|y| plain[(x, y)].fg == Color::Rgb(65, 165, 245))
            })
            .unwrap();
        let ink_at = |x: u16| {
            if x == start {
                return Color::Rgb(40, 160, 120);
            }
            crate::theme::Gradient::new(Color::Rgb(37, 135, 105), Color::Rgb(57, 139, 205))
                .step(usize::from(x - start - 1), usize::from(pool_x - start - 1))
        };
        let mut previous = BTreeSet::new();
        let mut occupied = BTreeSet::new();
        for x in start..start + (pool_x - start) * 2 / 3 {
            let mut halves = BTreeSet::new();
            let bg = theme.base_style().bg.unwrap();
            let ink = ink_at(x);
            for y in area.y..area.bottom() {
                if f.ribbons.at(Position::new(x, y)) != Some(&id) {
                    continue;
                }
                let cell = &plain[(x, y)];
                assert!(
                    [cell.fg, cell.bg].iter().all(|c| *c == bg || *c == ink),
                    "edge must use the same ink as the ribbon interior at ({x}, {y})"
                );
                let rev = cell.modifier.contains(Modifier::REVERSED);
                match cell.symbol() {
                    "█" => {
                        halves.extend([2 * y, 2 * y + 1]);
                    }
                    "▄" => {
                        if (if rev { cell.fg } else { cell.bg }) != bg {
                            halves.insert(2 * y);
                        }
                        if (if rev { cell.bg } else { cell.fg }) != bg {
                            halves.insert(2 * y + 1);
                        }
                    }
                    symbol => panic!("unexpected hairline glyph {symbol}"),
                }
            }
            assert!(!halves.is_empty(), "missing hairline at {x}");
            assert!(
                previous.is_empty() || !previous.is_disjoint(&halves),
                "break at {x}"
            );
            occupied.extend(halves.iter().copied());
            previous = halves;
        }
        assert!(occupied.len() >= 5);
        f.summary = f.summary.pool_caption("All work", "12,034 units");
        let caption = draw_with_focus(&mut f, width, height, theme, false);
        for word in ["All work", "12,034 units"] {
            let (x, y) = (area.y..area.bottom())
                .find_map(|y| {
                    let text: String = (area.x..area.right())
                        .map(|x| caption[(x, y)].symbol())
                        .collect();
                    text.find(word)
                        .map(|i| (area.x + text[..i].chars().count() as u16, y))
                })
                .unwrap();
            for column in x..x + word.len() as u16 {
                let underneath = &plain[(column, y)];
                let expected = match underneath.symbol() {
                    "█" => underneath.fg,
                    "▄" if underneath.bg != theme.base_style().bg.unwrap() => underneath.fg,
                    " " | "▄" => theme.base_style().bg.unwrap(),
                    glyph => panic!("unexpected glyph under pool caption: {glyph}"),
                };
                assert_eq!(
                    caption[(column, y)].bg,
                    expected,
                    "caption at ({column},{y})"
                );
            }
        }
    }
}

fn canal_nodes() -> Vec<Node<u8>> {
    vec![Node::new(1, "Canal", "30", Some(30.)).children(vec![
        Node::new(2, "Headgate", "32", Some(32.))
            .children(vec![Node::new(3, "Inlet", "32", Some(32.))])
            .split_out(
                Some(24.),
                vec![Node::new(4, "Nursery", "8", Some(8.)).children(vec![
                    Node::new(5, "Seedlings", "4", Some(4.)),
                    Node::new(6, "Cuttings", "2.5", Some(2.5)),
                    Node::new(7, "Saplings", "1.5", Some(1.5)),
                ])],
            ),
        Node::new(8, "Spring", "6", Some(6.)),
    ])]
}

#[test]
fn split_tiles_the_source_and_only_onward_weight_reaches_the_pool() {
    let roots = canal_nodes();
    let nodes = visible(&roots, &[], &[1, 2, 4].into());
    let graph = geometry::Geometry::new(&nodes, 45, false);
    let station = |id| &graph.stations[nodes.iter().position(|v| v.node.id == id).unwrap()];
    let hub = graph.stations.last().unwrap();
    let unit = station(2).port.height / 32.;
    assert!(unit > 0.);
    let equal = |a: f64, b: f64| assert!((a - b).abs() < 1e-8, "{a} vs {b}");
    for (id, amount) in [
        (1, 30.),
        (2, 32.),
        (3, 32.),
        (4, 8.),
        (5, 4.),
        (6, 2.5),
        (7, 1.5),
        (8, 6.),
    ] {
        equal(station(id).port.height, amount * unit);
    }
    equal(station(2).link_port.height, 24. * unit);
    equal(station(2).attachment.height, 24. * unit);
    equal(station(4).attachment.top, station(2).port.top);
    equal(
        station(4).attachment.top + station(4).attachment.height,
        station(2).link_port.top,
    );
    equal(
        station(2).link_port.top + station(2).link_port.height,
        station(2).port.top + station(2).port.height,
    );
    equal(
        station(2).attachment.top + station(2).attachment.height,
        station(8).attachment.top,
    );
    equal(station(5).attachment.top, station(4).port.top);
    equal(
        station(7).attachment.top + station(7).attachment.height,
        station(4).port.top + station(4).port.height,
    );
    equal(station(3).attachment.height, station(2).port.height);
    equal(hub.port.height, 30. * unit);
    assert_eq!(
        (station(2).stage, station(4).stage, station(5).stage),
        (-2, -1, 0)
    );
    assert!(station(7).port.top + station(7).port.height < hub.port.top);

    // A fork attached directly to the pool still contributes only its onward band.
    let direct = roots.into_iter().next().unwrap().children;
    for open in [BTreeSet::new(), [2, 4].into()] {
        let nodes = visible(&direct, &[], &open);
        let g = geometry::Geometry::new(&nodes, 45, false);
        equal(
            g.stations.last().unwrap().port.height / g.stations[0].port.height,
            0.9375,
        );
    }
}

#[test]
fn side_destinations_keep_typed_focus_activation_and_copy_in_a_narrow_view() {
    let mut f = Flow::new(Summary::new("Pool", vec![]), canal_nodes(), vec![]).unwrap();
    assert!(f.select(&5));
    assert!(f.is_expanded(&1) && f.is_expanded(&4));
    assert!(!f.is_expanded(&2));
    for width in [120, 80, 36] {
        draw(&mut f, width, 30, Theme::new(true));
        let hit = f.hits.iter().find(|h| h.id == 5).unwrap().text;
        assert!(hit.width > 0);
        assert_eq!(
            f.event(
                Event::Mouse(MouseEvent {
                    kind: MouseEventKind::Down(MouseButton::Left),
                    column: hit.x,
                    row: hit.y,
                    modifiers: KeyModifiers::NONE,
                }),
                Instant::now()
            ),
            Outcome::Message(5)
        );
        assert_eq!(f.copy_regions(), Some(vec![hit]));
        assert_eq!(f.copy_text().as_deref(), Some("Seedlings\t4"));
    }
    assert!(f.set_expanded(&4, false));
    assert_eq!(f.selected(), Some(&4));
    f.event(Event::Action(Action::Right, 1), Instant::now());
    f.event(Event::Action(Action::Right, 1), Instant::now());
    assert_eq!(
        f.event(Event::Action(Action::Accept, 1), Instant::now()),
        Outcome::Message(5)
    );
    f.replace(Summary::new("Updated", vec![]), canal_nodes(), vec![])
        .unwrap();
    assert_eq!(f.selected(), Some(&5));
    let snapshot = f.clone();
    f.replace(Summary::new("Empty", vec![]), vec![], vec![])
        .unwrap();
    assert_eq!(f.selected(), None);
    f = snapshot;
    assert_eq!(f.copy_text().as_deref(), Some("Seedlings\t4"));
    assert!(f.set_expanded(&1, false));
    assert_eq!(f.selected(), Some(&1));
    draw(&mut f, 80, 30, Theme::new(true));
    assert!(!f.hits.iter().any(|h| h.id == 4 || h.id == 5));
}

#[test]
fn sparse_diversion_keeps_typed_targets_and_monochrome_focus_when_panning() {
    use ratatui::style::Modifier;

    #[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
    enum Gauge {
        Intake,
        Supply(u16),
        Nursery,
        Tap(u16),
        Outlet,
    }
    use Gauge::*;

    let intake = Node::new(Intake, "Intake", "7 L/s", Some(7.))
        .children(vec![Node::new(Supply(1), "Meter", "7 L/s", Some(7.))])
        .split_out(
            None,
            vec![Node::new(Nursery, "Nursery", "?", None).children(vec![
                Node::new(Tap(1), "Meter", "offline", None).value_role(Role::Warning),
                Node::new(Tap(2), "Standby", "0 L/s", Some(0.)),
            ])],
        );
    let mut flow = Flow::new(
        Summary::new("Water", vec![]),
        vec![intake, Node::new(Supply(2), "Well", "2 L/s", Some(2.))],
        vec![Node::new(Outlet, "Orchard", "2 L/s", Some(2.))],
    )
    .unwrap()
    .align_leaves_to_edges();

    assert!(flow.select(&Supply(1)));
    assert!(flow.set_expanded(&Nursery, true));
    let plain = Theme::new(false);
    draw(&mut flow, 32, 28, plain);
    assert!(flow.hits.iter().any(|hit| hit.id == Supply(1)));
    assert!(!flow.hits.iter().any(|hit| hit.id == Tap(1)));
    assert_eq!(flow.copy_text().as_deref(), Some("Meter\t7 L/s"));

    assert!(flow.select(&Tap(1)));
    let buffer = draw(&mut flow, 32, 28, plain);
    assert!(!flow.hits.iter().any(|hit| hit.id == Supply(1)));
    let area = |id| flow.hits.iter().find(|hit| hit.id == id).unwrap().text;
    let missing = area(Tap(1));
    let zero = area(Tap(2));
    let reading = |rect: Rect| {
        (rect.x..rect.right())
            .map(|x| buffer[(x, rect.y + 1)].symbol())
            .collect::<String>()
    };
    assert_eq!(reading(missing), "offline");
    assert!(reading(zero).starts_with("0 L/s"));
    let reversed = |rect: Rect| {
        buffer[(rect.x, rect.y)]
            .modifier
            .contains(Modifier::REVERSED)
    };
    assert!(reversed(missing) && !reversed(zero));
    assert_eq!(flow.copy_regions(), Some(vec![missing]));
    assert_eq!(flow.copy_text().as_deref(), Some("Meter\toffline"));
    assert_eq!(
        flow.event(Event::Action(Action::Accept, 1), Instant::now()),
        Outcome::Message(Tap(1))
    );
    let click = Event::Mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: zero.x,
        row: zero.y + 1,
        modifiers: KeyModifiers::NONE,
    });
    assert_eq!(flow.event(click, Instant::now()), Outcome::Message(Tap(2)));
    assert_eq!(flow.copy_regions(), Some(vec![zero]));
    assert_eq!(flow.copy_text().as_deref(), Some("Standby\t0 L/s"));
    assert!(flow.set_expanded(&Nursery, false));
    assert_eq!(flow.selected(), Some(&Nursery));
    assert!(flow.is_expanded(&Intake));
}

#[test]
fn split_validation_is_atomic_and_missing_amounts_stay_unscaled() {
    let root = |gross, onward, dest| {
        Node::new(1, "Input", "gross", gross)
            .split_out(onward, vec![Node::new(2, "Diverted", "side", dest)])
    };
    let mut f = Flow::new(
        Summary::new("Initial", vec![]),
        vec![root(Some(10.), None, Some(3.))],
        vec![],
    )
    .unwrap();
    f.select(&2);
    let nodes = visible(&f.incoming, &f.outgoing, &f.expanded);
    let g = geometry::Geometry::new(&nodes, 24, false);
    assert!(g.stations[1].attachment.height > 0.);
    assert_eq!(g.stations[0].link_port.height, 0.);
    assert_eq!(g.stations.last().unwrap().port.height, 0.);
    for (incoming, outgoing, err) in [
        (
            vec![root(Some(10.), Some(8.), Some(3.))],
            vec![],
            Error::InvalidSplit,
        ),
        (
            vec![root(Some(0.), None, Some(f64::MIN_POSITIVE))],
            vec![],
            Error::InvalidSplit,
        ),
        (
            vec![root(None, Some(-1.), None)],
            vec![],
            Error::InvalidWeight,
        ),
        (
            vec![root(None, None, Some(f64::NAN))],
            vec![],
            Error::InvalidWeight,
        ),
        (
            vec![root(None, Some(f64::INFINITY), None)],
            vec![],
            Error::InvalidWeight,
        ),
        (vec![], vec![root(None, None, None)], Error::InvalidSplit),
        (
            vec![Node::new(3, "Intake", "?", None).split_out(None, vec![root(None, None, None)])],
            vec![],
            Error::InvalidSplit,
        ),
        (
            vec![root(None, None, None)],
            vec![Node::new(2, "Duplicate", "?", None)],
            Error::DuplicateId,
        ),
    ] {
        assert_eq!(
            f.replace(Summary::new("Invalid", vec![]), incoming, outgoing),
            Err(err)
        );
        assert_eq!(f.selected(), Some(&2));
        assert_eq!(f.summary.label, "Initial");
    }
    for node in [
        root(Some(0.3), Some(0.1), Some(0.2)),
        root(Some(10.), Some(2.), None),
        root(None, Some(2.), Some(3.)),
        root(Some(0.), Some(0.), None),
    ] {
        f.replace(Summary::new("Valid", vec![]), vec![node], vec![])
            .unwrap();
    }
}

#[test]
fn last_visible_source_keeps_its_amount_and_hit_area_inside_the_view() {
    let mut f = Flow::new(
        Summary::new("Sources", vec![]),
        (0..16)
            .map(|id| Node::new(id, format!("Source {id}"), format!("{id} units"), Some(1.)))
            .collect(),
        vec![],
    )
    .unwrap();
    let theme = Theme::new(true);
    draw(&mut f, 80, 12, theme);
    let area = f.ribbons.area;
    let nodes = visible(&f.incoming, &f.outgoing, &f.expanded);
    let geometry = geometry::Geometry::new(&nodes, area.height.into(), false);
    let center = geometry.stations[8].port.middle().floor() as usize;
    let last = usize::from(area.height - 1);
    f.scroll.restore_offset(center - last);
    let buffer = draw(&mut f, 80, 12, theme);
    let hit = f.hits.iter().find(|h| h.id == 8).unwrap().text;
    assert_eq!(hit.bottom(), area.bottom());
    assert_eq!(hit.height, 2);
    let value: String = (hit.x..hit.right())
        .map(|x| buffer[(x, hit.y + 1)].symbol())
        .collect();
    assert_eq!(value.trim_end(), "8 units");
    assert!(
        f.hits
            .iter()
            .filter(|h| h.id != 8)
            .all(|h| h.text.intersection(hit).is_empty())
    );
    let event = Event::Mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: hit.x,
        row: hit.y + 1,
        modifiers: KeyModifiers::NONE,
    });
    assert_eq!(f.event(event, Instant::now()), Outcome::Message(8));
    assert_eq!(f.copy_regions(), Some(vec![hit]));
    assert_eq!(f.copy_text().as_deref(), Some("Source 8\t8 units"));
}

#[test]
fn pool_caption_keeps_the_theme_foreground_on_vivid_and_dark_ribbons() {
    use ratatui::style::Color::Rgb;
    for (color, dark_ribbon, light_ribbon) in [
        (Rgb(239, 202, 64), Rgb(196, 166, 56), Rgb(240, 210, 98)),
        (Rgb(16, 35, 78), Rgb(17, 32, 68), Rgb(62, 76, 109)),
    ] {
        let mut flow = Flow::new(
            Summary::new("Work", vec![])
                .pool_caption("Pool", "50")
                .color(color),
            vec![Node::new(1, "Input", "50", Some(50.)).color(color)],
            vec![Node::new(2, "Use", "50", Some(50.)).color(color)],
        )
        .unwrap();
        for (theme, expected) in [
            (Theme::new(true), dark_ribbon),
            (Theme::builtin(BuiltinTheme::Paper, true), light_ribbon),
        ] {
            for (focused, expected) in [(false, expected), (true, color)] {
                let buffer = draw_with_focus(&mut flow, 121, 28, theme, focused);
                let cell = buffer.content.iter().find(|c| c.symbol() == "P").unwrap();
                assert_eq!(cell.bg, expected);
                assert_eq!(cell.fg, theme.base_style().fg.unwrap_or(Color::Reset));
            }
        }
    }
}

#[test]
fn edge_layout_keeps_collapsed_sources_and_diverted_sinks_at_opposite_edges() {
    let inputs = vec![
        Node::new(1, "Intake", "12", Some(12.))
            .children(vec![
                Node::new(2, "Upland", "8", Some(8.)).children(vec![
                    Node::new(3, "Springs", "6", Some(6.)).children(vec![Node::new(
                        4,
                        "East",
                        "6",
                        Some(6.),
                    )]),
                    Node::new(5, "Well", "2", Some(2.)),
                ]),
                Node::new(6, "Rain tank", "4", Some(4.)),
            ])
            .split_out(Some(9.), vec![Node::new(7, "Bypass", "3", Some(3.))]),
        Node::new(8, "Creek", "1", Some(1.)),
    ];
    let outputs = vec![
        Node::new(9, "Vines", "4.5", Some(4.5)),
        Node::new(10, "Orchard", "2.5", Some(2.5)).children(vec![Node::new(
            11,
            "Apples",
            "2.5",
            Some(2.5),
        )]),
        Node::new(12, "Herbs", "3", Some(3.)),
    ];
    let mut flow = Flow::new(Summary::new("Flows", vec![]), inputs, outputs)
        .unwrap()
        .align_leaves_to_edges();
    flow.set_expanded(&1, true);
    for expanded in [false, true, false] {
        for id in [2, 3, 10] {
            flow.set_expanded(&id, expanded);
        }
        let nodes = visible(&flow.incoming, &flow.outgoing, &flow.expanded);
        let graph = geometry::Geometry::new(&nodes, 48, flow.edge_leaves);
        let station = |id| &graph.stations[nodes.iter().position(|v| v.node.id == id).unwrap()];
        let (left, right) = if expanded { (-4, 2) } else { (-2, 1) };
        assert_eq!((graph.left, graph.right), (left, right));
        for id in if expanded {
            vec![4, 5, 6, 8]
        } else {
            vec![2, 6, 8]
        } {
            assert_eq!(station(id).stage, left);
        }
        for id in [7, 9, if expanded { 11 } else { 10 }, 12] {
            assert_eq!(station(id).stage, right);
        }
        let hub = graph.stations.last().unwrap().port;
        let bypass = station(7);
        assert_eq!(station(1).stage, -1);
        assert_eq!(bypass.parent, Some(0));
        assert!((bypass.attachment.top - station(1).port.top).abs() < 1e-9);
        let waypoint = bypass.via.iter().find(|(stage, _)| *stage == 0).unwrap().1;
        assert!(waypoint.port.top + waypoint.port.height <= hub.top);
        if !expanded {
            for id in [7, 8] {
                let link = station(id);
                let middle = link.via[0].1.port.middle();
                let progress = (middle - link.link_port.middle())
                    / (link.attachment.middle() - link.link_port.middle());
                assert!(
                    (0.25..0.75).contains(&progress),
                    "node {id}, midpoint {progress}"
                );
            }
        }
        assert!((hub.height / station(1).port.height - 10. / 12.).abs() < 1e-9);
        assert_eq!(station(8).via.len(), (-left - 1) as usize);
        assert_eq!(graph.stations.len(), nodes.len() + 1);
    }
    draw(&mut flow, 150, 48, Theme::new(true));
    let bypass = flow.hits.iter().find(|h| h.id == 7).unwrap().text;
    let herbs = flow.hits.iter().find(|h| h.id == 12).unwrap().text;
    assert_eq!(bypass.x, herbs.x);
    let creek = flow.hits.iter().find(|h| h.id == 8).unwrap().text;
    let first_bar = creek.right() + 1;
    let last_bar = herbs.x - 1;
    let hub_x = last_bar - (last_bar - first_bar) / 3;
    let bypass_center = |x| {
        let mut rows = (flow.ribbons.area.y..flow.ribbons.area.bottom())
            .filter(|&y| flow.ribbons.at(Position::new(x, y)) == Some(&7));
        let first = rows.next().expect("connected Bypass ribbon");
        (f64::from(first) + f64::from(rows.next_back().unwrap_or(first))) / 2.
    };
    let stage_width = last_bar - hub_x;
    let rise = bypass_center(hub_x - stage_width + 1) - bypass_center(last_bar - 1);
    let middle_rise =
        bypass_center(hub_x - stage_width / 4) - bypass_center(hub_x + stage_width / 4);
    assert!(
        middle_rise > rise / 4.,
        "Bypass flattened at the pool: {middle_rise} of {rise}"
    );
    let hit = (flow.ribbons.area.y..flow.ribbons.area.bottom())
        .map(|y| Position::new(hub_x, y))
        .find(|pos| flow.ribbons.at(*pos) == Some(&7))
        .unwrap();
    let click = Event::Mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: hit.x,
        row: hit.y,
        modifiers: KeyModifiers::NONE,
    });
    flow.event(click, Instant::now());
    draw(&mut flow, 40, 24, Theme::new(true));
    assert!(flow.hits.iter().any(|h| h.id == 7));
    assert_eq!(flow.copy_text().as_deref(), Some("Bypass\t3"));
    assert_eq!(
        flow.event(Event::Action(Action::Accept, 1), Instant::now()),
        Outcome::Message(7)
    );
}

#[test]
fn long_diversions_fit_above_the_pool_without_crossing_each_other() {
    let inputs = vec![Node::new(1, "Source", "100", Some(100.)).split_out(
        Some(65.),
        vec![
            Node::new(2, "First", "20", Some(20.)),
            Node::new(3, "Second", "15", Some(15.)),
        ],
    )];
    let outputs = vec![
        Node::new(4, "Uses", "65", Some(65.)).children(vec![Node::new(5, "Use", "65", Some(65.))]),
    ];
    let nodes = visible(&inputs, &outputs, &[4].into());
    for height in [14, 50] {
        let graph = geometry::Geometry::new(&nodes, height, true);
        let upper = &graph.stations[1];
        let lower = &graph.stations[2];
        assert_eq!(upper.via.len(), 2);
        for (&(stage, first), &(next_stage, second)) in upper.via.iter().zip(&lower.via) {
            assert_eq!(stage, next_stage);
            let fixed = if stage == 0 {
                graph.stations.last().unwrap()
            } else {
                &graph.stations[3]
            };
            for side in [-1., 1.] {
                let first_top = first.port.top + side * first.handle;
                let second_top = second.port.top + side * second.handle;
                assert!(first_top >= -1e-9);
                assert!(first_top + first.port.height <= second_top + 1e-9);
                assert!(second_top + second.port.height <= fixed.port.top + 1e-9);
            }
        }
    }
}

#[test]
#[ignore = "opt-in release measurement of geometry without rasterization"]
fn measure_expanded_geometry() {
    use std::hint::black_box;

    let inlet = Node::new(0, "Inlet", "9", Some(9.))
        .split_out(Some(8.), vec![Node::new(1, "Bypass", "1", Some(1.))]);
    let mut beds = vec![Node::new(2, "Bed", "0.008", Some(0.008))];
    for id in 3..=6 {
        beds = vec![Node::new(id, "Line", "0.008", Some(0.008)).children(beds)];
    }
    beds.extend((7_u16..1_006).map(|id| {
        if id.is_multiple_of(4) {
            Node::new(id, "Bed", "?", None)
        } else {
            Node::new(id, "Bed", "0.008", Some(0.008))
        }
    }));
    let inputs = [inlet];
    let nodes = visible(&inputs, &beds, &[3, 4, 5, 6].into());
    assert_eq!(nodes.len(), 1_006);
    for aligned in [false, true] {
        let build = || geometry::Geometry::new(black_box(nodes.as_slice()), 32, aligned);
        let start = Instant::now();
        let first = build();
        let first_ns = start.elapsed().as_nanos();
        let routes = first.stations.iter().map(|s| s.via.capacity());
        let route_buffers = routes.clone().filter(|&capacity| capacity > 0).count();
        let retained_bytes = first.stations.capacity() * size_of::<geometry::Station>()
            + routes.sum::<usize>() * size_of::<(i32, geometry::Knot)>();
        drop(first);
        for _ in 0..5 {
            black_box(build());
        }
        let warm_ns: Vec<_> = (0..21)
            .map(|_| {
                let start = Instant::now();
                let graph = black_box(build());
                let elapsed = start.elapsed().as_nanos();
                drop(graph);
                elapsed
            })
            .collect();
        println!(
            "aligned={aligned} first_ns={first_ns} warm_ns={warm_ns:?} \
             route_buffers={route_buffers} retained_bytes={retained_bytes}"
        );
    }
}
