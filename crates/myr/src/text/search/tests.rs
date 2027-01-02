use super::*;
use crate::{
    Widget,
    focus::{Focus, Kind, Target},
    interaction::{InputDispatcher, InputResult},
    keys::{Keymap, KeymapOptions},
    pane::{Footer, Pane, PaneHost},
    render::{Modifier, Rect, Span, Surface},
    text::{SemanticLine, TextSettings, TextView},
    theme::{Role, Theme},
    widget::{Outcome, View},
};
use std::time::Instant;

const ID: PaneId = PaneId("article");

fn draw(widget: &mut impl Widget, width: u16, height: u16) -> Surface {
    let mut surface = Surface::new(width, height);
    surface.draw(|frame| {
        let area = frame.area();
        widget.render(
            frame,
            View {
                area,
                outer: area,
                focused: true,
                bordered: false,
                theme: Theme::new(true),
            },
        );
    });
    surface
}

fn send(widget: &mut impl Widget, event: Event) {
    assert!(matches!(
        widget.event(event, Instant::now()),
        Outcome::Handled
    ));
}

fn find(widget: &mut impl Widget, needle: &str) {
    send(widget, Event::Action(FORWARD, 1));
    send(widget, Event::Paste(needle.to_owned()));
    send(widget, Event::Action(Action::Accept, 1));
}

#[test]
fn ordinary_views_share_search_with_input_help_and_counts_across_rebuilds() {
    let lines = [
        Line::raw("First match"),
        Line::raw("second MATCH"),
        Line::raw("last match"),
    ];
    let mut scroll = ScrollState::default();
    let mut host = PaneHost::<()>::default();
    let mut focus = Focus::new(vec![Target::new(ID, Kind::Display)], ID).unwrap();
    focus.set_area(ID, Rect::new(0, 0, 36, 6));
    let mut input = InputDispatcher::new(
        Keymap::application_with_options(
            vec![],
            KeymapOptions {
                counted_motions: true,
            },
        )
        .unwrap(),
    );

    let mut type_keys = |scroll: &mut ScrollState, text: &str| {
        for c in text.chars() {
            let mut view = TextView::new(&lines, scroll);
            let key = match c {
                '\n' => KeyCode::Enter,
                '\x1b' => KeyCode::Esc,
                _ => KeyCode::Char(c),
            };
            let outcome = input
                .event(
                    &mut host,
                    &mut focus,
                    &mut view,
                    Event::Key(key.into()),
                    Instant::now(),
                )
                .unwrap();
            assert_eq!(outcome, InputResult::Handled, "{key:?}");
        }
        let mut view = TextView::new(&lines, scroll);
        let context = input.active_for(focus.context(), &view).unwrap().context;
        (input.mode_label(context), draw(&mut view, 36, 6).text())
    };
    let (mode, draft) = type_keys(&mut scroll, "/match");
    assert!(mode.ends_with("SEARCH"));
    assert!(draft.contains("/match") && draft.contains("[1/3]"));
    let (mode, second) = type_keys(&mut scroll, "\nn");
    assert!(mode.ends_with("NORMAL"));
    assert!(second.contains("/match [2/3]"));
    assert!(type_keys(&mut scroll, "/absent").1.contains("No matches"));
    assert_eq!(type_keys(&mut scroll, "\x1b").1, second);
    assert!(type_keys(&mut scroll, "2n").1.contains("[1/3]"));
    assert!(type_keys(&mut scroll, "N").1.contains("[3/3]"));
    assert!(
        type_keys(&mut scroll, "\x1b?match\n")
            .1
            .contains("?match [3/3]")
    );
    assert!(type_keys(&mut scroll, "n").1.contains("[2/3]"));
    assert!(type_keys(&mut scroll, "N").1.contains("[3/3]"));
    assert!(type_keys(&mut scroll, "?\n").1.contains("[2/3]"));
    assert!(!type_keys(&mut scroll, "\x1b").1.contains("[2/3]"));
    assert!(scroll.search.is_none());
    let view = TextView::new(&lines, &mut scroll);
    let active = input.active_for(focus.context(), &view).unwrap();
    assert!(
        active
            .bindings()
            .any(|b| b.action == Action::Help && b.keys == [Key::code(KeyCode::F(1))])
    );
    focus.set_mode(Mode::Pane);
    assert!(
        !input
            .active_for(focus.context(), &view)
            .unwrap()
            .bindings()
            .any(|b| b.action == FORWARD)
    );
}

#[test]
fn searches_and_table_filters_share_the_pane_edge_in_every_style() {
    use crate::{
        button::{ActionButton, ActionPanel},
        picker::Item,
        table::{Column, TableModel},
        theme::InterfaceStyle,
    };
    let records = TableModel::new(
        vec![Column::text("Name", |s: &&str| (*s).into()).unsortable()],
        [(Item::new(1, "note", ""), "note")],
    )
    .unwrap();
    let lines = [Line::raw("note and note")];
    for style in InterfaceStyle::ALL {
        let theme = Theme::new(true).with_interface_style(style);
        let mut scroll = ScrollState::default();
        let mut text = TextView::new(&lines, &mut scroll);
        let mut table = ActionPanel::new(
            records.widget().with_controls_on_bottom_border(),
            vec![ActionButton::new("Add", Action::Custom("add"))],
        );
        let mut surface = Surface::new(68, 9);
        let mut render = |table: &mut _, text: &mut TextView<'_>| {
            surface.draw(|frame| {
                Pane::new("List").focused(true).with_widget(table).draw(
                    frame,
                    Rect::new(1, 1, 32, 7),
                    theme,
                );
                Pane::new("Preview")
                    .focused(true)
                    .summary("long-name-of-document.txt")
                    .with_widget(text)
                    .draw(frame, Rect::new(35, 1, 32, 7), theme);
            });
            surface.text()
        };
        let row = if matches!(style, InterfaceStyle::Desktop | InterfaceStyle::Tiles) {
            6
        } else {
            7
        };
        let idle = render(&mut table, &mut text);
        assert!(
            idle.lines().nth(row).unwrap().contains("/ Filter"),
            "{style:?}\n{idle}"
        );
        send(&mut table, Event::Action(Action::Filter, 1));
        send(&mut table, Event::Paste("note".into()));
        send(&mut text, Event::Action(FORWARD, 1));
        send(&mut text, Event::Paste("note".into()));
        let editing = render(&mut table, &mut text);
        let edge = editing.lines().nth(row).unwrap();
        assert!(
            edge.contains("/ note") && edge.contains("/note [1/2]"),
            "{style:?}\n{editing}"
        );
        assert!(!edge.contains("document"), "{style:?}\n{editing}");
        assert!(
            editing.lines().nth(row - 1).unwrap().contains("Add"),
            "{style:?}\n{editing}"
        );
        assert_eq!(text.scroll.text_area().unwrap().bottom(), row as u16);
        send(&mut text, Event::Action(Action::Accept, 1));
        send(&mut text, Event::Action(NEXT, 1));
        let accepted = render(&mut table, &mut text);
        assert!(
            accepted.lines().nth(row).unwrap().contains("/note [2/2]"),
            "{style:?}\n{accepted}"
        );
        send(&mut text, Event::Action(Action::Escape, 1));
        send(&mut table, Event::Action(Action::Escape, 1));
        assert_eq!(render(&mut table, &mut text), idle, "{style:?}");
    }
}

#[test]
fn search_preserves_footers_and_fits_wide_graphemes_on_small_panes() {
    use crate::theme::InterfaceStyle;
    let lines = [Line::raw("東京 and 東京")];
    let mut scroll = ScrollState::default();
    let mut view = TextView::new(&lines, &mut scroll);
    send(&mut view, Event::Action(BACKWARD, 1));
    send(&mut view, Event::Paste("東京".into()));
    for style in InterfaceStyle::ALL {
        let theme = Theme::new(true).with_interface_style(style);
        for width in 5..=25 {
            let mut surface = Surface::new(width, 6);
            surface.draw(|frame| {
                Pane::new("Text")
                    .focused(true)
                    .footer(Footer::new("End"))
                    .with_widget(&mut view)
                    .draw(frame, frame.area(), theme);
            });
            let text = surface.text();
            let edge = if matches!(style, InterfaceStyle::Desktop | InterfaceStyle::Tiles) {
                4
            } else {
                5
            };
            assert!(
                text.lines().nth(edge).unwrap().contains('?'),
                "{style:?}\n{text}"
            );
            if width >= 7 {
                assert!(
                    text.lines().nth(edge - 1).unwrap().contains("End"),
                    "{style:?}\n{text}"
                );
            }
            if width >= 15 {
                assert!(text.contains("?東京 [2/2]"), "{style:?}\n{text}");
            }
        }
    }
}

#[test]
fn semantic_search_marks_spans_without_restyling_the_source_or_matching_notices() {
    let lines = [
        SemanticLine::spans([
            (Span::raw("x Ét"), Role::Positive),
            (Span::raw("é.*"), Role::Muted),
        ]),
        SemanticLine::new("été.*", Role::Text),
        SemanticLine::new("été.*", Role::Text).without_search(),
    ];
    let mut scroll = ScrollState::default();
    let mut view = TextView::semantic(&lines, &mut scroll);
    let original = draw(&mut view, 24, 5);
    find(&mut view, "été.*");
    let result = draw(&mut view, 24, 5);
    assert!(result.text().contains("/été.* [1/2]"));
    for x in 0..5 {
        assert!(
            result.buffer()[(x + 2, 0)]
                .modifier
                .contains(Modifier::REVERSED)
        );
        assert!(
            result.buffer()[(x, 1)]
                .modifier
                .contains(Modifier::UNDERLINED)
        );
        assert_eq!(result.buffer()[(x, 2)], original.buffer()[(x, 2)]);
    }
    assert_eq!(result.buffer()[(0, 0)], original.buffer()[(0, 0)]);
    assert_eq!(view.copy_text().unwrap(), "x Été.*\nété.*\nété.*");
    assert_eq!(view.copy_regions().unwrap(), [Rect::new(0, 0, 24, 4)]);
    find(&mut view, "Été");
    assert!(draw(&mut view, 24, 5).text().contains("[1/1]"));
    send(&mut view, Event::Action(Action::Escape, 1));
    assert_eq!(draw(&mut view, 24, 5).buffer(), original.buffer());
    let notice = TextView::semantic(&lines[2..], &mut scroll);
    assert!(
        !notice
            .bindings(ID)
            .iter()
            .any(|b| b.action == FORWARD || b.action == BACKWARD)
    );
}

#[test]
fn searching_starts_inside_a_wrapped_line_and_can_reveal_clipped_text() {
    let lines = [Line::raw(format!(
        "first entry {}last entry {}",
        "例 ".repeat(240),
        "tail ".repeat(160)
    ))];
    let mut scroll = ScrollState::default();
    let mut view = TextView::new(&lines, &mut scroll);
    draw(&mut view, 40, 10);
    send(&mut view, Event::Action(Action::Down, 10));
    let before = draw(&mut view, 40, 10);
    assert!(!before.text().contains("first entry"));
    send(&mut view, Event::Action(FORWARD, 1));
    send(&mut view, Event::Paste("entry".to_owned()));
    let live = draw(&mut view, 40, 10).text();
    assert!(live.contains("[2/2]"), "{live}");
    assert!(live.lines().nth(4).unwrap().contains("entry"), "{live}");
    send(&mut view, Event::Action(Action::Escape, 1));
    assert_eq!(draw(&mut view, 40, 10).buffer(), before.buffer());
    find(&mut view, "last");
    for width in [50, 25, 75] {
        let page = draw(&mut view, width, 10).text();
        assert!(page.lines().nth(4).unwrap().contains("last"), "{page}");
    }
    view.configure(&TextSettings { wrap: false });
    assert!(draw(&mut view, 40, 10).text().starts_with("last entry"));
    send(&mut view, Event::Action(Action::Escape, 1));
    assert!(draw(&mut view, 40, 10).text().starts_with("first entry"));
}

#[test]
fn search_maps_expanded_and_repeated_hits_to_whole_glyphs_in_order() {
    let source = "Kİa 👩‍👩‍👧‍👦 Kİab";
    let matched = |query| {
        let mut values = Vec::new();
        matches(source, query, false, |range| values.push(&source[range]));
        values
    };
    assert_eq!(matched("ki"), ["Kİ", "Kİ"]);
    assert_eq!(matched("\u{307}a"), ["İa", "İa"]);
    assert_eq!(matched("👩"), ["👩‍👩‍👧‍👦"]);
    assert_eq!(matched("ab"), ["ab"]);
    assert_eq!(matched("👦 k"), ["👩‍👩‍👧‍👦 K"]);
}

#[test]
fn matches_are_document_local_and_keep_display_graphemes_intact() {
    let lines = [Line::raw("Kk k"), Line::raw("👩‍🔬e\u{301}")];
    let mut first = ScrollState::default();
    let mut second = ScrollState::default();
    let mut a = TextView::new(&lines, &mut first);
    let mut b = TextView::new(&lines, &mut second);
    find(&mut a, "k");
    send(&mut a, Event::Action(NEXT, 1));
    let result = draw(&mut a, 24, 5);
    assert!(result.text().contains("/k [2/3]"));
    assert!(
        result.buffer()[(0, 0)]
            .modifier
            .contains(Modifier::UNDERLINED)
    );
    assert!(
        result.buffer()[(1, 0)]
            .modifier
            .contains(Modifier::REVERSED)
    );
    assert!(b.scroll.search.is_none());
    for query in ["👩", "e"] {
        find(&mut b, query);
        let page = draw(&mut b, 24, 5).text();
        assert!(
            page.contains("👩‍🔬e\u{301}") && page.contains("[1/1]"),
            "{page}"
        );
    }
    assert_eq!(draw(&mut a, 24, 5).buffer(), result.buffer());
}

#[test]
fn replacement_text_and_tiny_surfaces_never_reuse_stale_byte_offsets() {
    let mut scroll = ScrollState::default();
    find(
        &mut TextView::new(&[Line::raw("xK and k")], &mut scroll),
        "k",
    );
    let lines = [Line::raw("例k")];
    let mut view = TextView::new(&lines, &mut scroll);
    let mut surface = Surface::new(26, 6);
    surface.draw(|frame| {
        Pane::new("Notes")
            .title_right("Ready")
            .footer(Footer::new("Footer"))
            .with_widget(&mut view)
            .draw(frame, frame.area(), Theme::new(false));
    });
    let text = surface.text();
    for expected in ["Notes", "Ready", "Footer", "例k", "/k [1/1]"] {
        assert!(text.contains(expected), "{text}");
    }
    let content = view.scroll.text_area().unwrap();
    let hit = &surface.buffer()[(content.x + 2, content.y)];
    assert_eq!(hit.symbol(), "k");
    assert!(hit.modifier.contains(Modifier::REVERSED));
    send(&mut view, Event::Action(BACKWARD, 1));
    send(&mut view, Event::Paste("例".to_owned()));
    for width in 0..5 {
        for height in 0..3 {
            draw(&mut view, width, height);
        }
    }
}
