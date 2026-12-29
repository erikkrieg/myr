use super::*;
use crate::{
    render::{Color, Span, Surface},
    scroll::{ScrollMetrics, ScrollState},
    theme::Theme,
};
use ratatui::{layout::Rect, style::Style, text::Text};

#[test]
fn control_characters_and_non_ascii_words_use_paragraph_widths() {
    for ch in (0..=0xff)
        .filter_map(char::from_u32)
        .chain(['界', '🦀', '\u{301}'])
    {
        let line = Line::raw(format!("{ch}a b{ch} c {ch}"));
        let paragraph = Paragraph::new(line.clone()).wrap(Wrap { trim: false });
        let mut index = WrapIndex::default();
        for width in 1..=10 {
            let rows = index.measure(width, width, 1, |_| Cow::Borrowed(&line));
            assert_eq!(rows, paragraph.line_count(width), "{ch:?} at {width}");
        }
    }
}

#[test]
fn measurements_match_paragraph_at_every_word_boundary() {
    for words in 1..=9 {
        for boundaries in 0..(1 << (words - 1)) {
            let mut text = String::from("a");
            for index in 0..words - 1 {
                if boundaries & (1 << index) != 0 {
                    text.push(' ');
                }
                text.push('b');
            }
            let line = Line::raw(text.as_str());
            let paragraph = Paragraph::new(line.clone()).wrap(Wrap { trim: false });
            for width in 1..=12 {
                if let Some(rows) = word_rows(&line, width as usize) {
                    assert_eq!(rows, paragraph.line_count(width), "{text:?}, width {width}");
                }
            }
        }
    }
}

#[test]
fn edited_and_resized_viewports_match_full_draws() {
    let mut text = Text::from(vec![
        Line::raw("alpha beta gamma delta"),
        Line::raw(""),
        Line::raw("  two  spaces   and a tab\t"),
        Line::raw("界 界 界  🦀 a"),
        Line::raw("one\u{a0}two three\u{200b}four"),
        Line::from(vec![Span::raw("👩‍"), Span::raw("🔬e\u{301}z")]),
        Line::raw("e\u{301}a bc d ef").right_aligned(),
        Line::raw("tail"),
    ])
    .style(Style::default().fg(Color::Blue));
    let mut state = ScrollState::default();
    let mut actual = Surface::new(24, 15);
    let mut reference = Surface::new(24, 15);
    let theme = Theme::new(true);
    for (width, height) in [(6, 4), (16, 3), (21, 12), (9, 10), (3, 4)] {
        let area = Rect::new(1, 1, width, height);
        for edit in 0..6 {
            match edit {
                0 => text.lines[0] = Line::raw("alpha beta gamma delta"),
                1 => text.lines[0] = Line::raw("a very very long first"),
                2 => text.lines[5] = Line::raw("👩‍🔬e\u{301}z"),
                3 => text.lines[5] = Line::from(vec![Span::raw("👩‍"), Span::raw("🔬e\u{301}z")]),
                4 => text.lines.push(Line::raw("the new last line")),
                _ => {
                    text.lines.pop();
                    text.lines[1] = Line::styled("bright", Style::default().fg(Color::Red));
                }
            }
            let paragraph = Paragraph::new(text.clone()).wrap(Wrap { trim: false });
            let visible = usize::from(height);
            let mut metrics = ScrollMetrics {
                offset: 0,
                visible,
                total: paragraph.line_count(width),
            };
            let content = metrics.content_area(area);
            metrics.total = paragraph.line_count(content.width);
            for offset in [0, 1, 3, 8, 13, usize::MAX] {
                metrics.offset = offset.min(metrics.total.saturating_sub(visible));
                state.restore_offset(offset);
                actual.draw(|f| state.render_text(f, area, text.clone(), theme));
                reference.draw(|f| {
                    f.render_widget(
                        paragraph.clone().scroll((metrics.offset as u16, 0)),
                        content,
                    );
                    metrics.render(f, area, theme);
                });
                assert_eq!(state.metrics(), metrics, "{area:?}, edit {edit}");
                assert_eq!(
                    actual.buffer(),
                    reference.buffer(),
                    "{area:?}, edit {edit}, offset {offset}"
                );
            }
        }
    }
    assert!(!format!("{state:?}").contains("spans"));
    assert!(!format!("{state:?}").contains("a very very long first"));
}
