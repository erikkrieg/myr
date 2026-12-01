use crate::{
    selection::Motion,
    theme::{Role, Theme},
};
use crossterm::event::{MouseEvent, MouseEventKind};
use ratatui::{
    Frame,
    layout::Rect,
    text::Text,
    widgets::{Paragraph, Wrap},
};
use std::ops::Range;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ScrollMetrics {
    pub offset: usize,
    pub visible: usize,
    pub total: usize,
}
impl ScrollMetrics {
    pub fn overflows(self) -> bool {
        self.visible > 0 && self.total > self.visible
    }
    pub fn content_area(self, area: Rect) -> Rect {
        Rect {
            width: area
                .width
                .saturating_sub(if self.overflows() { 2 } else { 0 }),
            ..area
        }
    }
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
    pub fn render(self, frame: &mut Frame, area: Rect, theme: Theme) {
        if area.is_empty() || !self.overflows() {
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
                Paragraph::new(theme.line(glyph, role)),
                Rect::new(area.right() - 1, area.y + row, 1, 1),
            );
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct ScrollState {
    metrics: ScrollMetrics,
    text_area: Option<Rect>,
}
impl ScrollState {
    /// Last rendered text viewport, excluding its scrollbar; absent before rendering.
    pub fn text_area(&self) -> Option<Rect> {
        self.text_area
    }
    pub fn metrics(&self) -> ScrollMetrics {
        self.metrics
    }
    pub fn offset(&self) -> usize {
        self.metrics.offset
    }
    pub fn visible(&self) -> usize {
        self.metrics.visible
    }
    pub fn update(&mut self, total: usize, visible: usize) {
        self.metrics.total = total;
        self.metrics.visible = visible;
        self.metrics.offset = self.metrics.offset.min(total.saturating_sub(visible));
    }
    /// Restore before measuring the new content, which may differ from the current viewport.
    pub fn restore_offset(&mut self, offset: usize) {
        self.metrics.offset = offset;
    }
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
    pub fn render_text<'a>(
        &mut self,
        frame: &mut Frame,
        area: Rect,
        text: impl Into<Text<'a>>,
        theme: Theme,
    ) {
        self.render_text_with_wrap(frame, area, text, theme, true);
    }
    pub fn render_text_with_wrap<'a>(
        &mut self,
        frame: &mut Frame,
        area: Rect,
        text: impl Into<Text<'a>>,
        theme: Theme,
        wrap: bool,
    ) {
        self.text_area = None;
        if area.is_empty() {
            self.metrics.visible = 0;
            return;
        }
        let paragraph = Paragraph::new(text);
        let paragraph = if wrap {
            paragraph.wrap(Wrap { trim: false })
        } else {
            paragraph
        };
        let content = ScrollMetrics {
            offset: self.offset(),
            visible: usize::from(area.height),
            total: paragraph.line_count(area.width),
        }
        .content_area(area);
        if content.width == 0 {
            return;
        }
        self.update(
            paragraph.line_count(content.width),
            usize::from(content.height),
        );
        self.metrics.offset = self.metrics.offset.min(u16::MAX as usize);
        self.text_area = Some(content);
        frame.render_widget(paragraph.scroll((self.metrics.offset as u16, 0)), content);
        self.metrics.render(frame, area, theme);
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
