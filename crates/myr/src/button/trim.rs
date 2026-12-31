use super::face::{ButtonIcon, Face};
use crate::graphics::{Graphic, Image, Rgb, Surface};
use ratatui::{Frame, layout::Rect, style::Color, text::Line};

#[derive(Default)]
pub(super) struct Trim(Option<Box<CachedTrim>>);

struct CachedTrim {
    key: (Face, Option<ButtonIcon>, u16, u16),
    strips: [Option<Image>; 4],
}

impl Trim {
    // Only draw pixels around the label. The text stays selectable in both modes.
    pub fn draw(
        &mut self,
        frame: &mut Frame,
        face: Face,
        area: Rect,
        icon: Option<ButtonIcon>,
        strips: &[(Rect, Line<'_>)],
    ) {
        let key = (face, icon, area.width, area.height);
        for (index, (rect, text)) in strips.iter().enumerate() {
            let edge = Graphic::new(text).image(|| {
                if self.0.as_ref().is_none_or(|cache| cache.key != key) {
                    self.0 = Some(Box::new(CachedTrim {
                        key,
                        strips: Default::default(),
                    }));
                }
                let image = &mut self.0.as_mut()?.strips[index];
                if image.is_none() {
                    *image = strip(face, icon, area, *rect);
                }
                image.clone()
            });
            frame.render_widget(edge, *rect);
        }
    }
}

fn rgb(color: Color) -> Option<Rgb> {
    match color {
        Color::Rgb(r, g, b) => Some([r, g, b]),
        _ => None,
    }
}

fn strip(face: Face, icon: Option<ButtonIcon>, area: Rect, rect: Rect) -> Option<Image> {
    let paper = rgb(face.paper)?;
    let fill = rgb(face.text.bg?)?;
    let accent = rgb(face.accent)?;
    let ink = rgb(face.key.fg?)?;
    let tall = area.height == 3;
    let width = f32::from(area.width);
    let half_height = f32::from(area.height);
    let left = f32::from(rect.x - area.x);
    let top = 2.0 * f32::from(rect.y - area.y);
    const CELL: u32 = 20;
    let coverage = |distance: f32| (0.5 - distance * CELL as f32).clamp(0.0, 1.0);
    let mut image = Image::from_fn(u32::from(rect.width) * CELL, 2 * CELL, |col, row| {
        let x = left + (col as f32 + 0.5) / CELL as f32;
        let y = top + (row as f32 + 0.5) / CELL as f32 - half_height;
        let dx = (1.0 - x.min(width - x)).max(0.0);
        let distance = if tall {
            dx.hypot((y.abs() - 0.95).max(0.0)) - 0.70
        } else {
            dx.hypot(y) - 1.0
        };
        let base = if tall && face.focused {
            let ring = blend(paper, accent, coverage((distance - 0.22).abs() - 0.045));
            blend(ring, fill, coverage(distance))
        } else {
            let body = blend(paper, fill, coverage(distance));
            if tall {
                blend(body, accent, coverage(distance.abs() - 0.06))
            } else {
                body
            }
        };
        if let Some(icon) = icon
            && left == 0.0
            && rect.y == area.y + area.height / 2
        {
            let center = if tall { 2.5 } else { 1.5 };
            let scale = if tall { 1.4 } else { 1.0 };
            let mark = icon_distance(icon, (x - center) / scale, y / scale);
            blend(base, ink, coverage(mark * scale))
        } else {
            base
        }
    })?;
    image.surface = Surface::TwoTone(paper, fill);
    Some(image)
}

fn blend(a: Rgb, b: Rgb, t: f32) -> Rgb {
    std::array::from_fn(|i| (a[i] as f32 * (1.0 - t) + b[i] as f32 * t).round() as u8)
}

fn icon_distance(icon: ButtonIcon, x: f32, y: f32) -> f32 {
    match icon {
        ButtonIcon::Add => (x.abs().min(y.abs()) - 0.085).max(x.abs().max(y.abs()) - 0.525),
        ButtonIcon::Check => {
            let stroke = |ax: f32, ay: f32, bx: f32, by: f32| {
                let (vx, vy) = (bx - ax, by - ay);
                let (dx, dy) = (x - ax, y - ay);
                let t = ((dx * vx + dy * vy) / (vx * vx + vy * vy)).clamp(0.0, 1.0);
                (dx - t * vx).hypot(dy - t * vy)
            };
            stroke(-0.5, 0.0, -0.15, 0.35).min(stroke(-0.15, 0.35, 0.5, -0.35)) - 0.09
        }
        ButtonIcon::Edit => {
            let along = (x - y) * std::f32::consts::FRAC_1_SQRT_2;
            let across = (x + y).abs() * std::f32::consts::FRAC_1_SQRT_2;
            (across - 0.165)
                .max(across - along - 0.70)
                .max(along - 0.60)
                .max(0.05 - (along - 0.35).abs())
        }
    }
}
