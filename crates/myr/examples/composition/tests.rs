use super::*;
use geometry::CHROME_ROWS;
use myr::ratatui::{
    Terminal,
    backend::TestBackend,
    layout::{Rect, Size},
};
use std::collections::BTreeMap;

fn rectangles(
    layouts: &ComparisonLayouts,
    strategy: Strategy,
    width: u16,
    height: u16,
) -> Result<BTreeMap<myr::focus::PaneId, Rect>, String> {
    layouts
        .targets(
            strategy,
            Size::new(width, height + CHROME_ROWS),
            Rect::new(0, 0, width, height),
        )
        .map(|targets| targets.into_iter().map(|t| (t.id, t.area)).collect())
}
#[test]
fn independent_cuts_cross_without_changing_fixed_sizes() {
    let layouts = ComparisonLayouts::new(28);
    for (height, details, summary, activity) in [
        (
            13,
            Rect::new(0, 9, 50, 4),
            Rect::new(52, 0, 28, 6),
            Rect::new(52, 7, 28, 6),
        ),
        (
            14,
            Rect::new(0, 9, 50, 5),
            Rect::new(52, 0, 28, 7),
            Rect::new(52, 8, 28, 6),
        ),
        (
            15,
            Rect::new(0, 9, 50, 6),
            Rect::new(52, 0, 28, 8),
            Rect::new(52, 9, 28, 6),
        ),
        (
            16,
            Rect::new(0, 9, 50, 7),
            Rect::new(52, 0, 28, 9),
            Rect::new(52, 10, 28, 6),
        ),
        (
            24,
            Rect::new(0, 9, 50, 15),
            Rect::new(52, 0, 28, 17),
            Rect::new(52, 18, 28, 6),
        ),
    ] {
        let expected = BTreeMap::from([
            (RECORDS, Rect::new(0, 0, 50, 8)),
            (DETAILS, details),
            (SUMMARY, summary),
            (ACTIVITY, activity),
        ]);
        for strategy in [Strategy::Refined, Strategy::Nested] {
            assert_eq!(
                rectangles(&layouts, strategy, 80, height).unwrap(),
                expected,
                "{strategy:?} at height {height}"
            );
        }
        let flat = rectangles(&layouts, Strategy::Flat, 80, height);
        if height >= 16 {
            assert_eq!(flat.unwrap(), expected);
        } else {
            assert!(flat.unwrap_err().contains("16"));
        }
    }
}
#[test]
fn refined_grid_matches_groups_across_sizes_and_nonzero_origins() {
    for sidebar in [28, 40] {
        let layouts = ComparisonLayouts::new(sidebar);
        for width in [sidebar + 26, sidebar + 27, 80, 120] {
            for height in 13..=40 {
                let area = Rect::new(3, 2, width, height);
                let terminal = Size::new(width + 6, height + CHROME_ROWS);
                let actual = |strategy| {
                    layouts
                        .targets(strategy, terminal, area)
                        .unwrap()
                        .into_iter()
                        .map(|t| (t.id, t.area))
                        .collect::<BTreeMap<_, _>>()
                };
                assert_eq!(
                    actual(Strategy::Refined),
                    actual(Strategy::Nested),
                    "{sidebar}/{width}/{height}"
                );
            }
        }
    }
}
#[test]
fn minimum_space_is_rejected_with_leaf_and_group_context() {
    let layouts = ComparisonLayouts::new(28);
    let error = rectangles(&layouts, Strategy::Nested, 80, 12).unwrap_err();
    assert!(error.contains("root/work:"), "{error}");
    assert!(
        error.contains("details needs 24×4 cells (has 50×3)"),
        "{error}"
    );
    for strategy in [Strategy::Refined, Strategy::Nested] {
        assert!(rectangles(&layouts, strategy, 80, 12).is_err());
        assert!(rectangles(&layouts, strategy, 53, 24).is_err());
        assert!(rectangles(&layouts, strategy, 54, 13).is_ok());
    }
}
fn draw(app: &mut App, height: u16) -> String {
    let mut terminal = Terminal::new(TestBackend::new(80, height)).unwrap();
    terminal.draw(|frame| app.draw(frame)).unwrap();
    terminal
        .backend()
        .buffer()
        .content
        .iter()
        .map(|c| c.symbol())
        .collect()
}
fn key(app: &mut App, code: KeyCode) {
    app.event(Event::Key(code.into()));
}
#[test]
fn switching_geometry_retains_selection_scroll_and_focus() {
    let mut app = App::new();
    draw(&mut app, 16);
    key(&mut app, KeyCode::Char('j'));
    key(&mut app, KeyCode::Char('j'));
    assert_eq!(app.selected(), "Cedar");
    key(&mut app, KeyCode::Tab);
    assert!(app.focus.is_focused(DETAILS));
    key(&mut app, KeyCode::Char('j'));
    let scrolled = draw(&mut app, 16);
    assert!(!scrolled.contains("Cedar / design review"));
    for mode in ['1', '2', '3'] {
        key(&mut app, KeyCode::Char(mode));
        let text = draw(&mut app, 16);
        assert_eq!(text.contains("layout does not fit"), mode == '1');
        assert_eq!(app.selected(), "Cedar");
        assert!(app.focus.is_focused(DETAILS));
    }
    assert!(!draw(&mut app, 16).contains("Cedar / design review"));
    key(&mut app, KeyCode::Char('k'));
    assert!(draw(&mut app, 16).contains("Cedar / design review"));
    key(&mut app, KeyCode::Tab);
    assert!(app.focus.is_focused(SUMMARY));
    assert!(draw(&mut app, 15).contains("layout does not fit"));
    assert!(draw(&mut app, 16).contains("selected Cedar"));
    assert!(app.focus.is_focused(SUMMARY));
    key(&mut app, KeyCode::Char('w'));
    draw(&mut app, 27);
    assert_eq!(app.selected(), "Cedar");
    assert!(app.focus.is_focused(SUMMARY));
    key(&mut app, KeyCode::BackTab);
    assert!(app.focus.is_focused(DETAILS));
    key(&mut app, KeyCode::Char('?'));
    assert!(draw(&mut app, 27).contains("comparison help"));
    key(&mut app, KeyCode::Esc);
    assert!(app.focus.is_focused(DETAILS));
}
