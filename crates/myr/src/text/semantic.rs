use crate::theme::{Role, Theme};
use ratatui::{
    style::Style,
    text::{Line, Span},
};

/// Formatted content whose semantic colors are resolved only when drawn.
#[derive(Clone, Debug, Default)]
pub struct SemanticLine {
    line: Line<'static>,
    roles: Vec<Option<Role>>,
    override_style: Style,
}
impl From<Line<'static>> for SemanticLine {
    fn from(line: Line<'static>) -> Self {
        Self {
            roles: vec![None; line.spans.len()],
            line,
            override_style: Style::default(),
        }
    }
}
impl SemanticLine {
    /// Takes a line and assigns `role` to each span for resolution at draw time.
    pub fn new(line: impl Into<Line<'static>>, role: Role) -> Self {
        Self::from(line.into()).role(role)
    }
    /// Preserve per-span modifiers while resolving each span's semantic color.
    pub fn spans(spans: impl IntoIterator<Item = (Span<'static>, Role)>) -> Self {
        let (spans, roles): (Vec<_>, Vec<_>) = spans
            .into_iter()
            .map(|(span, role)| (span, Some(role)))
            .unzip();
        Self {
            line: Line::from(spans),
            roles,
            override_style: Style::default(),
        }
    }
    /// Append a span without resolving its role to a fixed palette.
    pub fn push(&mut self, span: Span<'static>, role: Role) {
        self.line.spans.push(span);
        self.roles.push(Some(role));
    }
    /// Replaces the roles of all current spans, preserving their text and styles.
    pub fn role(mut self, role: Role) -> Self {
        self.roles.fill(Some(role));
        self
    }
    /// Apply explicit overrides after semantic styles, for example removing bold.
    pub fn style(mut self, style: Style) -> Self {
        self.override_style = self.override_style.patch(style);
        self
    }
    /// Joins the span text into a new string without adding separators or styling.
    pub fn plain_text(&self) -> String {
        self.line.to_string()
    }
    /// Returns the line's display width in terminal cells.
    pub fn width(&self) -> usize {
        self.line.width()
    }
    /// Returns a copy with each span's theme role applied over its original style.
    /// Explicit overrides from `style` apply last.
    pub fn resolve(&self, theme: Theme) -> Line<'static> {
        let mut line = self.line.clone();
        for (span, role) in line.spans.iter_mut().zip(&self.roles) {
            if let Some(role) = role {
                span.style = span.style.patch(theme.style(*role));
            }
            span.style = span.style.patch(self.override_style);
        }
        line
    }
}

impl std::fmt::Display for SemanticLine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Display::fmt(&self.line, f)
    }
}

/// Borrowed text that can be drawn with the current palette without reformatting data.
pub trait TextLine: std::fmt::Display {
    /// Returns a line ready to draw with `theme`. Fixed-style lines can return a clone.
    fn resolve(&self, theme: Theme) -> Line<'static>;
}
impl TextLine for SemanticLine {
    fn resolve(&self, theme: Theme) -> Line<'static> {
        self.resolve(theme)
    }
}
impl TextLine for Line<'static> {
    fn resolve(&self, _: Theme) -> Line<'static> {
        self.clone()
    }
}
