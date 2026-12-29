use super::{Hit, Position, Search};
use crate::{
    input_area::{InputLine, InputPresentation},
    render::{Frame, Line, Modifier, Paragraph, Rect, Span, Wrap},
    scroll::ScrollState,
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
        if !scroll.text_wrap || width == 0 {
            return (scroll.offset(), 0);
        }
        let (line, offset) = scroll.first_line();
        if offset == 0 || line >= self.source.len() {
            return (line, 0);
        }
        let text = &self.source[line].text;
        let bytes: Vec<_> = text.grapheme_indices(true).map(|(i, _)| i).collect();
        let first = bytes.partition_point(|&byte| wrapped_row(text, byte, width) < offset);
        (line, bytes.get(first).copied().unwrap_or(text.len()))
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

    pub(in crate::text) fn center_match(
        &mut self,
        scroll: &mut ScrollState,
        area: Rect,
        reflow: bool,
    ) {
        if !(self.center || reflow) {
            return;
        }
        let Some(hit) = self.query.selected() else {
            return;
        };
        let mut row = scroll.line_start(hit.line);
        if scroll.text_wrap {
            row += wrapped_row(&self.source[hit.line].text, hit.bytes.start, area.width);
        }
        let offset = row
            .saturating_sub(scroll.visible() / 2)
            .min(u16::MAX as usize);
        scroll.move_view(crate::selection::Motion::Line(offset + 1));
        self.center = false;
    }

    pub(in crate::text) fn prepare(
        &mut self,
        frame: &mut Frame,
        view: View,
        lines: &[impl TextLine],
    ) -> Rect {
        self.refresh(lines, view.theme);
        let mut area = view.area;
        if area.is_empty() {
            return area;
        }
        if self.editing() || area.height > 1 {
            area.height -= 1;
            self.prompt(frame, Rect::new(area.x, area.bottom(), area.width, 1), view);
        }
        area
    }

    pub(in crate::text) fn highlight_visible(
        &self,
        rendered: &mut [Line<'static>],
        first: usize,
        wrap: bool,
        width: u16,
        theme: Theme,
    ) {
        let hits = &self.query.hits;
        let mut hits = &hits[hits.partition_point(|hit| hit.line < first)..];
        let current = self.query.selected();
        while let Some(hit) = hits.first() {
            let index = hit.line;
            let Some(line) = rendered.get_mut(index - first) else {
                break;
            };
            let end = hits.partition_point(|item| item.line == index);
            let mut skip = 0;
            if !wrap
                && let Some(selected) = current
                && selected.line == index
                && self.source[index].text[..selected.bytes.end].width() > usize::from(width)
            {
                skip = selected.bytes.start;
            }
            highlight(line, skip, &hits[..end], current, theme);
            hits = &hits[end..];
        }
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
