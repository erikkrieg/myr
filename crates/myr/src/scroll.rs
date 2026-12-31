use crate::{
    selection::Motion,
    theme::{Role, Theme},
};
use crossterm::event::{MouseEvent, MouseEventKind};
use ratatui::{
    Frame,
    layout::Rect,
    text::{Line, Span, Text},
    widgets::{Paragraph, Wrap},
};
use std::{borrow::Cow, ops::Range};

mod wrap;

pub(crate) struct TextLayout {
    area: Rect,
    pub(crate) content: Rect,
    pub(crate) reflow: bool,
}

/// A vertical viewport measured in rows. For wrapped text, each display row counts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ScrollMetrics {
    /// Zero-based index of the first row in the viewport.
    pub offset: usize,
    /// Viewport capacity in rows, which may exceed `total`.
    pub visible: usize,
    /// Number of rows in the entire content.
    pub total: usize,
}
impl ScrollMetrics {
    const MIN_TRACK_WIDTH: u16 = 4;

    /// Returns `true` when `visible` is nonzero and fewer than `total` rows fit.
    pub fn overflows(self) -> bool {
        self.visible > 0 && self.total > self.visible
    }
    /// Returns the space for content. On overflow, the rightmost two columns are
    /// reserved for a gap and scrollbar if two content columns still fit.
    pub fn content_area(self, area: Rect) -> Rect {
        if self.overflows() && area.width >= Self::MIN_TRACK_WIDTH {
            Rect {
                width: area.width - 2,
                ..area
            }
        } else {
            area
        }
    }
    /// Returns the thumb's zero-based row range on a track of `height` rows.
    /// The range is empty if `height` is zero or `overflows()` returns `false`.
    pub fn thumb(self, height: usize) -> Range<usize> {
        if height == 0 || !self.overflows() {
            return 0..0;
        }
        let length = ((self.visible as u128 * height as u128 / self.total as u128) as usize)
            .max(1)
            .min(height.saturating_sub(1).max(1));
        let maximum = self.total - self.visible;
        let start = (self.offset.min(maximum) as u128 * (height - length) as u128 / maximum as u128)
            as usize;
        start..start + length
    }
    /// Draws the scrollbar in the rightmost column of `area` when content overflows.
    pub fn render(self, frame: &mut Frame, area: Rect, theme: Theme) {
        if area.is_empty() || self.content_area(area) == area {
            return;
        }
        let thumb = self.thumb(usize::from(area.height));
        for row in 0..area.height {
            let (glyph, role) = if thumb.contains(&usize::from(row)) {
                ("┃", Role::Accent)
            } else {
                ("│", Role::Muted)
            };
            frame.render_widget(
                Span::styled(glyph, theme.style(role)),
                Rect::new(area.right() - 1, area.y + row, 1, 1),
            );
        }
    }
}

/// Retains a vertical scroll position across draws. Call `update` when row counts
/// change, or use `render_text` to measure and draw in one step.
///
/// Wrapped text keeps row offsets and copies the span contents of lines that
/// might wrap. Reuse this state between frames and drop it with the document.
#[derive(Clone, Debug, Default)]
pub struct ScrollState {
    metrics: ScrollMetrics,
    text_area: Option<Rect>,
    pub(crate) text_wrap: bool,
    wrapped: wrap::WrapIndex,
    pub(crate) search: Option<Box<crate::text::search::Search>>,
}
impl ScrollState {
    /// Last rendered text viewport, excluding its scrollbar; absent before rendering.
    pub fn text_area(&self) -> Option<Rect> {
        self.text_area
    }
    /// Returns a snapshot of the current offset, viewport capacity and content height.
    pub fn metrics(&self) -> ScrollMetrics {
        self.metrics
    }
    /// Returns the zero-based index of the first visible row.
    pub fn offset(&self) -> usize {
        self.metrics.offset
    }
    /// Returns the viewport height in rows, initially zero.
    pub fn visible(&self) -> usize {
        self.metrics.visible
    }
    /// Sets the content height and viewport capacity in rows, clamping the offset
    /// so the last page stays full whenever possible.
    pub fn update(&mut self, total: usize, visible: usize) {
        self.metrics.total = total;
        self.metrics.visible = visible;
        self.metrics.offset = self.metrics.offset.min(total.saturating_sub(visible));
    }
    /// Restore before measuring the new content, which may differ from the current viewport.
    pub fn restore_offset(&mut self, offset: usize) {
        self.metrics.offset = offset;
    }
    /// Scrolls just enough to reveal the zero-based row `index`, stopping at the
    /// last page. A zero-height viewport stays put.
    pub fn follow(&mut self, index: usize) {
        if self.metrics.visible == 0 {
            return;
        }
        self.metrics.offset = self.metrics.offset.min(index);
        if index >= self.metrics.offset.saturating_add(self.metrics.visible) {
            self.metrics.offset = index.saturating_add(1).saturating_sub(self.metrics.visible);
        }
        self.update(self.metrics.total, self.metrics.visible);
    }
    /// Scrolls by `amount` rows, positive down and negative up. Returns `false` if
    /// the viewport has zero height or the offset stays the same.
    pub fn scroll(&mut self, amount: i32) -> bool {
        if self.metrics.visible == 0 {
            return false;
        }
        self.move_view(if amount < 0 {
            Motion::Up(amount.unsigned_abs() as usize)
        } else {
            Motion::Down(amount as usize)
        })
    }
    /// Moves the viewport and returns `true` if the offset changed. `Motion::Line(n)`
    /// places the one-based row `n` at the top, up to the last full page.
    pub fn move_view(&mut self, motion: Motion) -> bool {
        let before = self.metrics.offset;
        self.metrics.offset = match motion {
            Motion::Up(n) => before.saturating_sub(n),
            Motion::Down(n) => before.saturating_add(n),
            Motion::First => 0,
            Motion::Last => self.metrics.total.saturating_sub(self.metrics.visible),
            Motion::Line(n) => n.saturating_sub(1),
        }
        .min(self.metrics.total.saturating_sub(self.metrics.visible));
        before != self.metrics.offset
    }
    /// Draws wrapped text at the current offset, preserving leading whitespace.
    /// Updates the row counts and draws a scrollbar on overflow.
    pub fn render_text<'a>(
        &mut self,
        frame: &mut Frame,
        area: Rect,
        text: impl Into<Text<'a>>,
        theme: Theme,
    ) {
        self.render_text_with_wrap(frame, area, text, theme, true);
    }
    /// Draws `text` in `area`, wrapping long lines when `wrap` is `true` and clipping
    /// them otherwise. Measures rows at the width left by the scrollbar, if present,
    /// and clamps the displayed offset to the last page and `u16::MAX`.
    pub fn render_text_with_wrap<'a>(
        &mut self,
        frame: &mut Frame,
        area: Rect,
        text: impl Into<Text<'a>>,
        theme: Theme,
        wrap: bool,
    ) {
        let mut text = text.into();
        let Some(layout) =
            self.layout_text(area, wrap, text.height(), |i| Cow::Borrowed(&text.lines[i]))
        else {
            return;
        };
        let range = self.visible_lines(text.height());
        text.lines.truncate(range.end);
        text.lines.drain(..range.start);
        self.draw_text(frame, layout, text, theme);
    }

    pub(crate) fn layout_text<'a, 'text: 'a>(
        &mut self,
        area: Rect,
        wrap: bool,
        lines: usize,
        line_at: impl Fn(usize) -> Cow<'a, Line<'text>>,
    ) -> Option<TextLayout> {
        let previous = self.text_area.take();
        let changed_wrap = self.text_wrap != wrap;
        self.text_wrap = wrap;
        if !wrap {
            self.wrapped = wrap::WrapIndex::default();
        }
        if area.is_empty() {
            self.metrics.visible = 0;
            return None;
        }
        let visible = usize::from(area.height);
        // Each source line needs at least one row, even when it is blank.
        let rows = if wrap && (lines <= visible || area.width < ScrollMetrics::MIN_TRACK_WIDTH) {
            self.wrapped
                .measure(area.width, area.width, lines, &line_at)
        } else {
            lines
        };
        let content = ScrollMetrics {
            offset: self.offset(),
            visible,
            total: rows,
        }
        .content_area(area);
        if content.width == 0 {
            return None;
        }
        let total = if wrap && content.width != area.width {
            self.wrapped
                .measure(area.width, content.width, lines, line_at)
        } else {
            rows
        };
        self.update(total, visible);
        self.metrics.offset = self.metrics.offset.min(u16::MAX as usize);
        self.text_area = Some(content);
        let reflow = changed_wrap
            || previous
                .is_some_and(|old| old.width != content.width || old.height != content.height);
        Some(TextLayout {
            area,
            content,
            reflow,
        })
    }

    pub(crate) fn first_line(&self) -> (usize, usize) {
        if self.text_wrap {
            self.wrapped.at(self.offset())
        } else {
            (self.offset(), 0)
        }
    }

    pub(crate) fn line_start(&self, line: usize) -> usize {
        if self.text_wrap {
            self.wrapped.start(line)
        } else {
            line
        }
    }

    pub(crate) fn visible_lines(&self, count: usize) -> Range<usize> {
        let first = self.first_line().0;
        let end = if self.text_wrap {
            self.wrapped.at(self.offset() + self.visible() - 1).0 + 1
        } else {
            first + self.visible()
        };
        first..end.min(count)
    }

    pub(crate) fn draw_text(
        &self,
        frame: &mut Frame,
        layout: TextLayout,
        text: Text<'_>,
        theme: Theme,
    ) {
        let mut paragraph = Paragraph::new(text);
        if self.text_wrap {
            paragraph = paragraph
                .wrap(Wrap { trim: false })
                .scroll((self.first_line().1 as u16, 0));
        }
        frame.render_widget(paragraph, layout.content);
        self.metrics.render(frame, layout.area, theme);
    }
}

/// Terminals report trackpad movement as wheel events; horizontal gestures never become history keys.
pub fn wheel_delta(event: MouseEvent) -> Option<i32> {
    if !event.modifiers.is_empty() {
        return None;
    }
    match event.kind {
        MouseEventKind::ScrollUp => Some(-3),
        MouseEventKind::ScrollDown => Some(3),
        _ => None,
    }
}
