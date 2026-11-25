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
                        .position(|cell| cell.symbol() == "O" && cell.bg == Color::White)
                        .unwrap();
                    let y = cursor as u16 / width;
                    let last_text_column = width - if metrics.overflows() { 5 } else { 3 };
                    assert_eq!(buffer[(last_text_column, y)].bg, Color::White);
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
