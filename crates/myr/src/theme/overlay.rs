use super::{Gradient, Theme};
use ratatui::{
    buffer::Buffer,
    layout::Rect,
    style::{Color, Modifier},
};

impl Theme {
    pub(crate) fn floating_overlay(self, buffer: &mut Buffer, foreground: Rect) {
        let foreground = foreground.intersection(buffer.area);
        if foreground.is_empty() {
            return;
        }
        let surface = self.base_style().bg.unwrap_or(Color::Reset);
        for y in buffer.area.top()..buffer.area.bottom() {
            for x in buffer.area.left()..buffer.area.right() {
                if foreground.contains((x, y).into()) {
                    continue;
                }
                let cell = &mut buffer[(x, y)];
                cell.modifier.remove(Modifier::BOLD);
                if self.color
                    && matches!(surface, Color::Rgb(..))
                    && matches!(cell.fg, Color::Rgb(..))
                    && matches!(cell.bg, Color::Rgb(..))
                {
                    cell.fg = Gradient::new(cell.fg, surface).at(0.6);
                    cell.bg = Gradient::new(cell.bg, surface).at(0.6);
                } else {
                    // ANSI and default colors belong to the terminal, not an assumed palette.
                    cell.modifier.insert(Modifier::DIM);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::BuiltinTheme;
    use ratatui::style::Style;

    #[test]
    fn floating_overlay_preserves_float_and_text_in_light_and_dark_themes() {
        for builtin in [BuiltinTheme::CatppuccinMocha, BuiltinTheme::Paper] {
            let theme = Theme::builtin(builtin, true);
            let mut buffer = Buffer::with_lines(["content", "a float", "content"]);
            buffer.set_style(buffer.area, theme.base_style());
            buffer[(0, 0)].set_style(
                Style::new()
                    .fg(Color::Rgb(200, 100, 50))
                    .bg(Color::Rgb(50, 80, 110))
                    .bold(),
            );
            let before = buffer.clone();
            let foreground = Rect::new(2, 1, 5, 1);
            theme.floating_overlay(&mut buffer, foreground);
            for y in 0..3 {
                for x in 0..7 {
                    assert_eq!(buffer[(x, y)].symbol(), before[(x, y)].symbol());
                    if foreground.contains((x, y).into()) {
                        assert_eq!(buffer[(x, y)], before[(x, y)]);
                    }
                }
            }
            assert_ne!(buffer[(0, 0)].fg, before[(0, 0)].fg);
            assert_ne!(buffer[(0, 0)].bg, before[(0, 0)].bg);
            assert!(!buffer[(0, 0)].modifier.contains(Modifier::BOLD));
            // Every draw starts with the original content; overlay does not accumulate.
            let first = buffer;
            let mut next = before.clone();
            theme.floating_overlay(&mut next, foreground);
            assert_eq!(next, first);
            let mut invisible = before.clone();
            theme.floating_overlay(&mut invisible, Rect::new(99, 99, 2, 2));
            assert_eq!(invisible, before);
            theme.floating_overlay(&mut invisible, before.area);
            assert_eq!(invisible, before);
        }
    }

    #[test]
    fn floating_overlay_uses_terminal_dim_for_ansi_and_monochrome() {
        for color in [false, true] {
            let theme = Theme::new(color);
            let mut buffer = Buffer::with_lines(["background", "floating"]);
            let style = Style::new().fg(Color::Green).bg(Color::Indexed(42)).bold();
            buffer.set_style(buffer.area, style);
            let before = buffer.clone();
            theme.floating_overlay(&mut buffer, Rect::new(0, 1, 10, 1));
            assert_eq!(buffer[(0, 0)].fg, Color::Green);
            assert_eq!(buffer[(0, 0)].bg, Color::Indexed(42));
            assert!(buffer[(0, 0)].modifier.contains(Modifier::DIM));
            assert!(!buffer[(0, 0)].modifier.contains(Modifier::BOLD));
            assert_eq!(buffer[(0, 1)], before[(0, 1)]);
        }
    }
}
