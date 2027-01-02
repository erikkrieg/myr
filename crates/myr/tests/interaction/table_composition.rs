use myr::{
    Widget,
    crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind},
    focus::{Mode, PaneId},
    keys::Action,
    pane::Pane,
    picker::{Item, Picker},
    ratatui::{
        Terminal,
        backend::TestBackend,
        layout::{Position, Rect},
    },
    table::{Column, Direction, Sort, Table, TableOptions, TableSession, TableWidget},
    theme::Theme,
    widget::{Event, Outcome, View},
};
use std::time::Instant;
const PANE: PaneId = PaneId("devices");
fn data(extra: bool) -> (Table<u8>, Vec<Item<u8>>) {
    readings(extra, [2, 100, 10])
}
fn readings(extra: bool, [a, b, c]: [u32; 3]) -> (Table<u8>, Vec<Item<u8>>) {
    let mut records = vec![(1, ("Alpha", a)), (2, ("Alpine", b)), (3, ("Beta", c))];
    if extra {
        records.push((4, ("Bravo", 20)));
    }
    let items = records
        .iter()
        .map(|(id, (name, _))| Item::new(*id, *name, ""))
        .collect();
    let table = Table::new(
        vec![
            Column::text("Name", |r: &(&str, u32)| r.0.to_owned().into()).unsortable(),
            Column::value("Amount", |r: &(&str, u32)| format!("${}", r.1).into())
                .sort_by(|r| r.1)
                .default_sort(Direction::Ascending),
        ],
        records,
        None,
    )
    .unwrap();
    (table, items)
}
pub(super) fn widget() -> TableWidget<u8> {
    let (table, items) = data(false);
    TableWidget::from_items(table, items).unwrap()
}
#[test]
fn from_items_validates_ids_and_selects_in_default_sort_order() {
    let mut w = widget();
    assert_eq!(w.rows().ids(), &[1, 3, 2]);
    assert_eq!(w.rows().current(), Some(&1));
    assert!(w.rows_mut().select(&3));
    assert_eq!(w.session.picker.current().unwrap().id, 3);

    let (table, mut items) = data(false);
    items.remove(0);
    let subset = TableWidget::from_items(table, items).unwrap();
    assert_eq!(subset.rows().current(), Some(&3));
    for invalid in [1, 4] {
        let (table, mut items) = data(false);
        items.push(Item::new(invalid, "Invalid", ""));
        assert!(TableWidget::from_items(table, items).is_err());
    }
}
#[test]
fn a_new_search_index_reuses_the_cells_and_refreshes_both_queries_atomically() {
    let (table, items) = data(true);
    let mut w = TableWidget::from_items(table, items).unwrap();
    w.rows_mut().select(&3);
    w.rows_mut().mark(4);
    w.session.begin_filter();
    w.event(Event::Paste("Al".into()), Instant::now());
    w.rows_mut().select(&2);
    for invalid in [1, 5] {
        let mut items = data(false).1;
        items.push(Item::new(invalid, "Other", ""));
        assert!(w.replace_search_items(items).is_err());
        assert_eq!(w.rows().current(), Some(&2));
        assert_eq!(w.rows().action_targets(), [4]);
    }
    w.replace_search_items(data(false).1).unwrap();
    assert_eq!(w.rows().ids(), &[1, 2]);
    assert_eq!(w.rows().current(), Some(&2));
    assert!(w.rows().marked().is_empty());
    w.session.cancel_filter();
    assert_eq!(w.rows().ids(), &[1, 3, 2]);
    assert_eq!(w.rows().current(), Some(&3));
    assert!(w.rows().marked().is_empty());
    w.replace_search_items(data(true).1).unwrap();
    assert_eq!(w.rows().ids(), &[1, 3, 4, 2]);
}
#[test]
fn live_updates_resort_the_filter_and_its_cancel_snapshot_without_reindexing() {
    let mut w = widget();
    let index = w.session.picker.items().as_ptr();
    w.rows_mut().select(&3);
    w.session.begin_filter();
    w.event(Event::Paste("Al".into()), Instant::now());
    w.refresh(readings(false, [3, 1, 2]).0, None).unwrap();
    assert_eq!(w.session.picker.items().as_ptr(), index);
    assert_eq!(w.rows().ids(), &[2, 1]);
    w.session.cancel_filter();
    assert_eq!(w.rows().ids(), &[2, 3, 1]);
    assert_eq!(w.rows().current(), Some(&3));
}
#[test]
fn a_host_sort_during_filtering_survives_a_live_refresh_and_escape() {
    let mut w = widget();
    w.rows_mut().select(&3);
    w.session.begin_filter();
    w.event(Event::Paste("Al".into()), Instant::now());
    w.session
        .set_sort(Sort {
            column: 1,
            direction: Direction::Descending,
        })
        .unwrap();
    w.refresh(readings(false, [4, 200, 20]).0, None).unwrap();
    assert_eq!(w.rows().ids(), &[2, 1]);
    w.session.cancel_filter();
    assert_eq!(w.rows().ids(), &[2, 3, 1]);
    assert_eq!(w.rows().current(), Some(&3));
}
#[test]
fn enabling_sort_reorders_the_saved_query_as_well_as_the_draft() {
    let mut w = widget();
    w.session.begin_filter();
    w.event(Event::Paste("Al".into()), Instant::now());
    let (table, _) = readings(false, [3, 1, 2]);
    w.refresh(table.without_sorting(), None).unwrap();
    assert_eq!(w.rows().ids(), &[1, 2]);
    w.session.set_sorting_enabled(true).unwrap();
    assert_eq!(w.rows().ids(), &[2, 1]);
    w.session.cancel_filter();
    assert_eq!(w.rows().ids(), &[2, 3, 1]);
}
#[test]
fn live_ranges_follow_both_ids_until_an_endpoint_disappears_or_the_user_sorts() {
    for removed in [1, 3] {
        let mut w = widget();
        w.rows_mut().begin_visual();
        w.rows_mut().select(&3);
        w.refresh(readings(false, [3, 2, 1]).0, None).unwrap();
        assert_eq!(w.rows().current(), Some(&3));
        assert_eq!(w.rows().action_targets(), [1, 2, 3]);
        let (table, items) = data(true);
        w.refresh(table, Some(items)).unwrap();
        assert_eq!(w.rows().action_targets(), [1, 3]);
        w.rows_mut().mark(4);
        assert!(w.refresh(data(false).0, None).is_err());
        assert_eq!(w.rows().action_targets(), [1, 3, 4]);
        let (table, mut items) = data(true);
        items.retain(|item| item.id != removed);
        w.refresh(table, Some(items)).unwrap();
        assert!(!w.rows().is_visual());
        assert_eq!(w.rows().action_targets(), [4]);
        w.rows_mut().begin_visual();
        w.session.set_sort(w.session.sort.unwrap()).unwrap();
        assert!(!w.rows().is_visual());
    }
}
#[test]
fn local_refresh_cannot_replace_an_application_projection() {
    let mut w = widget();
    w.session.filtering = myr::table::Filtering::Application;
    let (table, items) = data(true);
    assert!(w.refresh(table, None).is_err());
    assert!(w.replace_search_items(items).is_err());
    assert_eq!(w.rows().ids(), &[1, 3, 2]);
}
fn key(widget: &mut TableWidget<u8>, code: KeyCode) -> Outcome<u8> {
    widget.event(
        Event::Key(KeyEvent::new(code, KeyModifiers::NONE)),
        Instant::now(),
    )
}
fn render(widget: &mut TableWidget<u8>, area: Rect) -> Terminal<TestBackend> {
    let mut terminal = Terminal::new(TestBackend::new(90, 24)).unwrap();
    terminal
        .draw(|f| {
            Pane::new("devices")
                .focused(true)
                .with_widget(widget)
                .draw(f, area, Theme::new(false))
        })
        .unwrap();
    terminal
}
fn text(terminal: &Terminal<TestBackend>) -> String {
    terminal
        .backend()
        .buffer()
        .content()
        .iter()
        .map(|c| c.symbol())
        .collect()
}
#[test]
fn raw_input_drives_filter_and_numeric_sort_without_host_actions() {
    let mut w = widget();
    assert_eq!(key(&mut w, KeyCode::Char('s')), Outcome::Handled);
    assert!(w.sort_is_open());
    key(&mut w, KeyCode::Char('j'));
    key(&mut w, KeyCode::Enter);
    assert_eq!(w.session.picker.rows.ids(), &[2, 3, 1]);
    key(&mut w, KeyCode::Char('/'));
    w.event(Event::Paste("Al".into()), Instant::now());
    assert_eq!(w.session.picker.rows.ids(), &[2, 1]);
    key(&mut w, KeyCode::Char('s'));
    assert!(!w.sort_is_open());
    assert_eq!(w.session.picker.query.value(), "Als");
    key(&mut w, KeyCode::Backspace);
    key(&mut w, KeyCode::Enter);
    assert_eq!(w.context(PANE).unwrap().mode, Mode::Normal);
    assert_eq!(w.session.picker.query.value(), "Al");
    assert_eq!(key(&mut w, KeyCode::Enter), Outcome::Ignored);
    w.configure(&TableOptions {
        activate: true,
        ..w.options()
    });
    assert_eq!(key(&mut w, KeyCode::Enter), Outcome::Message(1));
}
#[test]
fn default_selection_copies_rows_without_activation_and_can_be_disabled() {
    let mut w = widget();
    for action in [Action::Toggle, Action::Visual] {
        assert!(w.bindings(PANE).iter().any(|b| b.action == action));
    }
    assert!(
        !w.bindings(PANE)
            .iter()
            .any(|b| b.action == Action::Accept && b.modes.contains(&Mode::Normal))
    );
    key(&mut w, KeyCode::Char(' '));
    key(&mut w, KeyCode::Char('j'));
    key(&mut w, KeyCode::Char(' '));
    assert_eq!(w.copy_text().as_deref(), Some("Alpha\t$2\nBeta\t$10"));
    assert_eq!(key(&mut w, KeyCode::Enter), Outcome::Ignored);
    key(&mut w, KeyCode::Esc);
    key(&mut w, KeyCode::Char('g'));
    key(&mut w, KeyCode::Char('g'));
    key(&mut w, KeyCode::Char('V'));
    key(&mut w, KeyCode::Char('j'));
    assert_eq!(w.context(PANE).unwrap().mode, Mode::Visual);
    assert_eq!(w.copy_text().as_deref(), Some("Alpha\t$2\nBeta\t$10"));
    w.configure(&TableOptions {
        multi_select: false,
        ..w.options()
    });
    assert_eq!(w.context(PANE).unwrap().mode, Mode::Normal);
    assert!(w.session.picker.rows.marked().is_empty());
    assert_eq!(w.copy_text().as_deref(), Some("Beta\t$10"));
    for action in [Action::Toggle, Action::Visual] {
        assert!(!w.bindings(PANE).iter().any(|b| b.action == action));
        assert_eq!(
            w.event(Event::Action(action, 1), Instant::now()),
            Outcome::Ignored
        );
    }
    w.configure(&TableOptions {
        activate: true,
        ..Default::default()
    });
    key(&mut w, KeyCode::Char(' '));
    key(&mut w, KeyCode::Char('k'));
    assert_eq!(key(&mut w, KeyCode::Enter), Outcome::Message(1));
    assert_eq!(w.copy_text().as_deref(), Some("Beta\t$10"));
}

#[test]
fn disabling_selection_during_filter_keeps_cancelled_focus_for_both_yanks() {
    use myr::{
        focus::{Focus, Kind, Target},
        input::TextInput,
        interaction::{InputDispatcher, InputResult},
        keys::Keymap,
        pane::PaneHost,
    };

    for visual in [false, true] {
        let (table, items) = data(true);
        let session = TableSession::new(table, Picker::new(items).unwrap()).unwrap();
        let mut w = TableWidget::new(session);
        key(&mut w, KeyCode::Char('/'));
        w.event(Event::Paste("Al".into()), Instant::now());
        key(&mut w, KeyCode::Enter);
        if visual {
            key(&mut w, KeyCode::Char('V'));
        }
        key(&mut w, KeyCode::Char(' '));
        assert!(w.session.picker.rows.select(&2));
        w.session.picker.rows.viewport(1);
        assert_eq!(w.session.picker.rows.action_targets(), [1]);
        assert_eq!(w.session.picker.rows.scroll_metrics().offset, 1);
        w.session.begin_filter();
        w.event(Event::Paste("pha".into()), Instant::now());
        assert_eq!(w.session.picker.rows.ids(), &[1]);
        w.configure(&TableOptions {
            multi_select: false,
            ..w.options()
        });
        assert!(w.session.picker.rows.marked().is_empty());
        key(&mut w, KeyCode::Esc);
        assert_eq!(w.session.mode(), Mode::Normal);
        assert_eq!(w.session.picker.query.value(), "Al");
        assert_eq!(w.session.picker.rows.ids(), &[1, 2]);
        assert_eq!(w.session.picker.rows.current(), Some(&2));
        assert_eq!(w.session.picker.rows.scroll_metrics().offset, 1);
        assert!(w.session.picker.rows.marked().is_empty());
        assert_eq!(w.session.picker.rows.action_targets(), [2]);

        let mut focus = Focus::new(vec![Target::new(PANE, Kind::Rows)], PANE).unwrap();
        let mut host = PaneHost::<()>::default();
        let mut input = InputDispatcher::new(Keymap::new(vec![]).unwrap());
        let commands = input
            .active_for(focus.context(), &w)
            .unwrap()
            .actions(&Default::default())
            .commands()
            .unwrap();
        let choice = commands.complete(&TextInput::new("yank"));
        let action = commands.entries()[choice.current().unwrap().id].action;
        assert_eq!(action, Action::Yank);
        let y = KeyEvent::new(KeyCode::Char('y'), KeyModifiers::NONE);
        for event in [Event::Key(y), Event::Action(action, 1)] {
            assert_eq!(
                input
                    .event(&mut host, &mut focus, &mut w, event, Instant::now())
                    .unwrap(),
                InputResult::Handled
            );
            assert_eq!(
                input.clipboard().take_copy().as_deref(),
                Some("Alpine\t$100")
            );
            assert!(input.clipboard().take_copy().is_none());
        }
    }
}

#[test]
fn disabling_filtering_keeps_the_selected_id_before_and_after_a_search() {
    let mut w = widget();
    let original = w.options();
    let disabled = TableOptions {
        filtering: false,
        ..original
    };
    w.rows_mut().select(&3);
    w.configure(&disabled);
    assert_eq!(w.rows().current(), Some(&3));

    w.configure(&original);
    w.session.begin_filter();
    w.event(Event::Paste("Al".into()), Instant::now());
    w.rows_mut().select(&2);
    w.session.accept_filter();
    w.session.begin_filter();
    w.event(Event::Paste("ph".into()), Instant::now());
    assert_eq!(w.rows().current(), Some(&1));
    w.configure(&disabled);
    assert!(w.session.filter.is_none());
    assert!(w.session.picker.query.value().is_empty());
    assert_eq!(w.rows().ids(), &[1, 3, 2]);
    assert_eq!(w.rows().current(), Some(&2));
}

#[test]
fn disabled_controls_and_actions_agree_with_help_and_rendering() {
    let mut w = widget();
    w.configure(&TableOptions {
        filtering: false,
        sorting: false,
        multi_select: false,
        ..w.options()
    });
    let bindings = w.bindings(PANE);
    assert!(!bindings.iter().any(|b| matches!(
        b.action,
        Action::Filter | Action::Sort | Action::Toggle | Action::Visual | Action::Accept
    )));
    for action in [
        Action::Filter,
        Action::Sort,
        Action::Toggle,
        Action::Visual,
        Action::Accept,
    ] {
        assert_eq!(
            w.event(Event::Action(action, 1), Instant::now()),
            Outcome::Ignored
        );
    }
    assert_eq!(key(&mut w, KeyCode::Char('/')), Outcome::Ignored);
    assert_eq!(key(&mut w, KeyCode::Char('s')), Outcome::Ignored);
    let rendered = text(&render(&mut w, Rect::new(0, 0, 80, 20)));
    assert!(!rendered.contains("Filter:"));
    assert!(!rendered.contains("Sort:"));
    let table = Table::new(
        vec![Column::text("Name", |s: &String| s.clone().into()).unsortable()],
        vec![(1, "Alpha".into())],
        None,
    )
    .unwrap();
    let mut w = TableWidget::new(
        TableSession::new(table, Picker::new(vec![Item::new(1, "Alpha", "")]).unwrap()).unwrap(),
    );
    assert!(!w.bindings(PANE).iter().any(|b| b.action == Action::Sort));
    assert!(!text(&render(&mut w, Rect::new(0, 0, 80, 20))).contains("Sort:"));
}
#[test]
fn refresh_keeps_sort_picker_and_filter_draft_but_cancel_uses_current_records() {
    let mut w = widget();
    w.session.picker.rows.select(&3);
    w.session.picker.rows.mark(1);
    key(&mut w, KeyCode::Char('/'));
    w.event(Event::Paste("Al".into()), Instant::now());
    let (table, items) = data(true);
    w.replace_items(table, items).unwrap();
    assert_eq!(w.session.picker.rows.ids(), &[1, 2]);
    assert_eq!(w.context(PANE).unwrap().mode, Mode::Filter);
    key(&mut w, KeyCode::Esc);
    assert_eq!(w.session.picker.rows.ids(), &[1, 3, 4, 2]);
    assert_eq!(w.session.picker.rows.current(), Some(&3));
    assert!(w.session.picker.rows.marked().contains(&1));
    key(&mut w, KeyCode::Char('s'));
    key(&mut w, KeyCode::Char('j'));
    let (table, items) = data(true);
    w.replace_items(table, items).unwrap();
    assert!(w.sort_is_open());
    key(&mut w, KeyCode::Enter);
    assert_eq!(w.session.picker.rows.ids(), &[2, 4, 3, 1]);
    key(&mut w, KeyCode::Char('s'));
    key(&mut w, KeyCode::Char('k'));
    key(&mut w, KeyCode::Esc);
    assert_eq!(w.session.picker.rows.ids(), &[2, 4, 3, 1]);
}
#[test]
fn filter_draft_does_not_offer_inactive_sort() {
    let mut w = widget();
    let now = Instant::now();
    let area = Rect::new(2, 2, 37, 8);
    let click = |terminal: &Terminal<TestBackend>, symbol: &str| {
        let column = (area.x..area.right())
            .find(|&x| terminal.backend().buffer()[(x, 3)].symbol() == symbol)
            .unwrap();
        Event::Mouse(MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column,
            row: 3,
            modifiers: KeyModifiers::NONE,
        })
    };

    key(&mut w, KeyCode::Char('/'));
    key(&mut w, KeyCode::Char('s'));
    assert_eq!(w.session.picker.query.value(), "s");
    assert!(!w.sort_is_open());
    let draft = render(&mut w, area);
    assert!(!text(&draft).contains("s Sort"));
    assert!(text(&draft).contains("Amount ↑"));
    assert!(!w.options().hints(&w.session).iter().any(|(k, _)| *k == "s"));
    assert_eq!(w.event(click(&draft, "↑"), now), Outcome::Ignored);
    assert_eq!(
        w.event(Event::Action(Action::Sort, 1), now),
        Outcome::Ignored
    );
    assert_eq!(w.session.mode(), Mode::Filter);

    key(&mut w, KeyCode::Esc);
    assert_eq!(w.session.picker.query.value(), "");
    assert!(text(&render(&mut w, area)).contains("s Sort: Amount ↑"));
    key(&mut w, KeyCode::Char('s'));
    assert!(w.sort_is_open());
    key(&mut w, KeyCode::Esc);

    key(&mut w, KeyCode::Char('/'));
    w.event(Event::Paste("se\u{301}界".into()), now);
    let narrow = render(&mut w, Rect::new(2, 2, 17, 8));
    assert!(text(&narrow).contains("/ Filter: se\u{301}…"));
    let wide = render(&mut w, area);
    assert!(text(&wide).contains("/ Filter: se\u{301}界"));
    assert!(!text(&wide).contains("s Sort"));
    key(&mut w, KeyCode::Enter);
    assert_eq!(w.session.picker.query.value(), "se\u{301}界");
    let accepted = render(&mut w, area);
    assert_eq!(w.event(click(&accepted, "·"), now), Outcome::Ignored);
    assert_eq!(w.event(click(&accepted, "↑"), now), Outcome::Handled);
    assert!(w.sort_is_open());
}

#[test]
fn compact_controls_keep_complete_labels_and_matching_clicks() {
    let mut w = widget();
    let row = |w: &mut TableWidget<u8>, width: u16| {
        let area = Rect::new(2, 2, width + 4, 8);
        let t = render(w, area);
        (4..4 + width)
            .map(|x| t.backend().buffer()[(x, 3)].symbol())
            .collect::<String>()
            .trim_end()
            .to_owned()
    };
    for width in 1..=40 {
        let expected = match width {
            1..=7 => "/",
            8..=10 => "/ Filter",
            11..=19 => "/ Filter: —",
            20..=29 => "/ Filter: — · s Sort",
            _ => "/ Filter: — · s Sort: Amount ↑",
        };
        assert_eq!(row(&mut w, width), expected, "width {width}");
    }
    let click = |column| {
        Event::Mouse(MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column,
            row: 3,
            modifiers: KeyModifiers::NONE,
        })
    };
    row(&mut w, 19);
    w.event(click(22), Instant::now());
    assert!(!w.sort_is_open());
    row(&mut w, 20);
    w.event(click(23), Instant::now());
    assert!(w.sort_is_open());
    key(&mut w, KeyCode::Esc);
    key(&mut w, KeyCode::Char('/'));
    w.event(Event::Paste("東京文書".into()), Instant::now());
    key(&mut w, KeyCode::Enter);
    assert_eq!(row(&mut w, 15).replace(' ', ""), "/Filter:東京…");
    assert_eq!(w.session.picker.query.value(), "東京文書");
}

#[test]
fn bottom_border_controls_keep_header_space_and_follow_their_labels() {
    let mut w = widget().with_controls_on_bottom_border();
    let area = Rect::new(5, 3, 42, 8);
    let bottom = area.bottom() - 1;
    let line = |t: &Terminal<TestBackend>, y| {
        (area.x..area.right())
            .map(|x| t.backend().buffer()[(x, y)].symbol())
            .collect::<String>()
    };
    let click = |column, row| {
        Event::Mouse(MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column,
            row,
            modifiers: KeyModifiers::NONE,
        })
    };
    let now = Instant::now();
    let t = render(&mut w, area);
    assert!(line(&t, area.y + 1).contains("Name"));
    let footer = line(&t, bottom);
    assert!(
        footer.starts_with("└ / Filter: — · s Sort: Amount ↑ ─"),
        "{footer}"
    );
    assert!(footer.ends_with('┘'));
    let x = area.x + 2;
    assert_eq!(w.event(click(x, area.y + 1), now), Outcome::Ignored);
    assert_eq!(w.event(click(x, bottom), now), Outcome::Handled);
    assert_eq!(w.session.mode(), Mode::Filter);
    w.event(Event::Paste("Al".into()), now);
    let editing = line(&render(&mut w, area), bottom);
    assert!(
        editing.starts_with("└ / Al") && editing.ends_with('┘'),
        "{editing}"
    );
    assert!(!editing.contains("Sort"));
    key(&mut w, KeyCode::Enter);
    let footer = line(&render(&mut w, area), bottom);
    assert!(footer.contains("/ Filter: Al · s Sort: Amount ↑"));
    let sort = footer.chars().position(|c| c == 'S').unwrap();
    w.event(click(area.x + sort as u16, bottom), now);
    assert!(w.sort_is_open());
    key(&mut w, KeyCode::Esc);
    w.configure(&TableOptions {
        filtering: false,
        sorting: false,
        ..w.options()
    });
    let disabled = line(&render(&mut w, area), bottom);
    assert!(!disabled.contains("Filter") && !disabled.contains("Sort"));
    assert_eq!(w.event(click(x, bottom), now), Outcome::Ignored);
}

#[test]
fn tiles_keep_the_controls_and_editor_inside_the_pane() {
    use myr::{
        render::Surface,
        theme::{Background, BuiltinTheme, InterfaceStyle},
    };

    let area = Rect::new(2, 1, 42, 10);
    let gutter = area.bottom() - 1;
    let controls = gutter - 1;
    let click = |column, row| {
        Event::Mouse(MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column,
            row,
            modifiers: KeyModifiers::NONE,
        })
    };
    for background in [Background::Default, Background::Gradient] {
        let mut table = widget();
        let theme = Theme::builtin(BuiltinTheme::Lavender, true)
            .with_interface_style(InterfaceStyle::Tiles)
            .with_background(background);
        let mut surface = Surface::new(48, 12);
        let mut draw = |table: &mut TableWidget<u8>| {
            let cells = surface.draw(|frame| {
                Pane::new("Disks")
                    .focused(true)
                    .with_widget(table)
                    .draw(frame, area, theme);
            });
            let pane = cells[(area.x + 1, controls - 1)].bg;
            for x in area.x + 1..area.right() - 1 {
                assert_eq!(cells[(x, controls)].bg, pane);
                assert_ne!(cells[(x, gutter)].bg, pane);
                assert_eq!(cells[(x, gutter)].symbol(), " ");
            }
            (area.x..area.right())
                .map(|x| cells[(x, controls)].symbol())
                .collect::<String>()
        };
        let idle = draw(&mut table);
        assert!(
            idle.contains("/ Filter") && idle.contains("s Amount ↑"),
            "{idle}"
        );
        let x = area.x + 2;
        let now = Instant::now();
        assert_eq!(table.event(click(x, gutter), now), Outcome::Ignored);
        assert_eq!(table.event(click(x, controls), now), Outcome::Handled);
        table.event(Event::Paste("Al".into()), now);
        let editor = draw(&mut table);
        assert!(
            editor.contains("/ Al") && !editor.contains("Amount"),
            "{editor}"
        );
        key(&mut table, KeyCode::Enter);
        let applied = draw(&mut table);
        let sort = area.x + applied.find("s Amount").unwrap() as u16;
        table.event(click(sort, controls), now);
        assert!(table.sort_is_open());
    }
}

#[test]
fn bottom_controls_fit_narrow_panes_and_reserve_a_row_without_borders() {
    let mut w = widget().with_controls_on_bottom_border();
    for size in 0..=6 {
        render(&mut w, Rect::new(5, 2, size, size));
    }
    let area = Rect::new(2, 2, 22, 7);
    assert!(text(&render(&mut w, area)).contains("└ / Filter · s Sort ─┘"));
    let mut terminal = Terminal::new(TestBackend::new(30, 12)).unwrap();
    for editing in [false, true] {
        if editing {
            key(&mut w, KeyCode::Char('/'));
            w.event(Event::Paste("Al".into()), Instant::now());
        }
        terminal
            .draw(|frame| {
                let mut pane = Pane::new("").focused(true).with_widget(&mut w);
                pane.bordered = false;
                pane.draw(frame, area, Theme::new(false));
            })
            .unwrap();
        let row = |y| {
            (area.x..area.right())
                .map(|x| terminal.backend().buffer()[(x, y)].symbol())
                .collect::<String>()
        };
        assert!(row(area.y).contains("Name"));
        let footer = row(area.bottom() - 1);
        assert!(
            footer.contains(if editing {
                "/ Al"
            } else {
                "/ Filter: — · s Sort"
            }),
            "{footer}"
        );
        assert!(!row(area.bottom() - 2).contains("Filter"));
    }
}

#[test]
fn controls_are_clickable_and_filter_keeps_floating_border_corners() {
    let mut w = widget();
    let area = Rect::new(5, 3, 70, 16);
    let terminal = render(&mut w, area);
    let mouse = |kind, column, row| {
        Event::Mouse(MouseEvent {
            kind,
            column,
            row,
            modifiers: KeyModifiers::NONE,
        })
    };
    assert_eq!(
        w.event(
            mouse(MouseEventKind::Down(MouseButton::Left), 8, 4),
            Instant::now()
        ),
        Outcome::Handled
    );
    assert_eq!(w.context(PANE).unwrap().mode, Mode::Filter);
    let filtered = render(&mut w, area);
    for x in [area.x, area.right() - 1] {
        assert_eq!(
            filtered.backend().buffer()[(x, area.bottom() - 1)],
            terminal.backend().buffer()[(x, area.bottom() - 1)]
        );
    }
    key(&mut w, KeyCode::Esc);
    render(&mut w, area);
    assert_eq!(
        w.event(mouse(MouseEventKind::ScrollDown, 10, 8), Instant::now()),
        Outcome::Handled
    );
    // Locate the rendered sort control instead of coupling this to the filter label's width.
    let row: String = (area.x..area.right())
        .map(|x| terminal.backend().buffer()[(x, 4)].symbol())
        .collect();
    let offset = row
        .chars()
        .collect::<Vec<_>>()
        .windows(4)
        .position(|chars| chars == ['S', 'o', 'r', 't'])
        .unwrap();
    w.event(
        mouse(
            MouseEventKind::Down(MouseButton::Left),
            area.x + offset as u16,
            4,
        ),
        Instant::now(),
    );
    assert!(w.sort_is_open());
    for size in [0, 1, 2, 3, 5] {
        render(&mut w, Rect::new(0, 0, size, size));
    }
}

#[test]
fn sort_after_application_filter_cancel_waits_for_fresh_ranks() {
    use myr::table::{Filtering, Sort};

    let (table, items) = data(true);
    let mut session = TableSession::new(table, Picker::new(items.clone()).unwrap()).unwrap();
    session.filtering = Filtering::Application;
    session.picker.rows.select(&4);
    session.picker.rows.mark(1);
    let mut w = TableWidget::new(session);
    w.configure(&TableOptions {
        activate: true,
        ..w.options()
    });
    key(&mut w, KeyCode::Char('/'));
    w.event(Event::Paste("Beta".into()), Instant::now());
    let (partial, _) = data(false);
    w.session
        .replace(partial, Picker::new(items).unwrap(), vec![3])
        .unwrap();
    key(&mut w, KeyCode::Esc);

    let choose_descending = |w: &mut TableWidget<u8>| {
        key(w, KeyCode::Char('s'));
        assert!(w.sort_is_open());
        key(w, KeyCode::Char('j'));
        assert_eq!(key(w, KeyCode::Enter), Outcome::Handled);
        assert!(!w.sort_is_open());
    };
    assert!(!w.sorting_enabled());
    key(&mut w, KeyCode::Char('s'));
    assert!(!w.sort_is_open());
    assert_eq!(w.session.sort, Some(Sort::ascending(1)));
    assert_eq!(w.session.picker.rows.ids(), &[1, 3, 4, 2]);
    assert_eq!(w.session.picker.rows.current(), Some(&4));
    assert_eq!(w.session.picker.rows.action_targets(), [1]);

    let (table, items) = data(true);
    w.session
        .replace(table, Picker::new(items).unwrap(), vec![1, 2, 3, 4])
        .unwrap();
    choose_descending(&mut w);
    assert_eq!(w.session.picker.rows.ids(), &[2, 4, 3, 1]);
    assert_eq!(w.session.picker.rows.current(), Some(&4));
    assert_eq!(w.session.picker.rows.action_targets(), [1]);
}

#[test]
fn schema_replacement_cancels_stale_sort_without_row_activation() {
    for remove_column in [true, false] {
        let primary = || {
            Column::value("Primary", |r: &u32| r.to_string().into())
                .sort_by(|r| *r)
                .default_sort(Direction::Ascending)
        };
        let old = Table::new(
            vec![
                primary(),
                Column::value("Secondary", |r: &u32| r.to_string().into()).sort_by(|r| *r),
            ],
            vec![(1, 10)],
            None,
        )
        .unwrap();
        let items = || vec![Item::new(1, "Alpha", "")];
        let mut w =
            TableWidget::new(TableSession::new(old, Picker::new(items()).unwrap()).unwrap());
        w.configure(&TableOptions {
            activate: true,
            ..Default::default()
        });
        key(&mut w, KeyCode::Char('s'));
        for _ in 0..3 {
            key(&mut w, KeyCode::Char('j'));
        }
        let mut columns = vec![primary()];
        if !remove_column {
            columns.push(Column::value("Renamed", |r: &u32| r.to_string().into()).sort_by(|r| *r));
        }
        let new = Table::new(columns, vec![(1, 20)], None).unwrap();
        w.session
            .replace(new, Picker::new(items()).unwrap(), vec![1])
            .unwrap();
        assert_eq!(key(&mut w, KeyCode::Enter), Outcome::Handled);
        assert!(!w.sort_is_open());
        assert_eq!(w.session.sort, Some(myr::table::Sort::ascending(0)));
    }
}

#[test]
fn cursor_notifications_distinguish_filter_hover_and_activation() {
    use myr::table::SelectionEvent::{Activated, Changed};
    let mut widget = widget()
        .with_selection_events()
        .with_hover_selection(true)
        .with_click_activation(true);
    widget.configure(&TableOptions {
        activate: true,
        ..Default::default()
    });
    let now = Instant::now();
    assert_eq!(
        widget.event(Event::Action(Action::Down, 1), now),
        Outcome::Message(Changed(Some(3)))
    );
    assert_eq!(
        widget.event(Event::Action(Action::Accept, 1), now),
        Outcome::Message(Activated(3))
    );
    widget.event(Event::Action(Action::Filter, 1), now);
    assert_eq!(
        widget.event(Event::Paste("no match".into()), now),
        Outcome::Message(Changed(None))
    );
    assert_eq!(
        widget.event(Event::Action(Action::Escape, 1), now),
        Outcome::Message(Changed(Some(3)))
    );
    let mut terminal =
        myr::ratatui::Terminal::new(myr::ratatui::backend::TestBackend::new(50, 12)).unwrap();
    terminal
        .draw(|frame| {
            let area = frame.area();
            widget.render(
                frame,
                View {
                    area,
                    outer: area,
                    focused: true,
                    bordered: false,
                    theme: Theme::new(false),
                },
            );
        })
        .unwrap();
    let rows = &widget.session.picker.rows;
    let position = (0..12)
        .flat_map(|y| (0..50).map(move |x| Position::new(x, y)))
        .find(|p| rows.row_at(*p) == Some(&1))
        .unwrap();
    let mouse = |kind| {
        Event::Mouse(MouseEvent {
            kind,
            column: position.x,
            row: position.y,
            modifiers: KeyModifiers::NONE,
        })
    };
    assert_eq!(
        widget.event(mouse(MouseEventKind::Moved), now),
        Outcome::Message(Changed(Some(1)))
    );
    assert_eq!(
        widget.event(mouse(MouseEventKind::Moved), now),
        Outcome::Handled
    );
    assert_eq!(
        widget.event(mouse(MouseEventKind::Down(MouseButton::Left)), now),
        Outcome::Message(Activated(1))
    );
    let options = TableOptions {
        activate: false,
        ..widget.options()
    };
    widget.configure(&options);
    assert_eq!(
        widget.event(mouse(MouseEventKind::Down(MouseButton::Left)), now),
        Outcome::Handled
    );
}

#[cfg(feature = "layout-config")]
#[test]
fn sort_overlay_uses_screen_bounds_backdrop_and_final_layer() {
    use myr::{
        focus::{Focus, Kind},
        interaction::InputDispatcher,
        keys::Keymap,
        layout::{self, ConfigSession, ConfigView, PaneCatalog, PaneSpec, ResolvedScreen},
        pane::PaneHost,
        ratatui::{Frame, layout::Size, style::Modifier, widgets::Paragraph},
        terminal::{self, Application},
    };
    struct App {
        widget: TableWidget<u8>,
        session: ConfigSession,
        screen: ResolvedScreen,
        host: PaneHost<()>,
        focus: Focus,
        input: InputDispatcher,
    }
    impl App {
        fn new(overlay: bool) -> Self {
            let catalog = PaneCatalog::new(vec![PaneSpec {
                name: PANE.0.to_owned().into(),
                id: PANE,
                kind: Kind::Rows,
                minimum: Size::new(1, 1),
                widget: Default::default(),
                defaults: Default::default(),
            }])
            .unwrap();
            let definition = layout::parse(
                "app.myr",
                &format!("app {{ floatingOverlay: {overlay} }} screen home [devices]"),
            )
            .unwrap()
            .application(&catalog)
            .unwrap();
            let config = definition.resolve(&Default::default()).unwrap();
            let screen = config.screen("home").unwrap().clone();
            Self {
                widget: widget(),
                focus: Focus::new(screen.layout().panes(), PANE).unwrap(),
                screen,
                session: ConfigSession::new(definition, config, None, false),
                host: PaneHost::default(),
                input: InputDispatcher::new(Keymap::new(vec![]).unwrap()),
            }
        }
    }
    impl Application for App {
        fn configuration(&mut self) -> Option<ConfigView<'_>> {
            Some(ConfigView {
                session: &mut self.session,
                screen: &self.screen,
                host: &mut self.host,
                focus: &mut self.focus,
                input: &mut self.input,
                terminal: Size::new(120, 24),
            })
        }
        fn draw(&mut self, f: &mut Frame) {
            let area = Rect::new(0, 0, f.area().width / 3, f.area().height);
            self.focus.set_area(PANE, area);
            Pane::new("devices")
                .focused(true)
                .with_widget(&mut self.widget)
                .draw(f, area, self.session.theme());
            let neighbor = Rect::new(
                area.right(),
                0,
                f.area().width - area.width,
                f.area().height,
            );
            f.render_widget(
                Paragraph::new("neighbor\n".repeat(24)).style(self.session.theme().base_style()),
                neighbor,
            );
        }
        fn event(&mut self, _: myr::crossterm::event::Event) -> bool {
            false
        }
        fn finished(&self) -> bool {
            false
        }
    }
    for (width, height) in [(120, 24), (40, 12)] {
        let mut plain = App::new(false);
        let mut dimmed = App::new(true);
        let mut a = Terminal::new(TestBackend::new(width, height)).unwrap();
        let mut b = Terminal::new(TestBackend::new(width, height)).unwrap();
        a.draw(|f| terminal::draw(&mut plain, f)).unwrap();
        let original = a.backend().buffer().clone();
        for app in [&mut plain, &mut dimmed] {
            key(&mut app.widget, KeyCode::Char('s'));
        }
        a.draw(|f| terminal::draw(&mut plain, f)).unwrap();
        b.draw(|f| terminal::draw(&mut dimmed, f)).unwrap();
        let outer = myr::pane::Placement::Center {
            width: 64,
            height: 7,
        }
        .area(Rect::new(0, 0, width, height));
        assert_eq!(a.backend().buffer()[(outer.x, outer.y)].symbol(), "┌");
        assert!(text(&a).contains("Amount ↑ · ascending"));
        assert!(text(&a).contains("Amount ↓ · descending"));
        for y in 0..height {
            for x in 0..width {
                let left = &a.backend().buffer()[(x, y)];
                let right = &b.backend().buffer()[(x, y)];
                assert_eq!(left.symbol(), right.symbol());
                if outer.contains(Position::new(x, y)) {
                    assert_eq!(left, right);
                } else {
                    assert!(right.modifier.contains(Modifier::DIM));
                }
            }
        }
        for app in [&mut plain, &mut dimmed] {
            key(&mut app.widget, KeyCode::Esc);
        }
        b.draw(|f| terminal::draw(&mut dimmed, f)).unwrap();
        assert_eq!(b.backend().buffer(), &original);
    }
}

#[test]
fn custom_controls_share_policy_and_a_host_placed_sort_picker() {
    use myr::table::SortPicker;
    let mut session = widget().session;
    let options = TableOptions {
        multi_select: true,
        ..Default::default()
    };
    let now = Instant::now();
    assert!(
        options
            .bindings(&session, PANE)
            .iter()
            .any(|b| b.action == Action::Sort)
    );
    assert_eq!(options.hints(&session)[1].1, "Sort: Amount ↑");
    options.event(&mut session, Event::Action(Action::Filter, 1), now);
    options.event(&mut session, Event::Paste("Al".into()), now);
    assert_eq!(
        options.event(&mut session, Event::Action(Action::Accept, 1), now),
        Outcome::Handled
    );
    assert!(session.filter.is_none());
    assert_eq!(session.picker.rows.ids(), &[1, 2]);
    assert_eq!(
        options.event(&mut session, Event::Action(Action::Accept, 1), now),
        Outcome::Ignored
    );
    options.event(&mut session, Event::Action(Action::Toggle, 1), now);
    let (mut dialog, selection) = SortPicker::new(PANE, "order", &session)
        .unwrap()
        .into_parts();
    assert_eq!(dialog.picker.rows.current(), Some(&0));
    let area = Rect::new(3, 4, 40, 10);
    let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
    terminal
        .draw(|frame| dialog.render(frame, area, Theme::new(true)))
        .unwrap();
    assert!(text(&terminal).contains("order"));
    assert!(dialog.picker.rows.row_at(Position::new(5, 6)).is_some());
    dialog.action(Action::Down);
    let myr::choice::ChoiceResult::Accept(index) = dialog.action(Action::Accept) else {
        panic!("Sort choice");
    };
    selection.apply(&mut session, index).unwrap();
    assert_eq!(session.picker.rows.ids(), &[2, 1]);
    assert_eq!(session.picker.query.value(), "Al");
    assert!(session.picker.rows.is_marked(&1));
    assert!(selection.apply(&mut session, 99).is_err());
    session.table.set_sorting_enabled(false).unwrap();
    assert!(selection.apply(&mut session, 0).is_err());
    assert!(SortPicker::new(PANE, "order", &session).is_none());
}
