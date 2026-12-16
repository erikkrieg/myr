use ratatui::{
    buffer::Buffer,
    layout::{Direction, Rect},
    style::Color,
};

/// A two-color ramp sampled by value or terminal-cell position.
///
/// RGB channels interpolate linearly in encoded sRGB. ANSI, indexed and default
/// colors retain terminal ownership: mixed samples choose the nearer endpoint.
///
/// ```
/// use myr::{theme::{BuiltinTheme, Theme}, ratatui::{buffer::Buffer, layout::{Direction, Rect}}};
/// let theme = Theme::builtin(BuiltinTheme::Lavender, true);
/// let palette = theme.palette();
/// let gradient = theme.gradient(palette.accent2, palette.accent);
/// let area = Rect::new(0, 0, 20, 3);
/// let mut buffer = Buffer::empty(area);
/// gradient.foreground(&mut buffer, area, Direction::Horizontal);
/// let halfway = gradient.at(0.5);
/// assert_eq!(buffer[(19, 0)].fg, gradient.at(1.0));
/// ```
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gradient {
    start: Color,
    end: Color,
}
impl Gradient {
    /// Set the colors at `0.0` and `1.0` directly. Use `Theme::gradient` to respect
    /// the active theme's monochrome setting.
    pub const fn new(start: Color, end: Color) -> Self {
        Self { start, end }
    }

    /// Sample 0..=1, clamping out-of-range values. NaN selects the start.
    pub fn at(self, position: f64) -> Color {
        let position = if position.is_nan() {
            0.0
        } else {
            position.clamp(0.0, 1.0)
        };
        match (self.start, self.end) {
            (Color::Rgb(r0, g0, b0), Color::Rgb(r1, g1, b1)) => {
                let channel = |start: u8, end: u8| {
                    (f64::from(start) + (f64::from(end) - f64::from(start)) * position).round()
                        as u8
                };
                Color::Rgb(channel(r0, r1), channel(g0, g1), channel(b0, b1))
            }
            _ if position < 0.5 => self.start,
            _ => self.end,
        }
    }

    /// Sample one of `length` cells, including both endpoints. Zero/one uses start.
    pub fn step(self, index: usize, length: usize) -> Color {
        if length <= 1 {
            self.start
        } else {
            self.at(index.min(length - 1) as f64 / (length - 1) as f64)
        }
    }

    /// Recolor foregrounds without changing text, backgrounds or modifiers.
    /// Clipping keeps positions relative to the original area.
    pub fn foreground(self, buffer: &mut Buffer, area: Rect, direction: Direction) {
        self.paint(buffer, area, direction, false);
    }

    /// Recolor backgrounds without changing text, foregrounds or modifiers.
    pub fn background(self, buffer: &mut Buffer, area: Rect, direction: Direction) {
        self.paint(buffer, area, direction, true);
    }

    fn paint(self, buffer: &mut Buffer, area: Rect, direction: Direction, background: bool) {
        let visible = area.intersection(buffer.area);
        for y in visible.top()..visible.bottom() {
            for x in visible.left()..visible.right() {
                let (index, length) = match direction {
                    Direction::Horizontal => (x - area.x, area.width),
                    Direction::Vertical => (y - area.y, area.height),
                };
                let color = self.step(usize::from(index), usize::from(length));
                let cell = &mut buffer[(x, y)];
                if background {
                    cell.set_bg(color);
                } else {
                    cell.set_fg(color);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::{BuiltinTheme, Theme};
    use ratatui::style::{Modifier, Style};

    #[test]
    fn interpolation_has_exact_endpoints_midpoints_and_bounded_inputs() {
        let ramp = Gradient::new(Color::Rgb(20, 100, 240), Color::Rgb(220, 40, 0));
        assert_eq!(ramp.at(0.0), Color::Rgb(20, 100, 240));
        assert_eq!(ramp.at(0.25), Color::Rgb(70, 85, 180));
        assert_eq!(ramp.at(0.5), Color::Rgb(120, 70, 120));
        assert_eq!(ramp.at(1.0), Color::Rgb(220, 40, 0));
        assert_eq!(ramp.at(f64::NAN), ramp.at(0.0));
        assert_eq!(ramp.at(f64::NEG_INFINITY), ramp.at(0.0));
        assert_eq!(ramp.at(f64::INFINITY), ramp.at(1.0));
        assert_eq!(ramp.step(0, 0), ramp.at(0.0));
        assert_eq!(ramp.step(99, 1), ramp.at(0.0));
        assert_eq!(ramp.step(1, 3), ramp.at(0.5));
        assert_eq!(ramp.step(99, 3), ramp.at(1.0));
    }

    #[test]
    fn clipped_axes_preserve_other_cell_properties() {
        let mut buffer = Buffer::filled(Rect::new(2, 3, 3, 3), ratatui::buffer::Cell::default());
        buffer.set_style(
            buffer.area,
            Style::new()
                .fg(Color::Green)
                .bg(Color::Blue)
                .add_modifier(Modifier::BOLD),
        );
        buffer[(3, 4)].set_symbol("x");
        let ramp = Gradient::new(Color::Rgb(0, 0, 0), Color::Rgb(240, 120, 60));
        ramp.foreground(&mut buffer, Rect::new(1, 3, 5, 2), Direction::Horizontal);
        assert_eq!(buffer[(2, 3)].fg, Color::Rgb(60, 30, 15));
        assert_eq!(buffer[(4, 4)].fg, Color::Rgb(180, 90, 45));
        assert_eq!(buffer[(3, 4)].symbol(), "x");
        assert_eq!(buffer[(3, 4)].bg, Color::Blue);
        assert!(buffer[(3, 4)].modifier.contains(Modifier::BOLD));
        assert_eq!(buffer[(3, 5)].fg, Color::Green);
        ramp.background(&mut buffer, Rect::new(2, 2, 1, 5), Direction::Vertical);
        assert_eq!(buffer[(2, 3)].bg, Color::Rgb(60, 30, 15));
        assert_eq!(buffer[(2, 5)].bg, Color::Rgb(180, 90, 45));
        assert_eq!(buffer[(2, 3)].fg, Color::Rgb(60, 30, 15));
        ramp.foreground(&mut buffer, Rect::new(99, 99, 2, 2), Direction::Vertical);
    }

    #[test]
    fn terminal_colors_and_monochrome_remain_terminal_owned() {
        for start in [Color::Reset, Color::Indexed(42), Color::Green] {
            let ramp = Gradient::new(start, Color::Rgb(240, 120, 60));
            assert_eq!(ramp.at(0.25), start);
            assert_eq!(ramp.at(0.75), Color::Rgb(240, 120, 60));
        }
        for builtin in BuiltinTheme::ALL {
            let theme = Theme::builtin(builtin, false);
            let palette = theme.palette();
            let ramp = theme.gradient(palette.accent2, palette.accent);
            for index in 0..10 {
                assert_eq!(ramp.step(index, 10), Color::Reset);
            }
        }
        let theme = Theme::builtin(BuiltinTheme::Paper, true);
        let palette = theme.palette();
        assert_eq!(
            theme.gradient(palette.accent2, palette.accent).at(0.5),
            Color::Rgb(80, 81, 166)
        );
    }
}
