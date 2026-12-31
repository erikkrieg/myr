use super::trim::Trim;
use crate::theme::{Role, Theme};
use ratatui::{
    Frame,
    layout::Rect,
    style::{Color, Modifier, Style},
    text::Line,
    widgets::Clear,
};

/// An optional mark beside an action label. Text and Kitty share the same hit box.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonIcon {
    /// Create a record.
    Add,
    /// Open an editor.
    Edit,
    /// Confirm or submit a change.
    Check,
}

impl ButtonIcon {
    fn glyph(self) -> &'static str {
        match self {
            Self::Add => " + ",
            Self::Edit => " ✎ ",
            Self::Check => " ✓ ",
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Face {
    pub paper: Color,
    pub accent: Color,
    pub focused: bool,
    monochrome: bool,
    pub text: Style,
    pub key: Style,
}

impl Face {
    pub fn new(theme: Theme, focused: bool) -> Self {
        let palette = theme.palette();
        let paper = theme.base_style().bg.unwrap_or(Color::Reset);
        let accent = theme.style(Role::Accent).fg.unwrap_or(Color::Reset);
        let text = if !theme.color && focused {
            theme.cursor()
        } else if focused {
            Style::default()
                .fg(paper)
                .bg(accent)
                .add_modifier(Modifier::BOLD)
        } else {
            let fill = match theme.gradient(palette.background, palette.accent).at(0.16) {
                Color::Reset if theme.color => theme.cursor().bg.unwrap_or(paper),
                color => color,
            };
            theme.base_style().bg(fill)
        };
        let key = if focused { text } else { text.fg(accent) }.add_modifier(Modifier::BOLD);
        Self {
            paper,
            accent,
            focused,
            monochrome: !theme.color,
            text,
            key,
        }
    }

    pub fn draw(
        self,
        frame: &mut Frame,
        area: Rect,
        label: Line<'_>,
        icon: Option<ButtonIcon>,
        trim: &mut Trim,
    ) {
        if area.is_empty() {
            return;
        }
        frame.render_widget(Clear, area);
        if area.height == 3 {
            self.submit(frame, area, label, trim);
            return;
        }
        frame.buffer_mut().set_style(area, self.text);
        if usize::from(area.width) < label.width() + 2 {
            frame.render_widget(label, area);
            return;
        }
        let icon = icon.filter(|_| usize::from(area.width) >= label.width() + 4);
        let left = if icon.is_some() { 3 } else { 1 };
        let center = Rect::new(area.x + left, area.y, area.width - left - 1, 1);
        frame.render_widget(label.centered(), center);
        let start = match icon {
            Some(icon) => icon.glyph(),
            None if self.monochrome => "│",
            None => " ",
        };
        let end = if self.monochrome { "│" } else { " " };
        trim.draw(
            frame,
            self,
            area,
            icon,
            &[
                (
                    Rect::new(area.x, area.y, left, 1),
                    Line::styled(start, self.key),
                ),
                (
                    Rect::new(area.right() - 1, area.y, 1, 1),
                    Line::styled(end, self.text),
                ),
            ],
        );
    }

    fn submit(self, frame: &mut Frame, area: Rect, label: Line<'_>, trim: &mut Trim) {
        let width = usize::from(area.width);
        let edge = Style::default()
            .fg(self.text.bg.unwrap_or(Color::Reset))
            .bg(self.paper);
        let (top, left, right, bottom) = if self.monochrome {
            let rail = "─".repeat(width - 2);
            (format!("╭{rail}╮"), "│ ✓  ", "  │", format!("╰{rail}╯"))
        } else if self.focused {
            ("▄".repeat(width), "  ✓  ", "   ", "▀".repeat(width))
        } else {
            ("▁".repeat(width), "▌ ✓  ", "   ", "▔".repeat(width))
        };
        let y = area.y + 1;
        let center = Rect::new(area.x + 5, y, area.width - 8, 1);
        frame.buffer_mut().set_style(center, self.text);
        frame.render_widget(label, center);
        trim.draw(
            frame,
            self,
            area,
            Some(ButtonIcon::Check),
            &[
                (
                    Rect::new(area.x, area.y, area.width, 1),
                    Line::styled(top, edge),
                ),
                (Rect::new(area.x, y, 5, 1), Line::styled(left, self.key)),
                (
                    Rect::new(area.right() - 3, y, 3, 1),
                    Line::styled(right, self.text),
                ),
                (
                    Rect::new(area.x, y + 1, area.width, 1),
                    Line::styled(bottom, edge),
                ),
            ],
        );
    }
}
