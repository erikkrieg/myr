pub use crate::text::SemanticLine as Cell;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::{Role, Theme};
    use crate::{
        picker::{Item, Picker},
        table::{Column, Direction, Table, TableSession},
        theme::BuiltinTheme,
    };
    use ratatui::text::{Line, Span};
    use ratatui::{
        Terminal,
        backend::TestBackend,
        style::{Color, Modifier, Style},
    };
    use std::cell::Cell as Counter;

    #[test]
    fn appended_spans_preserve_original_and_uniform_roles() {
        let theme = Theme::new(true);
        let mut cell = Cell::from(Line::from(Span::styled(
            "one",
            Style::default().fg(Color::Blue),
        )));
        cell.push(Span::raw(" two"), Role::Muted);
        let first = cell.resolve(theme);
        assert_eq!(first.spans[0].style.fg, Some(Color::Blue));
        assert_eq!(first.spans[1].style.fg, theme.style(Role::Muted).fg);
        let mut cell = cell.role(Role::Positive);
        cell.push(Span::raw(" three"), Role::Negative);
        let final_line = cell.resolve(theme);
        for span in &final_line.spans[..2] {
            assert_eq!(span.style.fg, theme.style(Role::Positive).fg);
        }
        assert_eq!(final_line.spans[2].style.fg, theme.style(Role::Negative).fg);
    }

    #[test]
    fn mixed_roles_resolve_late_and_explicit_styles_remain_explicit() {
        let cell = Cell::spans([
            (
                Span::styled("up", Style::default().add_modifier(Modifier::UNDERLINED)),
                Role::Positive,
            ),
            (Span::raw(" down"), Role::Negative),
        ]);
        for builtin in [BuiltinTheme::Lavender, BuiltinTheme::Paper] {
            let theme = Theme::builtin(builtin, true);
            let line = cell.resolve(theme);
            assert_eq!(line.spans[0].style.fg, theme.style(Role::Positive).fg);
            assert!(
                line.spans[0]
                    .style
                    .add_modifier
                    .contains(Modifier::UNDERLINED)
            );
            assert_eq!(line.spans[1].style.fg, theme.style(Role::Negative).fg);
            let literal = Cell::from(Line::styled("literal", Style::default().fg(Color::Blue)));
            assert_eq!(literal.resolve(theme).style.fg, Some(Color::Blue));
        }
    }
    #[test]
    fn palette_changes_do_not_reformat_sort_or_reset_table_state() {
        let formats = Counter::new(0);
        let sorts = Counter::new(0);
        let table = Table::new(
            vec![
                Column::text("Name", |r: &String| {
                    formats.set(formats.get() + 1);
                    r.clone().into()
                })
                .role(Role::Accent)
                .sort_by(|r| {
                    sorts.set(sorts.get() + 1);
                    r.clone()
                })
                .default_sort(Direction::Descending),
            ],
            (0..8).map(|i| (i, format!("item{i}"))).collect(),
            None,
        )
        .unwrap()
        .without_header();
        let picker = Picker::new(
            (0..8)
                .map(|i| Item::new(i, format!("item{i}"), ""))
                .collect(),
        )
        .unwrap();
        let mut session = TableSession::new(table, picker).unwrap();
        session.picker.query.set("item");
        session.picker.refresh();
        session
            .table
            .sort(&mut session.picker.rows, session.sort)
            .unwrap();
        session.picker.rows.select(&1);
        session.picker.rows.mark(2);
        session.picker.rows.viewport(2);
        let offset = session.picker.rows.scroll_metrics().offset;
        let ids = session.picker.rows.ids().to_vec();
        let mut terminal = Terminal::new(TestBackend::new(20, 2)).unwrap();
        for builtin in [
            BuiltinTheme::Lavender,
            BuiltinTheme::Paper,
            BuiltinTheme::Slate,
        ] {
            let theme = Theme::builtin(builtin, true);
            terminal
                .draw(|f| {
                    session
                        .table
                        .render(f, f.area(), &mut session.picker.rows, false, theme);
                })
                .unwrap();
            assert_eq!(
                terminal.backend().buffer()[(0, 1)].fg,
                theme.style(Role::Accent).fg.unwrap()
            );
            assert_eq!(session.picker.rows.ids(), ids);
            assert_eq!(session.picker.rows.current(), Some(&1));
            assert_eq!(session.picker.rows.scroll_metrics().offset, offset);
            assert!(session.picker.rows.marked().contains(&2));
            assert_eq!(session.picker.query.value(), "item");
        }
        assert_eq!(formats.get(), 8);
        assert_eq!(sorts.get(), 8);
    }
    #[test]
    fn semantic_columns_and_footers_align_and_recolor_without_reformatting() {
        use crate::{selection::Rows, table::Width};
        use ratatui::layout::Alignment;
        let formats = Counter::new(0);
        let ranks = Counter::new(0);
        let amount = |value| {
            Cell::spans([
                (Span::raw(format!("+{value} ")), Role::Positive),
                (Span::raw("-2"), Role::Negative),
            ])
        };
        let table = Table::new(
            vec![
                Column::text("Name", |_: &i32| "Example".into()).unsortable(),
                Column::cell("Amount", |value: &i32| {
                    formats.set(formats.get() + 1);
                    amount(*value)
                })
                .sort_by(|value| {
                    ranks.set(ranks.get() + 1);
                    *value
                })
                .default_sort(Direction::Ascending)
                .width(Width::Content)
                .alignment(Alignment::Right),
            ],
            vec![(1, 7)],
            None,
        )
        .unwrap()
        .with_footer_cells(vec![vec![Cell::new("Total", Role::Strong), amount(17)]])
        .unwrap();
        assert!(table.clone().with_footer_cells(vec![vec![]]).is_err());
        let mut rows = Rows::new(vec![1]).unwrap();
        let mut terminal = Terminal::new(TestBackend::new(32, 6)).unwrap();
        for table in [table.clone(), table.fit_viewport_columns()] {
            for color in [true, false] {
                for builtin in [BuiltinTheme::Paper, BuiltinTheme::Slate] {
                    let theme = Theme::builtin(builtin, color);
                    terminal
                        .draw(|f| {
                            table.render(f, f.area(), &mut rows, false, theme);
                        })
                        .unwrap();
                    let buffer = terminal.backend().buffer();
                    assert_eq!(buffer[(27, 2)].symbol(), "+");
                    assert_eq!(buffer[(26, 5)].symbol(), "+");
                    for y in [2, 5] {
                        assert_eq!(buffer[(31, y)].symbol(), "2");
                        assert_eq!(
                            buffer[(30, y)].fg,
                            theme.style(Role::Negative).fg.unwrap_or(Color::Reset)
                        );
                        assert_eq!(
                            buffer[(28, y)].fg,
                            theme.style(Role::Positive).fg.unwrap_or(Color::Reset)
                        );
                    }
                    assert_eq!(table.copy_text(&rows), "Example\t+7 -2");
                    assert_eq!(rows.current(), Some(&1));
                }
            }
        }
        assert_eq!(formats.get(), 1);
        assert_eq!(ranks.get(), 1);
        let literal = Table::new(
            vec![Column::text("X", |_: &()| Line::from("X").right_aligned()).unsortable()],
            vec![(1, ())],
            None,
        )
        .unwrap()
        .with_footer_rows(vec![vec![Line::from("X").right_aligned()]])
        .unwrap();
        terminal
            .draw(|f| {
                literal.render(f, f.area(), &mut rows, false, Theme::new(true));
            })
            .unwrap();
        for y in [2, 5] {
            assert_eq!(terminal.backend().buffer()[(31, y)].symbol(), "X");
        }
        for alignment in [Alignment::Left, Alignment::Center, Alignment::Right] {
            let table = Table::new(
                vec![
                    Column::cell("X", |_: &()| Cell::new("X", Role::Text))
                        .unsortable()
                        .alignment(alignment),
                ],
                vec![(1, ())],
                None,
            )
            .unwrap()
            .with_footer_cells(vec![vec![Cell::new("X", Role::Text)]])
            .unwrap();
            terminal
                .draw(|f| {
                    table.render(f, f.area(), &mut rows, false, Theme::new(true));
                })
                .unwrap();
            let x = match alignment {
                Alignment::Left => 0,
                Alignment::Center => 16,
                Alignment::Right => 31,
            };
            for y in [0, 2, 5] {
                assert_eq!(terminal.backend().buffer()[(x, y)].symbol(), "X");
            }
        }
    }
}
