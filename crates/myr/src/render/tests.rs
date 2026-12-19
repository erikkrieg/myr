use super::{Readout, Rect, Surface};
use crate::theme::{Role, Theme};

fn row(screen: &Surface, y: u16) -> String {
    let cells = screen.buffer();
    (0..cells.area.width)
        .map(|x| cells[(x, y)].symbol())
        .collect()
}

#[test]
fn surface_resizes_and_replaces_the_previous_frame() {
    let mut surface = Surface::new(4, 1);
    surface.draw(|frame| frame.render_widget("ABCD", frame.area()));
    surface.resize(6, 2);
    let buffer = surface.draw(|frame| frame.render_widget("EF", frame.area()));
    assert_eq!(buffer.area, Rect::new(0, 0, 6, 2));
    assert_eq!(row(&surface, 0), "EF    ");
    surface.resize(2, 1);
    surface.draw(|frame| frame.render_widget("1234", frame.area()));
    assert_eq!(row(&surface, 0), "12");
}

#[test]
fn surface_text_keeps_indentation_blank_lines_and_wide_glyphs() {
    let mut screen = Surface::new(12, 4);
    screen.draw(|frame| {
        frame.render_widget("  start", Rect::new(0, 0, 12, 1));
        frame.render_widget("a木e\u{301}!", Rect::new(0, 2, 12, 1));
    });
    assert_eq!(screen.text(), "  start\n\na木e\u{301}!");
    screen.draw(|_| {});
    assert!(screen.text().is_empty());
}

#[test]
fn readout_preserves_surrounding_cells_and_honors_theme() {
    let mut screen = Surface::new(24, 5);
    let jobs = Readout::new("Jobs")
        .hint("r", "run")
        .row("ready", "12", Role::Positive)
        .row("queued", "3", Role::Warning);
    assert_eq!(jobs.height(), 3);
    for color in [true, false] {
        let theme = Theme::new(color);
        screen.draw(|frame| {
            for y in 0..5 {
                frame.render_widget("........................", Rect::new(0, y, 24, 1));
            }
            jobs.draw(frame, Rect::new(2, 1, 19, 4), theme);
        });
        assert_eq!(row(&screen, 0), "........................");
        assert_eq!(row(&screen, 1), "..│ Jobs       r run ...");
        assert_eq!(row(&screen, 2), "..│ ready         12 ...");
        assert_eq!(row(&screen, 3), "..│ queued         3 ...");
        assert_eq!(row(&screen, 4), "........................");
        let style = theme.base_style().patch(theme.style(Role::Positive));
        assert_eq!(Some(screen.buffer()[(19, 2)].fg), style.fg);
    }
}

#[test]
fn compact_readings_use_display_width_and_skip_pairs_that_do_not_fit() {
    let jobs = Readout::new("Jobs")
        .row("building", "100", Role::Text)
        .row("木", "2", Role::Strong);
    let theme = Theme::new(true);
    assert_eq!(jobs.compact(theme, 0).width(), 0);
    assert_eq!(jobs.compact(theme, 2).to_string(), "J…");
    assert_eq!(jobs.compact(theme, 10).to_string(), "Jobs");
    let line = jobs.compact(theme, 11);
    assert_eq!(line.to_string(), "Jobs · 木 2");
    assert_eq!(line.width(), 11);
    let mut screen = Surface::new(18, 3);
    screen.draw(|frame| jobs.draw(frame, frame.area(), theme));
    assert_eq!(screen.buffer()[(16, 1)].symbol(), "0");
    assert_eq!(screen.buffer()[(16, 2)].symbol(), "2");
}

#[test]
fn badge_leaves_a_gap_and_tiny_rectangles_do_not_erase_heading_text() {
    let theme = Theme::new(false);
    let jobs = Readout::new("Jobs").row("ready", "12", Role::Text);
    let mut screen = Surface::new(20, 2);
    screen.draw(|frame| {
        let left = jobs.draw_inline(frame, Rect::new(2, 0, 18, 1), 7, theme);
        assert_eq!(left, Rect::new(2, 0, 10, 1));
        frame.render_widget("0123456789xxx", left);
        let small = Rect::new(0, 1, 6, 1);
        frame.render_widget("abcdef", small);
        assert_eq!(jobs.draw_inline(frame, small, 6, theme), small);
        jobs.draw(frame, Rect::new(3, 1, 3, 1), theme);
        jobs.draw(frame, Rect::new(24, 1, 5, 2), theme);
    });
    assert_eq!(row(&screen, 0), "  0123456789 │ Jobs ");
    assert_eq!(row(&screen, 1), "abcdef              ");
    screen.draw(|frame| jobs.draw(frame, Rect::new(13, 0, 20, 20), theme));
    assert_eq!(row(&screen, 0), "             │ Jobs ");
    assert_eq!(row(&screen, 1), "             │ … 12 ");
}
