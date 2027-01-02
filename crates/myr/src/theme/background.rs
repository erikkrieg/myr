use super::{Background, Color, Gradient, InterfaceStyle, Modifier, Style, Theme};
use crate::render::{Buffer, Frame, Rect};

impl Theme {
    /// Set the backdrop without changing the frame style or palette.
    pub fn with_background(mut self, background: Background) -> Self {
        self.backdrop = background;
        self
    }

    /// The selected background, including any live preview.
    pub fn background_style(self) -> Background {
        self.backdrop
    }

    pub(crate) fn custom_background(self) -> bool {
        if !self.color {
            return false;
        }
        match self.backdrop {
            Background::Gradient => true,
            #[cfg(feature = "kitty")]
            Background::Image => crate::graphics::FrameImages::has_background(),
            _ => false,
        }
    }

    pub(crate) fn draw_backdrop(self, frame: &mut Frame) {
        if self.interface == InterfaceStyle::Tiles || self.custom_background() {
            self.paint_gutter(frame, frame.area());
        } else {
            self.background(frame, frame.area());
        }
    }

    pub(crate) fn paint_gutter(self, frame: &mut Frame, area: Rect) {
        let base = self.base_style();
        let buffer = frame.buffer_mut();
        if self.backdrop == Background::Image && self.custom_background() {
            buffer.set_style(area, base.bg(Color::Reset));
            return;
        }
        let surface = match base.bg {
            Some(color @ Color::Rgb(..)) => color,
            _ if self.color => super::terminal_color(self.palette.focus),
            _ => Color::Reset,
        };
        let Some(shade) = darker_surface(surface) else {
            buffer.set_style(area, self.contrasting_band());
            return;
        };
        if self.backdrop == Background::Gradient {
            let tint = |accent| match super::terminal_color(accent) {
                color @ Color::Rgb(..) => Gradient::new(shade, color).at(0.16),
                _ => surface,
            };
            let stops = [
                tint(self.palette.accent3),
                shade,
                tint(self.palette.accent2),
            ];
            paint_gradient(buffer, area, base, stops);
        } else {
            buffer.set_style(area, base.bg(shade));
        }
    }

    pub(crate) fn contrasting_band(self) -> Style {
        let band = self.band();
        if band.bg == self.base_style().bg {
            band.add_modifier(Modifier::REVERSED)
        } else {
            band
        }
    }
}

fn paint_gradient(buffer: &mut Buffer, area: Rect, base: Style, [start, middle, end]: [Color; 3]) {
    let screen = buffer.area;
    let area = area.intersection(screen);
    let scale = 2.0 / f64::from(screen.width.saturating_sub(1).max(1));
    // Rex can extend the next column into its padding when an edge shade
    // occupies just one row. Pair screen rows and fold any odd row into the last pair.
    let bands = usize::from(screen.height / 2);
    for y in area.top()..area.bottom() {
        let band = usize::from((y - screen.y) / 2);
        let edge = |a, b| Gradient::new(a, b).step(band, bands);
        let left = Gradient::new(edge(start, end), middle);
        let right = Gradient::new(middle, edge(end, start));
        for x in area.left()..area.right() {
            let t = f64::from(x - screen.x) * scale;
            let color = if t < 1.0 {
                left.at(t)
            } else {
                right.at(t - 1.0)
            };
            buffer[(x, y)].set_style(base.bg(color));
        }
    }
}

pub(super) fn darker_surface(color: Color) -> Option<Color> {
    let Color::Rgb(r, g, b) = color else {
        return None;
    };
    // Remove a neutral component so the channel differences that give the
    // surface its hue survive. Limit the step on light themes.
    let peak = r.max(g).max(b);
    if peak == 0 {
        return None;
    }
    let depth = (peak / 3).clamp(1, 22);
    let [r, g, b] = if r.min(g).min(b) >= depth {
        [r, g, b].map(|channel| channel - depth)
    } else {
        // Scale saturated colors together rather than clipping individual channels.
        [r, g, b]
            .map(|channel| (u16::from(channel) * u16::from(peak - depth) / u16::from(peak)) as u8)
    };
    Some(Color::Rgb(r, g, b))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{pane::Pane, render::Surface, theme::BuiltinTheme};

    fn tiles(background: Background) -> Theme {
        Theme::builtin(BuiltinTheme::Lavender, true)
            .with_interface_style(InterfaceStyle::Tiles)
            .with_background(background)
    }

    #[test]
    fn dark_and_text_fallback_gutters_are_darker_than_their_panes() {
        for palette in BuiltinTheme::ALL {
            let theme = Theme::builtin(palette, true);
            let Some(Color::Rgb(r, g, b)) = theme.base_style().bg else {
                continue;
            };
            let mut surface = Surface::new(24, 12);
            let mut draw = |style| {
                let theme = theme
                    .with_interface_style(InterfaceStyle::Tiles)
                    .with_background(style);
                surface
                    .draw(|frame| {
                        theme.draw_backdrop(frame);
                        Pane::new("cpu").render(frame, Rect::new(0, 2, 24, 9), theme);
                    })
                    .clone()
            };
            let dark = draw(Background::Default);
            assert_eq!(dark, draw(Background::Image));
            let Color::Rgb(x, y, z) = dark[(0, 4)].bg else {
                panic!("expected RGB gutter")
            };
            assert!(x < r && y < g && z < b);
            assert_eq!(r - x, g - y, "{palette:?}");
            assert_eq!(g - y, b - z, "{palette:?}");
            assert_eq!(dark[(0, 4)].bg, dark[(1, 0)].bg);
            assert_eq!(dark[(2, 4)].bg, Color::Rgb(r, g, b));
        }
    }

    #[test]
    fn saturated_surfaces_keep_their_channel_ratios() {
        assert_eq!(
            darker_surface(Color::Rgb(0, 15, 30)),
            Some(Color::Rgb(0, 10, 20))
        );
        assert_eq!(darker_surface(Color::Rgb(0, 0, 0)), None);
    }

    #[test]
    fn terminal_gutters_use_the_palette_focus_without_recoloring_the_pane() {
        let mut palette = BuiltinTheme::Terminal.palette();
        palette.focus = super::super::ThemeColor::Rgb(30, 45, 60);
        let theme = Theme::from_palette(palette, true)
            .with_interface_style(InterfaceStyle::Tiles)
            .with_background(Background::Gradient);
        let mut surface = Surface::new(61, 8);
        let buffer = surface.draw(|frame| {
            theme.draw_backdrop(frame);
            Pane::new("cpu").render(frame, Rect::new(0, 1, 61, 7), theme);
        });
        assert_eq!(buffer[(0, 0)].bg, Color::Rgb(30, 45, 60));
        assert_eq!(buffer[(30, 0)].bg, Color::Rgb(10, 25, 40));
        assert_eq!(buffer[(30, 3)].bg, Color::Reset);
    }

    #[test]
    fn tiles_follow_the_active_base_and_gradient_accents() {
        let mut palette = BuiltinTheme::Lavender.palette();
        let mut surface = Surface::new(61, 8);
        let mut colors = |palette, background| {
            let theme = Theme::from_palette(palette, true)
                .with_interface_style(InterfaceStyle::Tiles)
                .with_background(background);
            let buffer = surface.draw(|frame| theme.draw_backdrop(frame));
            [0, 30, 60].map(|x| buffer[(x, 0)].bg)
        };
        assert_eq!(
            colors(palette, Background::Default),
            [Color::Rgb(13, 11, 23); 3]
        );
        let original = colors(palette, Background::Gradient);
        assert_eq!(original[1], Color::Rgb(13, 11, 23));
        palette.accent3 = super::super::ThemeColor::Rgb(255, 0, 0);
        let changed = colors(palette, Background::Gradient);
        assert_ne!(original[0], changed[0]);
        assert_eq!(original[1..], changed[1..]);
        palette.background = super::super::ThemeColor::Rgb(30, 41, 48);
        assert_eq!(
            colors(palette, Background::Default),
            [Color::Rgb(14, 25, 32); 3]
        );
        assert_ne!(colors(palette, Background::Gradient)[1], changed[1]);
    }

    #[test]
    fn screen_edges_continue_the_gutter_on_both_sides_without_moving_content() {
        let mut surface = Surface::new(60, 10);
        for backdrop in [Background::Default, Background::Gradient] {
            let theme = tiles(backdrop);
            let expected = surface.draw(|frame| theme.draw_backdrop(frame)).clone();
            let actual = surface.draw(|frame| {
                let area = frame.area();
                let pane = Pane::new("disks").focused(true).with_shortcut(Some('d'));
                let inside = pane.render(frame, area, theme);
                assert_eq!(inside, Rect::new(2, 1, 56, 8));
            });
            for y in 0..10 {
                for x in [0, 59] {
                    assert_eq!(actual[(x, y)].bg, expected[(x, y)].bg);
                }
            }
            for x in [1, 58] {
                assert_eq!(Some(actual[(x, 1)].bg), theme.base_style().bg);
            }
            assert_eq!(actual[(2, 0)].symbol(), "d");
            for x in 1..=3 {
                assert_eq!(
                    Some(actual[(x, 0)].bg),
                    theme.inverse(super::super::Role::Accent2).bg
                );
            }
        }
    }

    #[test]
    fn gradient_edges_never_leave_a_single_row_of_color_in_the_window_padding() {
        let theme = tiles(Background::Gradient);
        for height in [2, 3, 4, 15, 60, 61] {
            let mut surface = Surface::new(60, height);
            let buffer = surface.draw(|frame| {
                for y in 0..height {
                    theme.paint_gutter(frame, Rect::new(0, y, 60, 1));
                }
            });
            for x in [0, 59] {
                for y in 0..height {
                    let color = buffer[(x, y)].bg;
                    assert!(
                        (y > 0 && buffer[(x, y - 1)].bg == color)
                            || (y + 1 < height && buffer[(x, y + 1)].bg == color),
                        "isolated color at ({x}, {y}) on a {height}-row screen"
                    );
                }
            }
        }
    }

    #[test]
    fn gradient_stays_continuous_around_panes_until_the_solid_footer() {
        let theme = tiles(Background::Gradient);
        let mut surface = Surface::new(60, 16);
        let background = surface.draw(|frame| theme.draw_backdrop(frame)).clone();
        assert_ne!(background[(1, 0)].bg, background[(58, 0)].bg);
        assert_ne!(background[(1, 0)].bg, background[(1, 15)].bg);
        let buffer = surface.draw(|frame| {
            let screen = frame.area();
            theme.draw_header(frame, screen, &"Monitor".into());
            theme.draw_footer(frame, screen, &"Ready".into());
            for x in [0, 30] {
                Pane::new("cpu").render(frame, Rect::new(x, 1, 30, 14), theme);
            }
        });
        for y in 0..15 {
            for x in 0..60 {
                if [0, 29, 30, 59].contains(&x) || [0, 14].contains(&y) {
                    assert_eq!(buffer[(x, y)].bg, background[(x, y)].bg, "({x}, {y})");
                } else if y > 1 {
                    assert_eq!(Some(buffer[(x, y)].bg), theme.base_style().bg);
                }
            }
        }
        let gutter = darker_surface(theme.base_style().bg.unwrap()).unwrap();
        for x in 0..60 {
            assert_eq!(buffer[(x, 15)].bg, gutter);
        }
    }

    #[cfg(feature = "kitty")]
    #[test]
    fn images_show_behind_all_frame_styles_without_bleeding_through_panes() {
        use crate::graphics::{FrameImages, Wallpaper};
        let mut surface = Surface::new(32, 12);
        let _images = FrameImages::begin(true);
        FrameImages::set_background(&Wallpaper::sample());
        for style in InterfaceStyle::ALL {
            for palette in [BuiltinTheme::Lavender, BuiltinTheme::Terminal] {
                let theme = Theme::builtin(palette, true)
                    .with_interface_style(style)
                    .with_background(Background::Image);
                let buffer = surface.draw(|frame| {
                    theme.draw_backdrop(frame);
                    Pane::new("cpu").render(frame, Rect::new(0, 2, 32, 9), theme);
                });
                let gutter = if style == InterfaceStyle::Ribbon {
                    31
                } else {
                    0
                };
                assert_eq!(buffer[(gutter, 5)].bg, Color::Reset, "{style:?}");
                assert_ne!(buffer[(5, 5)].bg, Color::Reset, "{style:?}");
            }
        }
    }

    #[cfg(feature = "kitty")]
    #[test]
    fn wallpaper_keeps_the_footer_opaque_and_the_gap_transparent() {
        use crate::graphics::{FrameImages, Wallpaper};
        let mut surface = Surface::new(32, 12);
        let _images = FrameImages::begin(true);
        FrameImages::set_background(&Wallpaper::sample());
        for palette in [BuiltinTheme::Lavender, BuiltinTheme::Terminal] {
            for style in InterfaceStyle::ALL {
                let theme = Theme::builtin(palette, true)
                    .with_interface_style(style)
                    .with_background(Background::Image);
                let buffer = surface.draw(|frame| {
                    theme.draw_backdrop(frame);
                    theme.draw_footer(frame, frame.area(), &"Ready".into());
                });
                let footer = buffer[(0, 11)].bg;
                assert_ne!(footer, Color::Reset, "{style:?} {palette:?}");
                for x in 0..32 {
                    assert_eq!(buffer[(x, 10)].bg, Color::Reset);
                    assert_eq!(buffer[(x, 11)].bg, footer);
                }
                assert_eq!(buffer[(0, 11)].symbol(), "R");
            }
        }
    }

    #[cfg(feature = "kitty")]
    #[test]
    fn wallpaper_is_visible_only_through_the_gutters() {
        use crate::graphics::FrameImages;
        let theme = tiles(Background::Image);
        let mut surface = Surface::new(32, 12);
        let _images = FrameImages::begin(true);
        FrameImages::set_background(&crate::graphics::Wallpaper::sample());
        let buffer = surface.draw(|frame| {
            theme.draw_backdrop(frame);
            Pane::new("cpu").render(frame, Rect::new(0, 2, 32, 9), theme);
        });
        assert!(FrameImages::has_background());
        for pos in [(0, 0), (8, 1), (31, 5), (0, 8), (9, 10), (15, 11)] {
            assert_eq!(buffer[pos].bg, Color::Reset);
        }
        assert_ne!(buffer[(4, 2)].bg, Color::Reset);
        assert_eq!(Some(buffer[(2, 5)].bg), theme.base_style().bg);
    }
}
