use super::{Hit, Position, Search};
use crate::{
    input_area::{InputLine, InputPresentation},
    render::{Frame, Line, Modifier, Paragraph, Rect, Span, Wrap},
    scroll::{ScrollMetrics, ScrollState},
    text::TextLine,
    theme::{Role, Theme},
    widget::View,
};
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

fn rows(text: &str, width: u16) -> usize {
    Paragraph::new(text)
        .wrap(Wrap { trim: false })
        .line_count(width)
        .max(1)
}

fn wrapped_row(text: &str, byte: usize, width: u16) -> usize {
    // Wrapping can move a whole word even when its first character still fits.
    let before = text[..byte].rsplit(char::is_whitespace).next().unwrap();
    let after = text[byte..].split(char::is_whitespace).next().unwrap();
    let word = &text[byte - before.len()..byte + after.len()];
    let end = if !after.is_empty() && word.width() <= usize::from(width) {
        byte + after.len()
    } else {
        byte + text[byte..].graphemes(true).next().map_or(0, str::len)
    };
    rows(&text[..end], width) - 1
}

impl Search {
    pub(super) fn first_visible(&self, scroll: &ScrollState) -> Position {
        let width = scroll.text_area().map_or(0, |area| area.width);
        let mut offset = scroll.offset();
        if !scroll.text_wrap || width == 0 {
            return (offset, 0);
        }
        for (line, value) in self.source.iter().enumerate() {
            if offset == 0 {
                return (line, 0);
            }
            let height = rows(&value.text, width);
            if height > offset {
                let bytes: Vec<_> = value.text.grapheme_indices(true).map(|(i, _)| i).collect();
                let first =
                    bytes.partition_point(|&byte| wrapped_row(&value.text, byte, width) < offset);
                return (line, bytes.get(first).copied().unwrap_or(value.text.len()));
            }
            offset -= height;
        }
        (self.source.len(), 0)
    }

    fn prompt(&self, frame: &mut Frame, area: Rect, view: View) {
        let query = &self.query;
        let (count, role) = if query.input.value().is_empty() {
            (String::new(), Role::Muted)
        } else if query.hits.is_empty() {
            ("No matches".to_owned(), Role::Warning)
        } else {
            (
                format!("[{}/{}]", query.current + 1, query.hits.len()),
                Role::Accent,
            )
        };
        let width = usize::from(area.width);
        if self.editing() {
            let count_width = count.width();
            let space = if count_width + 3 <= width {
                count_width + 1
            } else {
                0
            };
            let prompt = InputLine {
                title: "Find",
                prefix: query.prefix(),
                presentation: InputPresentation::Reserved,
                active: view.focused,
            };
            prompt.render(
                frame,
                Rect {
                    width: (width - space) as u16,
                    ..area
                },
                &query.input,
                view.theme,
            );
            if space > 0 {
                let status = Rect::new(
                    area.right() - count_width as u16,
                    area.y,
                    count_width as u16,
                    1,
                );
                frame.render_widget(view.theme.line(count, role), status);
            }
        } else {
            let mut line = Line::default();
            let room = width.saturating_sub(count.width() + 2);
            if room > 0 {
                line.push_span(view.theme.span(query.prefix(), Role::Accent));
                line.push_span(
                    crate::table::clip(&Line::raw(query.input.value()), room).to_string(),
                );
                line.push_span(" ");
            }
            line.push_span(view.theme.span(count, role));
            frame.render_widget(line, area);
        }
    }

    fn center_and_measure(&mut self, area: Rect, scroll: &mut ScrollState, wrap: bool) -> usize {
        let Some(hit) = self.query.selected() else {
            return 0;
        };
        let visible = usize::from(area.height);
        let mut total = self.source.len();
        if wrap && total <= visible {
            for line in &self.source {
                total += rows(&line.text, area.width) - 1;
                if total > visible {
                    break;
                }
            }
        }
        let width = ScrollMetrics {
            offset: 0,
            visible,
            total,
        }
        .content_area(area)
        .width;
        let reflow = scroll.text_wrap != wrap
            || scroll
                .text_area()
                .is_some_and(|old| old.width != width || old.height != area.height);
        if (self.center || reflow) && width > 0 && visible > 0 {
            let row = if wrap {
                let before: usize = self.source[..hit.line]
                    .iter()
                    .map(|line| rows(&line.text, width))
                    .sum();
                before + wrapped_row(&self.source[hit.line].text, hit.bytes.start, width)
            } else {
                hit.line
            };
            scroll.restore_offset(row.saturating_sub(visible / 2));
            self.center = false;
        }
        usize::from(width)
    }

    pub(in crate::text) fn paint(
        &mut self,
        frame: &mut Frame,
        view: View,
        lines: &[impl TextLine],
        rendered: &mut [Line<'static>],
        scroll: &mut ScrollState,
        wrap: bool,
    ) -> Rect {
        self.refresh(lines, rendered);
        let mut area = view.area;
        if area.is_empty() {
            return area;
        }
        if self.editing() || area.height > 1 {
            area.height -= 1;
            self.prompt(frame, Rect::new(area.x, area.bottom(), area.width, 1), view);
        }
        let width = self.center_and_measure(area, scroll, wrap);
        let mut hits = self.query.hits.as_slice();
        let current = self.query.selected();
        while let Some(hit) = hits.first() {
            let index = hit.line;
            let end = hits.partition_point(|item| item.line == index);
            let mut skip = 0;
            if !wrap
                && let Some(selected) = current
                && selected.line == index
                && self.source[index].text[..selected.bytes.end].width() > width
            {
                skip = selected.bytes.start;
            }
            highlight(
                &mut rendered[index],
                skip,
                &hits[..end],
                current,
                view.theme,
            );
            hits = &hits[end..];
        }
        area
    }
}

// A match may start and end in different styled spans of the same line.
fn highlight(
    line: &mut Line<'static>,
    skip: usize,
    hits: &[Hit],
    current: Option<&Hit>,
    theme: Theme,
) {
    let active = theme
        .style(Role::Warning)
        .add_modifier(Modifier::BOLD | Modifier::REVERSED)
        .remove_modifier(Modifier::DIM);
    let other = theme
        .style(Role::Accent)
        .add_modifier(Modifier::UNDERLINED)
        .remove_modifier(Modifier::DIM);
    let mut hits = hits.iter().peekable();
    let mut start = 0;
    for span in std::mem::take(&mut line.spans) {
        let end = start + span.content.len();
        let mut pos = start.max(skip);
        while pos < end {
            while hits.peek().is_some_and(|hit| hit.bytes.end <= pos) {
                hits.next();
            }
            let (until, style) = match hits.peek() {
                Some(hit) if hit.bytes.start <= pos => {
                    let overlay = if current == Some(*hit) { active } else { other };
                    (end.min(hit.bytes.end), span.style.patch(overlay))
                }
                Some(hit) => (end.min(hit.bytes.start), span.style),
                None => (end, span.style),
            };
            line.push_span(Span::styled(
                span.content[pos - start..until - start].to_owned(),
                style,
            ));
            pos = until;
        }
        start = end;
    }
}
