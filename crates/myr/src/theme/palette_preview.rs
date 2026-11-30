use super::{Role, Theme, ThemeChoice, terminal_color};
use crate::{
    keys::Action,
    scroll::{ScrollState, wheel_delta},
    widget::Event,
};
use crossterm::event::{KeyCode, KeyEventKind, KeyModifiers};
use ratatui::{
    Frame,
    layout::{Position, Rect},
    style::Style,
    text::{Line, Span},
    widgets::Paragraph,
};

#[derive(Default)]
pub(super) struct PalettePreview {
    scroll: ScrollState,
    area: Rect,
    selected: Option<String>,
}

impl PalettePreview {
    fn columns(width: u16) -> usize {
        usize::from(width.saturating_sub(2) / 30).clamp(1, 2)
    }

    pub fn preferred_height(&self, width: u16) -> u16 {
        2 + 16 / Self::columns(width) as u16
    }

    pub fn render(
        &mut self,
        frame: &mut Frame,
        area: Rect,
        choice: Option<&ThemeChoice>,
        theme: Theme,
    ) {
        self.area = area;
        let selected = choice.map(|c| c.name.as_str());
        if self.selected.as_deref() != selected {
            self.scroll = ScrollState::default();
            self.selected = selected.map(str::to_owned);
        }
        if area.height < 2 {
            return;
        }
        let body = Rect::new(area.x, area.y + 2, area.width, area.height - 2);
        let lines = match choice {
            Some(ThemeChoice {
                theme: Ok(selected),
                ..
            }) => {
                let entries = selected.palette().entries();
                let columns = Self::columns(body.width);
                let rows = entries.len() / columns;
                let width = usize::from(body.width.saturating_sub(2)) / columns;
                (0..rows)
                    .map(|row| {
                        let mut spans = Vec::new();
                        for column in 0..columns {
                            let (name, color) = entries[column * rows + row];
                            let swatch = if theme.color {
                                if matches!(name, "background" | "focus") {
                                    Span::styled("  ", Style::default().bg(terminal_color(color)))
                                } else {
                                    Span::styled("██", Style::default().fg(terminal_color(color)))
                                }
                            } else {
                                theme.span("--", Role::Muted)
                            };
                            let label = format!(" {name:<11} {color}");
                            let padding = width.saturating_sub(label.len() + 4);
                            spans.extend([
                                theme.span("[", Role::Muted),
                                swatch,
                                theme.span("]", Role::Muted),
                                theme.span(label, Role::Text),
                                Span::raw(" ".repeat(padding)),
                            ]);
                        }
                        Line::from(spans)
                    })
                    .collect()
            }
            Some(_) => vec![theme.line("Palette unavailable", Role::Muted)],
            None => vec![theme.line("No matching theme", Role::Muted)],
        };
        self.scroll.render_text(frame, body, lines, theme);
        let mut heading = theme.line("Palette", Role::Strong);
        if self.scroll.metrics().overflows() {
            heading
                .spans
                .extend(theme.hint_line(&[("PgUp/PgDn", "scroll")]).spans);
            heading.spans.insert(1, Span::raw(" · "));
        }
        frame.render_widget(
            Paragraph::new(heading),
            Rect::new(area.x, area.y + 1, area.width, 1),
        );
    }

    pub fn event(&mut self, event: &Event) -> bool {
        let direction = match event {
            Event::Action(Action::Custom("themePaletteDown"), _) => 1,
            Event::Action(Action::Custom("themePaletteUp"), _) => -1,
            Event::Key(key)
                if key.kind != KeyEventKind::Release && key.modifiers == KeyModifiers::NONE =>
            {
                match key.code {
                    KeyCode::PageDown => 1,
                    KeyCode::PageUp => -1,
                    _ => return false,
                }
            }
            Event::Mouse(mouse) if self.area.contains(Position::new(mouse.column, mouse.row)) => {
                if let Some(delta) = wheel_delta(*mouse) {
                    self.scroll.scroll(delta);
                    return true;
                }
                return false;
            }
            _ => return false,
        };
        self.scroll
            .scroll(direction * self.scroll.visible().max(1) as i32);
        true
    }
}
