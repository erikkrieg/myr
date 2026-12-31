use super::Theme;
use crate::layout::FloatingOverlay;
use ratatui::{
    buffer::{Buffer, Cell},
    layout::Rect,
    style::{Color, Modifier},
};

impl Theme {
    pub(crate) fn floating_overlay(
        self,
        buffer: &mut Buffer,
        foreground: Rect,
        effect: FloatingOverlay,
    ) {
        let (target, alpha) = match effect {
            FloatingOverlay::Off | FloatingOverlay::Tint([_, _, _, 0]) => return,
            FloatingOverlay::Dim => (
                self.base_style().bg.unwrap_or(Color::Reset),
                FloatingOverlay::DEFAULT_ALPHA,
            ),
            FloatingOverlay::Tint([r, g, b, a]) => (Color::Rgb(r, g, b), a),
        };
        let foreground = foreground.intersection(buffer.area);
        if foreground.is_empty() || foreground == buffer.area {
            return;
        }
        let target = if self.color { target } else { Color::Reset };
        let blend = blend_pixels(target, alpha);
        let dim = |cell: &mut Cell| {
            let ink = if cell.modifier.contains(Modifier::REVERSED) {
                &mut cell.bg
            } else {
                &mut cell.fg
            };
            if matches!(target, Color::Rgb(..))
                && let Color::Rgb(r, g, b) = *ink
            {
                let [r, g, b] = blend([r, g, b]);
                *ink = Color::Rgb(r, g, b);
                if effect == FloatingOverlay::Dim {
                    cell.modifier.remove(Modifier::BOLD);
                }
                return;
            }
            // ANSI and default colors belong to the terminal, not an assumed palette.
            cell.modifier.remove(Modifier::BOLD);
            cell.modifier.insert(Modifier::DIM);
        };
        #[cfg(feature = "kitty")]
        crate::graphics::FrameImages::style_background(foreground, dim, &blend);
        for pos in buffer.area.positions() {
            if !foreground.contains(pos) {
                dim(&mut buffer[pos]);
            }
        }
    }
}

fn blend_pixels(target: Color, alpha: u8) -> impl Fn([u8; 3]) -> [u8; 3] {
    // Use the same lookup for terminal cells and Kitty pixels. With an unknown
    // terminal background, reduce pixel intensity like the DIM text attribute.
    let target = match target {
        Color::Rgb(r, g, b) => [r, g, b],
        _ => [0; 3],
    };
    let alpha = u16::from(alpha);
    let levels: [[u8; 3]; 256] = std::array::from_fn(|i| {
        target.map(|channel| {
            ((i as u16 * (255 - alpha) + u16::from(channel) * alpha + 127) / 255) as u8
        })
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

    #[test]
    fn graphics_follow_the_overlay_color_or_dim_their_own_intensity() {
        let pixel = [200, 100, 50];
        assert_eq!(
            blend_pixels(Color::Rgb(240, 240, 250), 153)(pixel),
            [224, 184, 170]
        );
        assert_eq!(blend_pixels(Color::Reset, 153)(pixel), [80, 40, 20]);
        assert_eq!(blend_pixels(Color::Indexed(10), 153)(pixel), [80, 40, 20]);
    }

    #[test]
    fn floating_tint_changes_only_visible_ink_behind_the_pane() {
        let theme = Theme::builtin(BuiltinTheme::Paper, true);
        let mut buffer = Buffer::with_lines(["behind", "dialog"]);
        buffer.set_style(
            buffer.area,
            Style::new()
                .fg(Color::Rgb(220, 140, 60))
                .bg(Color::Rgb(20, 20, 30))
                .bold()
                .underlined(),
        );
        buffer[(1, 0)].modifier.insert(Modifier::REVERSED);
        buffer[(2, 0)].bg = Color::Reset;
        buffer[(3, 0)].fg = Color::Indexed(4);
        let before = buffer.clone();
        let foreground = Rect::new(0, 1, 6, 1);
        for effect in [
            FloatingOverlay::Off,
            FloatingOverlay::Tint([20, 40, 100, 0]),
        ] {
            theme.floating_overlay(&mut buffer, foreground, effect);
            assert_eq!(buffer, before);
        }
        theme.floating_overlay(
            &mut buffer,
            foreground,
            FloatingOverlay::Tint([20, 40, 100, 102]),
        );
        assert_eq!(buffer[(0, 0)].fg, Color::Rgb(140, 100, 76));
        assert_eq!(buffer[(0, 0)].bg, before[(0, 0)].bg);
        assert_eq!(buffer[(0, 0)].modifier, before[(0, 0)].modifier);
        assert_eq!(buffer[(0, 0)].symbol(), "b");
        assert_eq!(buffer[(1, 0)].fg, before[(1, 0)].fg);
        assert_eq!(buffer[(1, 0)].bg, Color::Rgb(20, 28, 58));
        assert_eq!(buffer[(2, 0)].fg, Color::Rgb(140, 100, 76));
        assert_eq!(buffer[(2, 0)].bg, Color::Reset);
        assert_eq!(buffer[(3, 0)].bg, before[(3, 0)].bg);
        assert!(buffer[(3, 0)].modifier.contains(Modifier::DIM));
        assert_eq!(buffer[(0, 1)], before[(0, 1)]);
        theme.floating_overlay(
            &mut buffer,
            foreground,
            FloatingOverlay::Tint([10, 20, 30, 255]),
        );
        assert_eq!(buffer[(0, 0)].fg, Color::Rgb(10, 20, 30));
        assert_eq!(buffer[(0, 0)].bg, before[(0, 0)].bg);
        assert_eq!(buffer[(1, 0)].fg, before[(1, 0)].fg);
        assert_eq!(buffer[(1, 0)].bg, Color::Rgb(10, 20, 30));
        assert_eq!(buffer[(0, 1)], before[(0, 1)]);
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
            theme.floating_overlay(&mut buffer, foreground, FloatingOverlay::Dim);
            for y in 0..3 {
                for x in 0..7 {
                    assert_eq!(buffer[(x, y)].symbol(), before[(x, y)].symbol());
                    if foreground.contains((x, y).into()) {
                        assert_eq!(buffer[(x, y)], before[(x, y)]);
                    }
                }
            }
            assert_ne!(buffer[(0, 0)].fg, before[(0, 0)].fg);
            assert_eq!(buffer[(0, 0)].bg, before[(0, 0)].bg);
            assert!(!buffer[(0, 0)].modifier.contains(Modifier::BOLD));
            // Every draw starts with the original content; overlay does not accumulate.
            let first = buffer;
            let mut next = before.clone();
            theme.floating_overlay(&mut next, foreground, FloatingOverlay::Dim);
            assert_eq!(next, first);
            let mut invisible = before.clone();
            theme.floating_overlay(
                &mut invisible,
                Rect::new(99, 99, 2, 2),
                FloatingOverlay::Dim,
            );
            assert_eq!(invisible, before);
            theme.floating_overlay(&mut invisible, before.area, FloatingOverlay::Dim);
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
            theme.floating_overlay(&mut buffer, Rect::new(0, 1, 10, 1), FloatingOverlay::Dim);
            assert_eq!(buffer[(0, 0)].fg, Color::Green);
            assert_eq!(buffer[(0, 0)].bg, Color::Indexed(42));
            assert!(buffer[(0, 0)].modifier.contains(Modifier::DIM));
            assert!(!buffer[(0, 0)].modifier.contains(Modifier::BOLD));
            assert_eq!(buffer[(0, 1)], before[(0, 1)]);
        }
    }
}
