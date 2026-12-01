use crate::{
    focus::PaneId,
    theme::{Role, Theme},
};
use ratatui::{
    buffer::Buffer,
    layout::Rect,
    style::{Color, Modifier, Style},
    widgets::{Block, Borders, Widget},
};
use std::time::{Duration, Instant};

const PHASE: Duration = Duration::from_millis(120);
const DURATION: Duration = Duration::from_millis(270);

#[derive(Default)]
pub(crate) struct YankAnimation {
    current: Option<Yank>,
}
struct Yank {
    scope: String,
    pane: PaneId,
    area: Rect,
    started: Instant,
}
impl YankAnimation {
    pub fn active(&self) -> bool {
        self.current.is_some()
    }
    pub fn clear(&mut self) {
        self.current = None;
    }
    pub fn start(&mut self, scope: &str, pane: PaneId, area: Rect, now: Instant) {
        self.current = (!area.is_empty()).then(|| Yank {
            scope: scope.into(),
            pane,
            area,
            started: now,
        });
    }
    pub fn render(
        &mut self,
        buffer: &mut Buffer,
        scope: &str,
        region: Option<(PaneId, Rect)>,
        theme: Theme,
        now: Instant,
    ) {
        let Some(yank) = &self.current else {
            return;
        };
        let elapsed = now.saturating_duration_since(yank.started);
        // A changed screen, focus, or geometry must never animate the replacement pane.
        if yank.scope != scope || region != Some((yank.pane, yank.area)) || elapsed >= DURATION {
            self.clear();
            return;
        }
        let expanding = elapsed >= PHASE;
        let phase_elapsed = if expanding { elapsed - PHASE } else { elapsed };
        let progress = (phase_elapsed.as_secs_f64() / PHASE.as_secs_f64()).min(1.0);
        let eased = progress * progress;
        let scale = if expanding { eased } else { 1.0 - eased };
        let area = centered(yank.area, scale).intersection(buffer.area);
        if expanding {
            let style = if theme.color {
                Style::default()
                    .fg(theme.base_style().bg.unwrap_or(Color::Reset))
                    .bg(theme.style(Role::Accent).fg.unwrap_or(Color::Reset))
            } else {
                Style::default().fg(Color::Black).bg(Color::White)
            }
            .remove_modifier(
                Modifier::DIM
                    | Modifier::REVERSED
                    | Modifier::HIDDEN
                    | Modifier::SLOW_BLINK
                    | Modifier::RAPID_BLINK,
            );
            buffer.set_style(area, style);
        } else {
            let style = theme.style(Role::Accent);
            if area.width > 1 && area.height > 1 {
                Block::default()
                    .borders(Borders::ALL)
                    .border_style(style)
                    .render(area, buffer);
            } else {
                for y in area.y..area.bottom() {
                    for x in area.x..area.right() {
                        buffer[(x, y)]
                            .set_symbol(if area.width == 1 { "│" } else { "─" })
                            .set_style(style);
                    }
                }
            }
        }
    }
}
fn centered(area: Rect, scale: f64) -> Rect {
    let width = ((f64::from(area.width) * scale).round() as u16).clamp(1, area.width);
    let height = ((f64::from(area.height) * scale).round() as u16).clamp(1, area.height);
    Rect::new(
        area.x + (area.width - width) / 2,
        area.y + (area.height - height) / 2,
        width,
        height,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    const PANE: PaneId = PaneId("tasks");
    fn frame() -> Buffer {
        Buffer::with_lines(["...................."; 12])
    }
    #[test]
    fn yank_contracts_then_fills_without_touching_neighbors_and_finishes() {
        let mut effect = YankAnimation::default();
        let now = Instant::now();
        let pane = Rect::new(2, 2, 16, 8);
        let region = Some((PANE, pane));
        let theme = Theme::new(true);
        effect.start("home", PANE, pane, now);
        let mut buffer = frame();
        effect.render(
            &mut buffer,
            "home",
            region,
            theme,
            now + Duration::from_millis(60),
        );
        assert_eq!(buffer[(4, 3)].symbol(), "┌");
        assert_eq!(buffer[(15, 8)].symbol(), "┘");
        assert_eq!(buffer[(2, 2)].symbol(), ".");
        assert_eq!(buffer[(8, 5)].symbol(), ".");
        let mut buffer = frame();
        effect.render(
            &mut buffer,
            "home",
            region,
            theme,
            now + Duration::from_millis(180),
        );
        for y in 0..12 {
            for x in 0..20 {
                let cell = &buffer[(x, y)];
                assert_eq!(cell.symbol(), ".");
                if (8..12).contains(&x) && (5..7).contains(&y) {
                    assert_eq!(cell.bg, theme.style(Role::Accent).fg.unwrap());
                } else {
                    assert_eq!(cell.bg, Color::Reset);
                }
            }
        }
        let mut buffer = frame();
        effect.render(&mut buffer, "home", region, theme, now + PHASE * 2);
        assert_eq!(buffer[(2, 2)].bg, theme.style(Role::Accent).fg.unwrap());
        assert_eq!(buffer[(17, 9)].bg, theme.style(Role::Accent).fg.unwrap());
        let mut buffer = frame();
        effect.render(&mut buffer, "home", region, theme, now + DURATION);
        assert_eq!(buffer, frame());
        assert!(!effect.active());
    }
    #[test]
    fn yank_cancels_on_focus_visit_resize_or_disable_and_restarts_on_repeat() {
        let now = Instant::now();
        let pane = Rect::new(2, 2, 16, 8);
        let mut effect = YankAnimation::default();
        for (scope, region) in [
            ("other", Some((PANE, pane))),
            ("home", None),
            ("home", Some((PaneId("other"), pane))),
            ("home", Some((PANE, Rect::new(1, 1, 16, 8)))),
        ] {
            effect.start("home", PANE, pane, now);
            let mut buffer = frame();
            effect.render(&mut buffer, scope, region, Theme::new(true), now);
            assert_eq!(buffer, frame());
            assert!(!effect.active());
        }
        effect.start("home", PANE, pane, now);
        effect.clear();
        assert!(!effect.active());
        effect.start("home", PANE, pane, now);
        effect.start("home", PANE, pane, now + PHASE);
        let mut buffer = frame();
        effect.render(
            &mut buffer,
            "home",
            Some((PANE, pane)),
            Theme::new(true),
            now + PHASE,
        );
        assert_eq!(buffer[(2, 2)].symbol(), "┌");
    }
    #[test]
    fn yank_handles_tiny_clipped_and_monochrome_panes() {
        let now = Instant::now();
        for area in [
            Rect::new(0, 0, 0, 0),
            Rect::new(0, 0, 1, 1),
            Rect::new(0, 0, 1, 8),
            Rect::new(0, 0, 16, 1),
            Rect::new(18, 10, 16, 8),
        ] {
            let mut effect = YankAnimation::default();
            effect.start("home", PANE, area, now);
            for ms in [0, 119, 120, 180, 239, 240, 270] {
                let mut buffer = frame();
                effect.render(
                    &mut buffer,
                    "home",
                    Some((PANE, area)),
                    Theme::new(false),
                    now + Duration::from_millis(ms),
                );
                if ms == 180 && area == Rect::new(0, 0, 1, 1) {
                    assert_eq!(buffer[(0, 0)].bg, Color::White);
                    assert_eq!(buffer[(0, 0)].fg, Color::Black);
                }
            }
            assert!(!effect.active());
        }
    }
}
