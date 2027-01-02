//! Shared semantic styles, portable theme palettes and theme-derived gradients.
//!
//! Widgets obtain the active [`Theme`] from their view on each draw. Use
//! [`Theme::style`] for text roles and [`Theme::gradient`] for visualizations;
//! both respect the theme's color setting.

mod background;
mod gradient;
mod interface;
pub use myr_layout::{Background, InterfaceStyle};
#[cfg(feature = "layout-config")]
mod overlay;
pub use gradient::Gradient;
mod palette_preview;
mod picker;
pub use myr_layout::theme::{BuiltinTheme, ContrastWarning, Palette, ThemeColor};
pub use picker::{
    THEMES, ThemeChoice, ThemePicker, ThemePickerResult, ThemeSelection, theme_action,
};
use ratatui::{
    style::{Color, Modifier, Style},
    text::{Line, Span},
};

/// The meaning of a text or accent style, resolved against the active theme.
///
/// `Strong` and `Keybind` add emphasis rather than introducing palette colors.
/// Surface and selection backgrounds use [`Theme::base_style`] and [`Theme::cursor`].
#[derive(Clone, Copy, Debug)]
pub enum Role {
    /// Normal content; inherits the foreground established by `Theme::base_style`.
    Text,
    /// Supporting text: the palette's muted color plus dim emphasis.
    Muted,
    /// Bold emphasis without a separate palette color; inherits the foreground.
    Strong,
    /// Keyboard tokens: bold palette text, clearing inherited dim emphasis.
    Keybind,
    /// Primary accent, also used for focused borders/titles, prompts and marked items.
    Accent,
    /// Second general-purpose accent; application-defined meaning.
    Accent2,
    /// Third general-purpose accent; application-defined meaning.
    Accent3,
    /// Fourth general-purpose accent; application-defined meaning.
    Accent4,
    /// Success states and positive values.
    Positive,
    /// Errors and negative values.
    Negative,
    /// Conditions that need attention.
    Warning,
    /// Loading and saving indicators.
    Busy,
    #[cfg(feature = "json5")]
    /// JSON5 property names; bold in monochrome. Requires the `json5` feature.
    CodeKey,
    #[cfg(feature = "json5")]
    /// JSON5 strings. Requires the `json5` feature.
    CodeString,
    #[cfg(feature = "json5")]
    /// JSON5 numbers. Requires the `json5` feature.
    CodeNumber,
    #[cfg(feature = "json5")]
    /// JSON5 literals; bold in monochrome. Requires the `json5` feature.
    CodeLiteral,
}

/// A palette and display settings for styling widgets by semantic role.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Theme {
    /// Enables palette colors. Monochrome output still uses text emphasis.
    pub color: bool,
    /// Base style for the cursor row in color mode. In Screen mode the
    /// selected pane uses this background until the user enters the pane.
    pub focus_highlight: Style,
    palette: Palette,
    interface: InterfaceStyle,
    backdrop: Background,
    pub(crate) gutter_below: bool,
}
impl Theme {
    /// Use `BuiltinTheme::Terminal`. Set `color` to `false` for monochrome output.
    pub fn new(color: bool) -> Self {
        Self::builtin(BuiltinTheme::Terminal, color)
    }
    /// Load a built-in palette. Pass `false` for `color` to keep only text emphasis.
    pub fn builtin(theme: BuiltinTheme, color: bool) -> Self {
        Self::from_palette(theme.palette(), color)
    }
    /// Raw palette values, including when color rendering is disabled.
    /// Use [`Self::style`] or [`Self::gradient`] when drawing to respect monochrome mode.
    pub fn palette(self) -> Palette {
        self.palette
    }
    /// Build a theme whose focus background comes from `palette.focus`.
    /// Set `color` to `false` to render in monochrome while keeping the palette available.
    pub fn from_palette(palette: Palette, color: bool) -> Self {
        Self {
            color,
            palette,
            interface: InterfaceStyle::Classic,
            backdrop: Background::Default,
            gutter_below: false,
            focus_highlight: Style::default().bg(terminal_color(palette.focus)),
        }
    }
    /// Apply before drawing screen chrome or custom widgets outside a pane.
    pub fn background(self, frame: &mut ratatui::Frame, area: ratatui::layout::Rect) {
        frame.buffer_mut().set_style(area, self.base_style());
    }
    /// Return the surface text and background colors, or terminal defaults in monochrome.
    pub fn base_style(self) -> Style {
        if self.color {
            let mut background = terminal_color(self.palette.background);
            let text = terminal_color(self.palette.text);
            // Kitty sees a reset background as transparent. Use the theme's focus
            // surface for opaque panes when the terminal owns the base color.
            if background == Color::Reset
                && self.backdrop == Background::Image
                && self.custom_background()
            {
                let focus = terminal_color(self.palette.focus);
                background = match focus {
                    Color::Reset => Color::Indexed(0),
                    _ => background::darker_surface(focus).unwrap_or(focus),
                };
            }
            Style::default().fg(text).bg(background)
        } else {
            Style::default().fg(Color::Reset).bg(Color::Reset)
        }
    }
    /// Derive a gradient from the active palette when drawing a custom widget.
    /// With color disabled, every sample uses the terminal's default color.
    pub fn gradient(self, start: ThemeColor, end: ThemeColor) -> Gradient {
        if self.color {
            Gradient::new(terminal_color(start), terminal_color(end))
        } else {
            Gradient::new(Color::Reset, Color::Reset)
        }
    }
    /// Resolve semantic emphasis and color without replacing the surface background.
    /// In monochrome, roles preserve bold/dim distinctions but omit palette colors.
    pub fn style(self, role: Role) -> Style {
        let style = Style::default();
        let palette = self.palette;
        match role {
            Role::Strong => style.bold(),
            Role::Keybind => style
                .fg(if self.color {
                    terminal_color(palette.text)
                } else {
                    Color::Reset
                })
                .bold()
                .remove_modifier(Modifier::DIM),
            Role::Muted if self.color && palette.muted != ThemeColor::Reset => {
                if self.interface == InterfaceStyle::Classic {
                    style.fg(terminal_color(palette.muted)).dim()
                } else {
                    style.fg(self.gradient(palette.background, palette.muted).at(0.9))
                }
            }
            Role::Muted => style.dim(),
            Role::Accent if self.color => style.fg(terminal_color(palette.accent)),
            Role::Accent2 if self.color => style.fg(terminal_color(palette.accent2)),
            Role::Accent3 if self.color => style.fg(terminal_color(palette.accent3)),
            Role::Accent4 if self.color => style.fg(terminal_color(palette.accent4)),
            Role::Positive if self.color => style.fg(terminal_color(palette.positive)),
            Role::Negative if self.color => style.fg(terminal_color(palette.negative)),
            Role::Warning if self.color => style.fg(terminal_color(palette.warning)),
            Role::Busy if self.color => style.fg(terminal_color(palette.busy)),
            #[cfg(feature = "json5")]
            Role::CodeKey if self.color => style.fg(terminal_color(palette.code_key)),
            #[cfg(feature = "json5")]
            Role::CodeString if self.color => style.fg(terminal_color(palette.code_string)),
            #[cfg(feature = "json5")]
            Role::CodeNumber if self.color => style.fg(terminal_color(palette.code_number)),
            #[cfg(feature = "json5")]
            Role::CodeLiteral if self.color => style.fg(terminal_color(palette.code_literal)),
            #[cfg(feature = "json5")]
            Role::CodeKey | Role::CodeLiteral => style.bold(),
            _ => style,
        }
    }
    /// Create an owned span styled for `role` to combine with other spans in a line.
    pub fn span(self, value: impl Into<String>, role: Role) -> Span<'static> {
        Span::styled(value.into(), self.style(role))
    }
    /// Create an owned line with one span styled for `role`.
    pub fn line(self, value: impl Into<String>, role: Role) -> Line<'static> {
        Line::from(self.span(value, role))
    }
    /// Separate `(keys, description)` pairs with middle dots. Omit the description
    /// by passing an empty string.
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
    /// Return the accent style for a selection mark, or bold text in monochrome.
    pub fn marked(self) -> Style {
        if self.color {
            self.style(Role::Accent)
        } else {
            Style::default().bold()
        }
    }
    /// Return the focused row style, using bold text on the focus background in color
    /// and reverse video in monochrome.
    pub fn cursor(self) -> Style {
        if self.color {
            return self
                .focus_highlight
                .fg(terminal_color(self.palette.text))
                .bold();
        }
        // Explicit colors become SGR resets under NO_COLOR, cancelling attributes.
        self.base_style()
            .add_modifier(Modifier::REVERSED)
            .remove_modifier(Modifier::DIM)
    }
    pub(crate) fn marked_row(self) -> Style {
        if !self.color {
            return self.cursor();
        }
        Style::default()
            .fg(terminal_color(self.palette.accent))
            .bg(self.cursor().bg.unwrap_or(Color::Reset))
            .remove_modifier(Modifier::DIM | Modifier::REVERSED)
    }
    /// Apply selection colors to every span, overriding semantic foregrounds.
    pub fn on_marked(self, line: &mut Line<'_>) {
        let style = self.marked_row();
        line.style = line.style.patch(style);
        for span in &mut line.spans {
            span.style = span.style.patch(style);
        }
    }
    /// Highlight the line and its spans in place. Dim text stays dim, and color mode
    /// preserves each span's foreground over the focus background.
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
            span.style = span.style.patch(self.cursor());
            if muted {
                span.style = span.style.add_modifier(Modifier::DIM);
            }
        }
        line.style = self.cursor();
    }
}

fn terminal_color(color: ThemeColor) -> Color {
    match color {
        ThemeColor::Reset => Color::Reset,
        ThemeColor::Rgb(r, g, b) => Color::Rgb(r, g, b),
        ThemeColor::Indexed(index) => Color::Indexed(index),
        ThemeColor::Ansi(index) => [
            Color::Black,
            Color::Red,
            Color::Green,
            Color::Yellow,
            Color::Blue,
            Color::Magenta,
            Color::Cyan,
            Color::Gray,
            Color::DarkGray,
            Color::LightRed,
            Color::LightGreen,
            Color::LightYellow,
            Color::LightBlue,
            Color::LightMagenta,
            Color::LightCyan,
            Color::White,
        ]
        .get(usize::from(index))
        .copied()
        .unwrap_or(Color::Indexed(index)),
    }
}

pub(crate) fn load_source(
    source: &myr_layout::theme::ThemeSource,
) -> Result<Palette, crate::layout::Error> {
    match source {
        myr_layout::theme::ThemeSource::Palette(palette) => Ok(*palette),
        myr_layout::theme::ThemeSource::File(file) => {
            #[cfg(feature = "layout-config")]
            {
                let _ = file;
                myr_language::themes::load(source)
            }
            #[cfg(not(feature = "layout-config"))]
            {
                Err(crate::layout::Error::new(
                    &file.source,
                    "Theme files require the layout-config feature",
                ))
            }
        }
    }
}
