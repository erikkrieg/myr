use ratatui::{
    text::Line,
    widgets::{Paragraph, Wrap},
};
use std::{borrow::Cow, fmt};
use unicode_width::UnicodeWidthChar;

#[cfg(test)]
mod tests;

#[derive(Clone, Default)]
pub(super) struct WrapIndex {
    width: u16,
    lines: Vec<Measurement>,
}

#[derive(Clone, Default)]
struct Measurement {
    spans: Vec<u8>,
    // A short document may overflow only after wrapping. Retain both
    // measurements so the scrollbar decision doesn't invalidate each draw.
    heights: [usize; 2],
    end: usize,
}

impl fmt::Debug for WrapIndex {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("WrapIndex")
            .field("width", &self.width)
            .field("lines", &self.lines.len())
            .finish()
    }
}

impl WrapIndex {
    pub(super) fn measure<'a, 'text: 'a>(
        &mut self,
        outer_width: u16,
        width: u16,
        count: usize,
        line_at: impl Fn(usize) -> Cow<'a, Line<'text>>,
    ) -> usize {
        debug_assert!(width > 0);
        let slot = usize::from(width != outer_width);
        self.lines.resize_with(count, Measurement::default);
        if self.lines.capacity() / 4 > count {
            self.lines.shrink_to_fit();
        }
        let mut end = 0;
        for (index, entry) in self.lines.iter_mut().enumerate() {
            let line = line_at(index);
            if self.width != outer_width || !entry.matches(&line) {
                entry.reset(&line, outer_width);
            }
            if entry.heights[slot] == 0 {
                entry.heights[slot] = word_rows(&line, usize::from(width)).unwrap_or_else(|| {
                    Paragraph::new(line.into_owned())
                        .wrap(Wrap { trim: false })
                        .line_count(width)
                });
            }
            end += entry.heights[slot];
            entry.end = end;
        }
        self.width = outer_width;
        end
    }

    pub(super) fn start(&self, line: usize) -> usize {
        if line == 0 {
            0
        } else {
            self.lines[line - 1].end
        }
    }

    pub(super) fn at(&self, row: usize) -> (usize, usize) {
        let line = self.lines.partition_point(|entry| entry.end <= row);
        (line, row - self.start(line))
    }
}

impl Measurement {
    // Each span starts a new grapheme iterator. Preserve its boundary with a
    // byte that cannot occur in UTF-8. Styles do not affect the wrap points.
    fn matches(&self, line: &Line<'_>) -> bool {
        let mut rest = self.spans.as_slice();
        for span in &line.spans {
            let Some(tail) = rest
                .strip_prefix(span.content.as_bytes())
                .and_then(|s| s.strip_prefix(&[0xff]))
            else {
                return false;
            };
            rest = tail;
        }
        rest.is_empty() && !self.spans.is_empty()
    }

    fn reset(&mut self, line: &Line<'_>, width: u16) {
        let bytes = line.spans.iter().map(|s| s.content.len()).sum::<usize>();
        if bytes <= usize::from(width.saturating_sub(2)) {
            self.spans = Vec::new();
            self.heights = [1, 1];
            return;
        }
        self.heights = [usize::from(bytes <= usize::from(width)), 0];
        let size = bytes + line.spans.len();
        if self.spans.capacity() / 4 > size {
            self.spans = Vec::with_capacity(size);
        } else {
            self.spans.clear();
            self.spans.reserve_exact(size);
        }
        for span in &line.spans {
            self.spans.extend_from_slice(span.content.as_bytes());
            self.spans.push(0xff);
        }
    }
}

// For single-cell words separated by one space, an overflow moves the
// whole word. Leave long words, wide glyphs and indentation to Paragraph.
fn word_rows(line: &Line<'_>, width: usize) -> Option<usize> {
    let (mut rows, mut used, mut word) = (1, 0, 0);
    for ch in line.spans.iter().flat_map(|span| span.content.chars()) {
        used += 1;
        if ch == ' ' {
            if word == 0 {
                return None;
            }
            word = 0;
        } else {
            // Printable Latin-1 has no combining marks or multi-codepoint glyphs.
            if !ch.is_ascii_graphic()
                && (!('\u{a1}'..='\u{ff}').contains(&ch) || ch.width() != Some(1))
            {
                return None;
            }
            word += 1;
            if word > width {
                return None;
            }
            if used > width {
                rows += 1;
                used = word;
            }
        }
    }
    (word > 0).then_some(rows)
}
