use super::{Gradient, Theme};
use ratatui::{
    buffer::{Buffer, Cell},
    layout::Rect,
    style::{Color, Modifier},
};

const DIM: f64 = 0.6;

impl Theme {
    pub(crate) fn floating_overlay(self, buffer: &mut Buffer, foreground: Rect) {
        let foreground = foreground.intersection(buffer.area);
        if foreground.is_empty() {
            return;
        }
        let surface = self.base_style().bg.unwrap_or(Color::Reset);
        let dim = |cell: &mut Cell| {
            cell.modifier.remove(Modifier::BOLD);
            if self.color
                && matches!(surface, Color::Rgb(..))
                && matches!(cell.fg, Color::Rgb(..))
                && matches!(cell.bg, Color::Rgb(..))
            {
                cell.fg = Gradient::new(cell.fg, surface).at(DIM);
                cell.bg = Gradient::new(cell.bg, surface).at(DIM);
            } else {
                // ANSI and default colors belong to the terminal, not an assumed palette.
                cell.modifier.insert(Modifier::DIM);
            }
        };
        #[cfg(feature = "kitty")]
        crate::graphics::FrameImages::style_background(foreground, dim, dim_pixels(surface));
        for pos in buffer.area.positions() {
            if !foreground.contains(pos) {
                dim(&mut buffer[pos]);
            }
        }
    }
}

#[cfg(feature = "kitty")]
fn dim_pixels(surface: Color) -> impl Fn([u8; 3]) -> [u8; 3] {
    // Match the text blend per channel. With a terminal-owned background,
    // reduce intensity like DIM without assuming any particular theme color.
    let levels: [[u8; 3]; 256] = std::array::from_fn(|i| {
        let channel = i as u8;
        let gray = Color::Rgb(channel, channel, channel);
        match Gradient::new(gray, surface).at(DIM) {
            Color::Rgb(r, g, b) => [r, g, b],
            _ => [(i as f64 * (1.0 - DIM)).round() as u8; 3],
        }
    });
    move |[r, g, b]| {
        [
            levels[r as usize][0],
            levels[g as usize][1],
            levels[b as usize][2],
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::BuiltinTheme;
    use ratatui::style::Style;

    #[cfg(feature = "kitty")]
    #[test]
    fn graphics_follow_the_overlay_color_or_dim_their_own_intensity() {
        let pixel = [200, 100, 50];
        assert_eq!(
            dim_pixels(Color::Rgb(240, 240, 250))(pixel),
            [224, 184, 170]
        );
        assert_eq!(dim_pixels(Color::Reset)(pixel), [80, 40, 20]);
        assert_eq!(dim_pixels(Color::Indexed(10))(pixel), [80, 40, 20]);
    }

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
