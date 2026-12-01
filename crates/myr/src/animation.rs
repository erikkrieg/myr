use crate::{
    focus::PaneId,
    theme::{Role, Theme},
};
use ratatui::{
    buffer::Buffer,
    layout::Rect,
    style::{Color, Modifier, Style},
};
use std::time::{Duration, Instant};
use unicode_width::UnicodeWidthStr;

const DURATION: Duration = Duration::from_millis(270);

#[derive(Default)]
pub(crate) struct YankHighlight {
    current: Option<Yank>,
}
struct Yank {
    scope: String,
    region: (PaneId, Rect),
    segments: Vec<Segment>,
    deadline: Instant,
}
struct Segment {
    area: Rect,
    text: String,
}
impl YankHighlight {
    pub fn deadline(&self) -> Option<Instant> {
        self.current.as_ref().map(|yank| yank.deadline)
    }
    pub fn clear(&mut self) {
        self.current = None;
    }
    pub fn start(
        &mut self,
        scope: &str,
        region: (PaneId, Rect),
        regions: Option<Vec<Rect>>,
        buffer: &Buffer,
        now: Instant,
    ) {
        let mut segments = Vec::new();
        for area in regions.unwrap_or_else(|| vec![region.1]) {
            let area = area.intersection(region.1).intersection(buffer.area);
            for y in area.y..area.bottom() {
                let is_text = |x| buffer[(x, y)].symbol().chars().any(|c| !c.is_whitespace());
                let Some(left) = (area.x..area.right()).find(|x| is_text(*x)) else {
                    continue;
                };
                let last = (left..area.right()).rfind(|x| is_text(*x)).unwrap();
                let right =
                    (last + buffer[(last, y)].symbol().width().max(1) as u16).min(area.right());
                let area = Rect::new(left, y, right - left, 1);
                segments.push(Segment {
                    area,
                    text: text(buffer, area),
                });
            }
        }
        self.current = (!segments.is_empty()).then(|| Yank {
            scope: scope.into(),
            region,
            segments,
            deadline: now + DURATION,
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
        // Scrolling or replacing content must not highlight text that wasn't copied.
        if yank.scope != scope
            || region != Some(yank.region)
            || now >= yank.deadline
            || yank.segments.iter().any(|segment| {
                segment.area.intersection(buffer.area) != segment.area
                    || text(buffer, segment.area) != segment.text
            })
        {
            self.clear();
            return;
        }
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
        for segment in &yank.segments {
            buffer.set_style(segment.area, style);
        }
    }
}
fn text(buffer: &Buffer, area: Rect) -> String {
    (area.x..area.right())
        .map(|x| buffer[(x, area.y)].symbol())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    const PANE: PaneId = PaneId("tasks");
    fn frame() -> Buffer {
        Buffer::with_lines([
            "┌────────────┐",
            "│  alpha     │",
            "│  beta      │",
            "│            │",
            "└────────────┘",
        ])
    }
    #[test]
    fn yank_highlight_only_colors_copied_text_and_restores_at_deadline() {
        let now = Instant::now();
        let region = (PANE, Rect::new(1, 1, 12, 3));
        let baseline = frame();
        let theme = Theme::new(true);
        let mut effect = YankHighlight::default();
        effect.start(
            "home",
            region,
            Some(vec![Rect::new(1, 1, 12, 1)]),
            &baseline,
            now,
        );
        assert_eq!(effect.deadline(), Some(now + Duration::from_millis(270)));
        for ms in [0, 100, 269] {
            let mut buffer = frame();
            effect.render(
                &mut buffer,
                "home",
                Some(region),
                theme,
                now + Duration::from_millis(ms),
            );
            for y in 0..5 {
                for x in 0..14 {
                    assert_eq!(buffer[(x, y)].symbol(), baseline[(x, y)].symbol());
                    if y == 1 && (3..8).contains(&x) {
                        assert_eq!(buffer[(x, y)].bg, theme.style(Role::Accent).fg.unwrap());
                        assert_eq!(buffer[(x, y)].fg, theme.base_style().bg.unwrap());
                    } else {
                        assert_eq!(buffer[(x, y)], baseline[(x, y)]);
                    }
                }
            }
        }
        let mut buffer = frame();
        effect.render(&mut buffer, "home", Some(region), theme, now + DURATION);
        assert_eq!(buffer, baseline);
        assert_eq!(effect.deadline(), None);
    }
    #[test]
    fn yank_highlight_cancels_on_focus_resize_screen_or_content_changes() {
        let now = Instant::now();
        let region = (PANE, Rect::new(1, 1, 12, 3));
        for (scope, area) in [
            ("other", Some(region)),
            ("home", None),
            ("home", Some((PaneId("other"), region.1))),
            ("home", Some((PANE, Rect::new(1, 1, 10, 3)))),
        ] {
            let mut effect = YankHighlight::default();
            effect.start("home", region, None, &frame(), now);
            let mut buffer = frame();
            effect.render(&mut buffer, scope, area, Theme::new(true), now);
            assert_eq!(buffer, frame());
            assert!(effect.deadline().is_none());
        }
        let mut effect = YankHighlight::default();
        effect.start("home", region, None, &frame(), now);
        let mut buffer = frame();
        buffer[(3, 1)].set_symbol("X");
        let expected = buffer.clone();
        effect.render(&mut buffer, "home", Some(region), Theme::new(true), now);
        assert_eq!(buffer, expected);
        assert!(effect.deadline().is_none());
    }
    #[test]
    fn yank_highlight_handles_unicode_empty_hidden_regions_and_repeat() {
        let now = Instant::now();
        let baseline = Buffer::with_lines(["  界e\u{301}   ", "         "]);
        let region = (PANE, baseline.area);
        let mut effect = YankHighlight::default();
        for regions in [
            vec![],
            vec![Rect::new(0, 1, 9, 1)],
            vec![Rect::new(99, 99, 1, 1)],
        ] {
            effect.start("home", region, Some(regions), &baseline, now);
            assert!(effect.deadline().is_none());
        }
        effect.start("home", region, None, &baseline, now);
        effect.start(
            "home",
            region,
            None,
            &baseline,
            now + Duration::from_millis(100),
        );
        assert_eq!(effect.deadline(), Some(now + Duration::from_millis(370)));
        let mut buffer = baseline.clone();
        effect.render(
            &mut buffer,
            "home",
            Some(region),
            Theme::new(false),
            now + Duration::from_millis(270),
        );
        for x in 0..9 {
            assert_eq!(buffer[(x, 0)].symbol(), baseline[(x, 0)].symbol());
            assert_eq!(
                buffer[(x, 0)].bg,
                if (2..5).contains(&x) {
                    Color::White
                } else {
                    Color::Reset
                }
            );
        }
        effect.clear();
        assert!(effect.deadline().is_none());
    }
}
