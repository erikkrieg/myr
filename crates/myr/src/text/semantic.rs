use crate::theme::{Role, Theme};
use ratatui::{
    style::Style,
    text::{Line, Span},
};
use std::borrow::Cow;

#[derive(Clone, Debug)]
enum Roles {
    Uniform(Option<Role>),
    PerSpan(Vec<Option<Role>>),
}
impl Default for Roles {
    fn default() -> Self {
        Self::Uniform(None)
    }
}

/// Formatted content whose semantic colors are resolved only when drawn.
#[derive(Clone, Debug, Default)]
pub struct SemanticLine {
    line: Line<'static>,
    roles: Roles,
    override_style: Style,
    skip_search: bool,
}
impl From<Line<'static>> for SemanticLine {
    fn from(line: Line<'static>) -> Self {
        Self {
            line,
            ..Self::default()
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
            roles: Roles::PerSpan(roles),
            override_style: Style::default(),
            skip_search: false,
        }
    }
    /// Display this line without matching its text, for example a generated truncation notice.
    pub fn without_search(mut self) -> Self {
        self.skip_search = true;
        self
    }
    /// Append a span without resolving its role to a fixed palette.
    pub fn push(&mut self, span: Span<'static>, role: Role) {
        match &mut self.roles {
            Roles::Uniform(current) if self.line.spans.is_empty() => *current = Some(role),
            Roles::Uniform(current) => {
                let mut roles = vec![*current; self.line.spans.len()];
                roles.push(Some(role));
                self.roles = Roles::PerSpan(roles);
            }
            Roles::PerSpan(roles) => roles.push(Some(role)),
        }
        self.line.spans.push(span);
    }
    /// Replaces the roles of all current spans, preserving their text and styles.
    pub fn role(mut self, role: Role) -> Self {
        self.roles = Roles::Uniform(Some(role));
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
        for (i, span) in line.spans.iter_mut().enumerate() {
            let role = match &self.roles {
                Roles::Uniform(role) => *role,
                Roles::PerSpan(roles) => roles[i],
            };
            if let Some(role) = role {
                span.style = span.style.patch(theme.style(role));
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
    /// Whether a text search includes this line. Copying still includes all lines.
    fn searchable(&self) -> bool {
        true
    }
    /// Text and span boundaries for wrapping and search. Borrow the source if
    /// resolving the theme changes only its style.
    fn layout_line(&self, theme: Theme) -> Cow<'_, Line<'static>> {
        Cow::Owned(self.resolve(theme))
    }
    /// Returns a line ready to draw with `theme`. Fixed-style lines can return a clone.
    fn resolve(&self, theme: Theme) -> Line<'static>;
}
impl TextLine for SemanticLine {
    fn layout_line(&self, _: Theme) -> Cow<'_, Line<'static>> {
        Cow::Borrowed(&self.line)
    }
    fn searchable(&self) -> bool {
        !self.skip_search
    }
    fn resolve(&self, theme: Theme) -> Line<'static> {
        self.resolve(theme)
    }
}
impl TextLine for Line<'static> {
    fn layout_line(&self, _: Theme) -> Cow<'_, Line<'static>> {
        Cow::Borrowed(self)
    }
    fn resolve(&self, _: Theme) -> Line<'static> {
        self.clone()
    }
}
