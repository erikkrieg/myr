use super::*;
use myr::{
    input_area::{InputPlacement, InputRegions, InputScope},
    picker_view::ChoiceListView,
};

#[test]
fn choice_list_reuses_viewport_filtering_and_focus_without_a_search_or_preview_pane() {
    for (width, height) in [(48, 10), (20, 7), (3, 3), (1, 1)] {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        let mut focus = Focus::new(vec![Target::new(TABLE, Kind::List)], TABLE).unwrap();
        let mut picker = Picker::new(
            (0..20)
                .map(|id| Item::new(id, format!("Option {id:02}"), "Unused preview"))
                .collect(),
        )
        .unwrap();
        picker.rows.move_cursor(Motion::Last);
        let theme = Theme::new(false);
        let table = Table::new(
            vec![
                Column::content("Not shown", |r: &Vec<ratatui::text::Line<'static>>| {
                    r[0].clone()
                })
                .unsortable(),
                Column::content(
                    "Hidden direction header",
                    |r: &Vec<ratatui::text::Line<'static>>| r[1].clone(),
                )
                .unsortable(),
            ],
            picker
                .items()
                .iter()
                .map(|item| {
                    (
                        item.id,
                        vec![
                            theme.line(&item.label, Role::Text),
                            theme.line("↓", Role::Muted),
                        ],
                    )
                })
                .collect(),
            None,
        )
        .unwrap()
        .without_header();
        for query in ["", "Option 17", "missing"] {
            if !query.is_empty() {
                picker.query = TextInput::new(query);
                picker.refresh();
            }
            terminal
                .draw(|frame| {
                    let mut inputs =
                        InputRegions::new(InputPlacement::bottom_border(), frame.area());
                    ChoiceListView {
                        table: &table,
                        title: "Choose",
                        pane: TABLE,
                        active: true,
                    }
                    .render(
                        frame,
                        frame.area(),
                        &mut picker,
                        &mut focus,
                        &mut inputs,
                        theme,
                    );
                    assert_eq!(inputs.bounds(InputScope::Pane, TABLE).bottom(), height);
                })
                .unwrap();
            let metrics = picker.rows.scroll_metrics();
            assert!(metrics.visible <= height as usize);
            let buffer = terminal.backend().buffer();
            let text: String = buffer.content.iter().map(|cell| cell.symbol()).collect();
            assert!(!text.contains("Unused preview"));
            assert!(!text.contains("Not shown"));
            if width >= 20 {
                match query {
                    "" => {
                        assert!(text.contains("Option 19"));
                        assert!(metrics.overflows());
                    }
                    "Option 17" => {
                        assert!(text.contains("Option 17"));
                        assert!(!metrics.overflows());
                    }
                    _ => assert!(text.contains("No matching")),
                }
                if !picker.rows.ids().is_empty() {
                    assert_eq!(
                        buffer[(2, 2)].symbol(),
                        "O",
                        "No header or empty header row"
                    );
                    assert_eq!(
                        buffer[(13, 2)].symbol(),
                        "↓",
                        "Stable, content-sized columns"
                    );
                    let cursor = buffer
                        .content
                        .iter()
                        .position(|cell| {
                            cell.symbol() == "O" && cell.modifier.contains(Modifier::REVERSED)
                        })
                        .unwrap();
                    let y = cursor as u16 / width;
                    let last_text_column = width - if metrics.overflows() { 5 } else { 3 };
                    assert!(
                        buffer[(last_text_column, y)]
                            .modifier
                            .contains(Modifier::REVERSED)
                    );
                }
            }
        }
    }
}

#[test]
fn multi_choice_commits_hidden_marks_and_filter_enter_only_applies_the_filter() {
    use myr::choice::{ChoiceDialog, ChoiceResult};
    let theme = Theme::new(false);
    let mut dialog = ChoiceDialog::new(
        TABLE,
        "Owners",
        Picker::new(vec![Item::new(1, "Alex", ""), Item::new(2, "Casey", "")]).unwrap(),
        Table::new(
            vec![
                Column::text("Name", |r: &Vec<ratatui::text::Line<'static>>| r[0].clone())
                    .unsortable(),
            ],
            vec![
                (1, vec![theme.line("Alex", Role::Text)]),
                (2, vec![theme.line("Casey", Role::Text)]),
            ],
            None,
        )
        .unwrap(),
    );
    dialog.multi_action(Action::Toggle);
    dialog.multi_action(Action::Filter);
    dialog.paste("Casey");
    let mut terminal = Terminal::new(TestBackend::new(40, 10)).unwrap();
    terminal
        .draw(|frame| dialog.render(frame, frame.area(), theme))
        .unwrap();
    let buffer = terminal.backend().buffer();
    assert_eq!(buffer[(0, 9)].symbol(), "└");
    assert_eq!(buffer[(39, 9)].symbol(), "┘");

    assert!(matches!(
        dialog.multi_action(Action::Accept),
        ChoiceResult::None
    ));
    dialog.multi_action(Action::Toggle);
    assert!(
        matches!(dialog.multi_action(Action::Accept),ChoiceResult::Accept(ids) if ids==vec![1,2])
    );
}

#[test]
fn choice_widget_owns_filter_keys_paste_mouse_and_outcomes() {
    use myr::crossterm::event::{MouseButton, MouseEvent, MouseEventKind};
    use myr::{
        Widget,
        choice::{ChoiceDialog, ChoiceResult},
        pane::Pane,
        widget::{Event, Outcome},
    };
    let picker = Picker::new(
        (0..20)
            .map(|id| Item::new(id, format!("Option {id}"), ""))
            .collect(),
    )
    .unwrap();
    let table = Table::new(
        vec![Column::text("Name", |v: &u32| format!("Option {v}").into()).unsortable()],
        (0..20).map(|i| (i, i)).collect(),
        None,
    )
    .unwrap()
    .without_header();
    let mut choice = ChoiceDialog::new(TABLE, "choices", picker, table);
    let now = Instant::now();
    let send = |choice: &mut ChoiceDialog<u32>, code| {
        choice.event(Event::Key(KeyEvent::new(code, KeyModifiers::NONE)), now)
    };
    send(&mut choice, KeyCode::Char('j'));
    assert_eq!(
        send(&mut choice, KeyCode::Enter),
        Outcome::Message(ChoiceResult::Accept(1))
    );
    send(&mut choice, KeyCode::Char('/'));
    choice.event(Event::Paste("Option 12".into()), now);
    assert_eq!(choice.picker.rows.ids(), &[12]);
    send(&mut choice, KeyCode::Char('l'));
    assert_eq!(choice.picker.query.value(), "Option 12l");
    send(&mut choice, KeyCode::Esc);
    assert_eq!(choice.picker.rows.current(), Some(&1));
    assert_eq!(
        choice.event(Event::Action(Action::Custom("app"), 1), now),
        Outcome::Ignored
    );
    assert_eq!(
        send(&mut choice, KeyCode::Esc),
        Outcome::Message(ChoiceResult::Close)
    );
    let mut terminal = Terminal::new(TestBackend::new(50, 14)).unwrap();
    let area = Rect::new(3, 2, 40, 10);
    terminal
        .draw(|f| {
            Pane::new("choices")
                .with_widget(&mut choice)
                .draw(f, area, Theme::new(false))
        })
        .unwrap();
    let mouse = |kind, column, row| {
        Event::Mouse(MouseEvent {
            kind,
            column,
            row,
            modifiers: KeyModifiers::NONE,
        })
    };
    assert_eq!(
        choice.event(mouse(MouseEventKind::ScrollDown, 0, 0), now),
        Outcome::Ignored
    );
    assert_eq!(
        choice.event(mouse(MouseEventKind::ScrollDown, 6, 6), now),
        Outcome::Handled
    );
    assert_eq!(
        choice.event(mouse(MouseEventKind::Down(MouseButton::Left), 6, 3), now),
        Outcome::Handled
    );
    assert_eq!(choice.context().mode, Mode::Filter);
    for width in [0, 1, 3, 20] {
        terminal
            .draw(|f| {
                Pane::new("choices").with_widget(&mut choice).draw(
                    f,
                    Rect::new(0, 0, width, 4),
                    Theme::new(false),
                )
            })
            .unwrap();
    }
}
