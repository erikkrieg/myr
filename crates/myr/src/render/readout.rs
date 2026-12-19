use super::{Clear, Frame, Line, Paragraph, Rect, Span};
use crate::{
    table::clip,
    theme::{Role, Theme},
};
use ratatui::widgets::{Block, Borders, Padding};
use unicode_width::UnicodeWidthStr;

/// A themed panel of labeled values. Use the same content in a single
/// heading row when the panel would cover something important.
///
/// ```
/// use myr::{render::{Frame, Readout, Rect}, theme::{Role, Theme}};
///
/// fn progress(frame: &mut Frame, area: Rect, theme: Theme) {
///     let jobs = Readout::new("Import")
///         .row("ready", "12", Role::Positive)
///         .row("waiting", "4", Role::Text)
///         .hint("p", "pause");
///     if area.height >= jobs.height() {
///         jobs.draw(frame, area, theme);
///     } else {
///         jobs.draw_inline(frame, area, area.width, theme);
///     }
/// }
/// ```
pub struct Readout<'a> {
    title: String,
    hint: Option<(&'a str, &'a str)>,
    rows: Vec<(&'a str, String, Role)>,
}

impl<'a> Readout<'a> {
    /// Start with an accent-colored title.
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            hint: None,
            rows: Vec::new(),
        }
    }

    /// Append a value. The panel aligns values on the right, preserving
    /// their role when a label must be shortened.
    pub fn row(mut self, label: &'a str, value: impl Into<String>, role: Role) -> Self {
        self.rows.push((label, value.into(), role));
        self
    }

    /// Show a keyboard hint beside the title when both fit.
    pub fn hint(mut self, keys: &'a str, description: &'a str) -> Self {
        self.hint = Some((keys, description));
        self
    }

    /// Rows required by the title and all values, in terminal cells.
    pub fn height(&self) -> u16 {
        u16::try_from(self.rows.len())
            .unwrap_or(u16::MAX)
            .saturating_add(1)
    }

    /// Compose a line that fits `width` columns, keeping only complete
    /// label/value pairs after the title. Suitable for custom headings.
    pub fn compact(&self, theme: Theme, width: u16) -> Line<'static> {
        let width = usize::from(width);
        let mut line = theme.line(&self.title, Role::Accent);
        let mut remaining = width.saturating_sub(line.width());
        if remaining == 0 {
            return clip(&line, width);
        }
        for (label, value, role) in &self.rows {
            let needed = 4 + label.width() + value.width();
            if needed <= remaining {
                line.spans.push(theme.span(" · ", Role::Muted));
                line.spans.push(theme.span(format!("{label} "), Role::Text));
                line.spans.push(theme.span(value, *role));
                remaining -= needed;
            }
        }
        line
    }

    /// Draw up to [`Self::height`] rows at the top of `area`.
    pub fn draw(&self, frame: &mut Frame, area: Rect, theme: Theme) {
        let mut area = area.intersection(frame.area());
        area.height = area.height.min(self.height());
        if area.width <= INSET || area.height == 0 {
            return;
        }
        let width = usize::from(area.width - INSET);
        let mut title = theme.line(&self.title, Role::Accent);
        if let Some(hint) = self.hint {
            let hint = theme.hint_line(&[hint]);
            if title.width() + hint.width() < width {
                title
                    .spans
                    .push(Span::raw(" ".repeat(width - title.width() - hint.width())));
                title.spans.extend(hint.spans);
            }
        }
        let mut lines = vec![clip(&title, width)];
        for (label, value, role) in self.rows.iter().take(usize::from(area.height - 1)) {
            let value = theme.span(value, *role);
            let space = width.saturating_sub(value.width());
            let mut line = clip(&theme.line(*label, Role::Text), space.saturating_sub(1));
            line.spans.push(Span::raw(" ".repeat(space - line.width())));
            line.spans.push(value);
            lines.push(clip(&line, width));
        }
        paint(frame, area, lines, theme);
    }

    /// Use at most `limit` columns at the right of the first row. Return
    /// the area left for heading text, reserving one column for a gap.
    /// If the title cannot fit, leave the row untouched.
    pub fn draw_inline(&self, frame: &mut Frame, area: Rect, limit: u16, theme: Theme) -> Rect {
        let mut row = area.intersection(frame.area());
        row.height = row.height.min(1);
        let width = row.width.min(limit).saturating_sub(INSET);
        if row.height == 0 || width == 0 || self.title.width() > usize::from(width) {
            return row;
        }
        let line = self.compact(theme, width);
        let used = line.width() as u16 + INSET;
        let badge = Rect::new(row.right() - used, row.y, used, 1);
        row.width = row.width.saturating_sub(used).saturating_sub(1);
        paint(frame, badge, vec![line], theme);
        row
    }
}

// One accent rule, plus one column of padding on either side of the text.
const INSET: u16 = 3;

fn paint(frame: &mut Frame, area: Rect, lines: Vec<Line<'_>>, theme: Theme) {
    let palette = theme.palette();
    let color = theme.gradient(palette.background, palette.focus).at(0.65);
    let block = Block::new()
        .borders(Borders::LEFT)
        .border_style(theme.style(Role::Accent))
        .padding(Padding::horizontal(1));
    frame.render_widget(Clear, area);
    frame.render_widget(
        Paragraph::new(lines)
            .style(theme.base_style().bg(color))
            .block(block),
        area,
    );
}
