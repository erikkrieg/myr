use ratatui::{
    style::{Color, Modifier, Style},
    text::{Line, Span},
};

#[derive(Clone, Copy, Debug)]
pub enum Role {
    Text,
    Muted,
    Strong,
    Keybind,
    Accent,
    Positive,
    Negative,
    Warning,
    Chart,
    Busy,
    #[cfg(feature = "json5")]
    CodeKey,
    #[cfg(feature = "json5")]
    CodeString,
    #[cfg(feature = "json5")]
    CodeNumber,
    #[cfg(feature = "json5")]
    CodeLiteral,
}

#[derive(Clone, Copy, Debug)]
pub struct Theme {
    pub color: bool,
    pub focus_highlight: Style,
}
impl Theme {
    pub fn new(color: bool) -> Self {
        Self {
            color,
            focus_highlight: Style::default().bg(Color::Rgb(43, 39, 63)),
        }
    }
    pub fn style(self, role: Role) -> Style {
        let style = Style::default();
        match role {
            Role::Strong => style.bold(),
            Role::Keybind => style.fg(Color::Reset).bold().remove_modifier(Modifier::DIM),
            Role::Muted => style.dim(),
            Role::Accent if self.color => style.fg(Color::Magenta),
            Role::Positive if self.color => style.fg(Color::Green),
            Role::Negative if self.color => style.fg(Color::Red),
            Role::Warning if self.color => style.fg(Color::Yellow),
            Role::Chart | Role::Busy if self.color => style.fg(Color::Blue),
            #[cfg(feature = "json5")]
            Role::CodeKey if self.color => style.fg(Color::Cyan),
            #[cfg(feature = "json5")]
            Role::CodeString if self.color => style.fg(Color::Green),
            #[cfg(feature = "json5")]
            Role::CodeNumber if self.color => style.fg(Color::Yellow),
            #[cfg(feature = "json5")]
            Role::CodeLiteral if self.color => style.fg(Color::Magenta),
            #[cfg(feature = "json5")]
            Role::CodeKey | Role::CodeLiteral => style.bold(),
            _ => style,
        }
    }
    pub fn span(self, value: impl Into<String>, role: Role) -> Span<'static> {
        Span::styled(value.into(), self.style(role))
    }
    pub fn line(self, value: impl Into<String>, role: Role) -> Line<'static> {
        Line::from(self.span(value, role))
    }
    pub fn hint_line(self, hints: &[(&str, &str)]) -> Line<'static> {
        let mut spans = Vec::new();
        for (keys, description) in hints {
            if !spans.is_empty() {
                spans.push(self.span(" · ", Role::Muted));
            }
            spans.push(self.span(*keys, Role::Keybind));
            if !description.is_empty() {
                spans.push(self.span(format!(" {description}"), Role::Muted));
            }
        }
        Line::from(spans)
    }
    pub fn marked(self) -> Style {
        if self.color {
            self.style(Role::Accent)
        } else {
            Style::default().bold()
        }
    }
    pub fn cursor(self) -> Style {
        if self.color {
            return self.focus_highlight.fg(Color::Reset).bold();
        }
        Style::default()
            .fg(Color::Black)
            .bg(Color::White)
            .remove_modifier(Modifier::DIM | Modifier::REVERSED)
    }
    pub fn on_cursor(self, line: &mut Line<'_>) {
        for span in &mut line.spans {
            if self.color {
                let content = line.style.patch(span.style);
                span.style = self.cursor().patch(content);
                span.style.bg = self.cursor().bg;
                if content.add_modifier.contains(Modifier::DIM) {
                    span.style = span.style.remove_modifier(Modifier::BOLD);
                }
                continue;
            }
            let muted = line
                .style
                .patch(span.style)
                .add_modifier
                .contains(Modifier::DIM);
            span.style = span
                .style
                .bg(Color::White)
                .remove_modifier(Modifier::DIM | Modifier::REVERSED);
            span.style.fg = Some(if muted {
                Color::DarkGray
            } else {
                match span.style.fg {
                    None | Some(Color::Reset) => Color::Black,
                    Some(color) => color,
                }
            });
        }
        line.style = self.cursor();
    }
}
