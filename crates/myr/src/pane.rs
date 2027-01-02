mod access;
mod chooser;
mod chrome;
pub use access::{pane_chooser, panes_action};
pub use chooser::{PANE_CHOOSER, PaneChooser};
pub(crate) use chrome::prepare_bottom_edge;
mod host;
pub(crate) mod overlays;
mod render;
mod routing;
pub use host::PaneHost;
pub use render::{PaneFrame, PaneRender};

use crate::{
    focus::Context,
    input::TextInput,
    keys::{Action, Binding, Keymap},
    pane_hotkeys::PaneDefinition,
    theme::{InterfaceStyle, Role, Theme},
};
use ratatui::{
    Frame,
    layout::{Margin, Rect},
    style::Color,
    text::{Line, Span, Text},
    widgets::{Block, Borders, Clear, Padding, Paragraph, Wrap},
};

/// Positions a pane or overlay within a parent rectangle in terminal cells.
#[derive(Clone, Copy, Debug)]
pub enum Placement {
    /// Use the entire parent rectangle.
    Fill,
    /// Center a rectangle of `width` columns and `height` rows, shrinking it as needed
    /// to leave at least one cell on each side.
    Center {
        /// Requested width in terminal columns.
        width: u16,
        /// Requested height in terminal rows.
        height: u16,
    },
    /// Use the full width and up to `height` rows along the bottom edge.
    Bottom {
        /// Maximum number of rows to reserve along the bottom.
        height: u16,
    },
}
impl Placement {
    /// Returns the bounds in `parent` coordinates, shrinking the requested size to fit.
    /// A centered area is empty if either parent dimension is two cells or less.
    pub fn area(self, parent: Rect) -> Rect {
        match self {
            Self::Fill => parent,
            Self::Center { width, height } => {
                let width = width.min(parent.width.saturating_sub(2));
                let height = height.min(parent.height.saturating_sub(2));
                Rect::new(
                    parent.x + (parent.width - width) / 2,
                    parent.y + (parent.height - height) / 2,
                    width,
                    height,
                )
            }
            Self::Bottom { height } => Rect::new(
                parent.x,
                parent.bottom().saturating_sub(height.min(parent.height)),
                parent.width,
                height.min(parent.height),
            ),
        }
    }
}

/// Geometry and focus supplied by the screen hosting a configured pane.
#[derive(Clone, Copy)]
pub struct Presentation {
    /// Outer pane bounds in terminal cells, including any border.
    pub area: Rect,
    /// Full frame bounds, including any application headers and footers.
    pub screen: Rect,
    /// Whether this pane is selected, including during screen navigation.
    pub focused: bool,
    /// Whether the user has entered the focused pane to interact with its widget.
    pub active: bool,
    /// Styles for the pane and its content in this frame.
    pub theme: Theme,
}
impl Presentation {
    /// Builds a pane that borrows the configured title and uses the configured border.
    /// Carries over the focus and activation state for this frame.
    pub fn pane(self, settings: &crate::layout::PaneSettings) -> Pane<'_> {
        self.style(Pane::new(&settings.title.value), settings)
    }

    /// Use the configured title and border, preserving the definition's
    /// shortcut highlight only when the title still contains its exact key.
    pub fn pane_with<'a>(
        self,
        settings: &'a crate::layout::PaneSettings,
        definition: PaneDefinition,
    ) -> Pane<'a> {
        self.style(
            Pane::from_definition(definition).with_title(&settings.title.value),
            settings,
        )
    }

    fn style<'a>(self, pane: Pane<'a>, settings: &crate::layout::PaneSettings) -> Pane<'a> {
        let mut pane = pane.focused(self.focused).active(self.active);
        pane.bordered = settings.border.value;
        pane
    }
}

/// Bottom-anchored pane content; its wrapped height is excluded from the returned body.
#[derive(Clone)]
pub struct Footer<'a> {
    content: Text<'a>,
}
impl<'a> Footer<'a> {
    /// Creates a footer from plain or styled text. Wrapping depends on the width at draw time.
    pub fn new(content: impl Into<Text<'a>>) -> Self {
        Self {
            content: content.into(),
        }
    }
    /// Draws the wrapped footer at the bottom of `area` and returns the space above it.
    /// The returned height is zero when the footer needs all available rows.
    pub fn render(self, frame: &mut Frame, area: Rect) -> Rect {
        self.render_styled(frame, area, Default::default())
    }
    fn render_styled(self, frame: &mut Frame, area: Rect, style: ratatui::style::Style) -> Rect {
        if area.is_empty() {
            return area;
        }
        let paragraph = Paragraph::new(self.content).wrap(Wrap { trim: false });
        let height = paragraph
            .line_count(area.width)
            .min(usize::from(area.height)) as u16;
        let body = Rect {
            height: area.height - height,
            ..area
        };
        let footer = Rect::new(area.x, body.bottom(), area.width, height);
        frame.render_widget(Clear, footer);
        frame.render_widget(paragraph.style(style), footer);
        body
    }
}

/// A titled region with optional controls, footer, and widget.
/// Use `render` to get an area for custom drawing or `with_widget` to attach content.
pub struct Pane<'a, W = ()> {
    /// The owned or borrowed widget, or `()` until one is attached.
    pub widget: W,
    title: &'a str,
    shortcut_index: Option<usize>,
    pub(crate) section: Option<usize>,
    title_right: Option<Line<'a>>,
    summary: Option<Line<'a>>,
    /// Optional single line above the widget body.
    pub controls: Option<Line<'a>>,
    /// Optional wrapped text anchored below the widget body.
    pub footer: Option<Footer<'a>>,
    /// Whether to draw a border and add horizontal padding. Defaults to `true`.
    pub bordered: bool,
    /// Whether the pane is selected. Defaults to `false`.
    pub focused: bool,
    /// Whether the widget receives focus and events when the pane is selected.
    /// Defaults to `None`, which follows `focused`. Use `Some(false)` for pane navigation.
    pub active: Option<bool>,
}
impl<'a> Pane<'a> {
    /// Creates a bordered, unfocused pane that borrows `title` and has no widget.
    pub fn new(title: &'a str) -> Self {
        Self {
            widget: (),
            title,
            shortcut_index: None,
            section: None,
            title_right: None,
            summary: None,
            controls: None,
            footer: None,
            bordered: true,
            focused: false,
            active: None,
        }
    }
    /// Uses a static pane definition's title and highlights its optional shortcut.
    pub fn from_definition(definition: PaneDefinition) -> Self {
        Self {
            shortcut_index: definition.shortcut_index(),
            ..Self::new(definition.title())
        }
    }
    /// Borrows the runtime title and highlights the shortcut validated by `metadata`.
    pub fn from_metadata(metadata: &'a crate::pane_hotkeys::PaneMetadata<'_>) -> Self {
        Self {
            shortcut_index: metadata.shortcut_index(),
            ..Self::new(metadata.title())
        }
    }
    /// Replaces the borrowed title. The shortcut highlight moves to the first exact
    /// match in the new title or disappears if the character is absent.
    pub fn with_title(mut self, title: &'a str) -> Self {
        let key = self
            .shortcut_index
            .and_then(|index| self.title.as_bytes().get(index).copied().map(char::from));
        self.title = title;
        self.with_shortcut(key)
    }
    pub(crate) fn with_shortcut(mut self, key: Option<char>) -> Self {
        self.shortcut_index = key.and_then(|key| self.title.find(key));
        self
    }
    /// Sets whether the pane appears selected. A selected pane accepts widget input
    /// unless `active` is `Some(false)`.
    pub fn focused(mut self, focused: bool) -> Self {
        self.focused = focused;
        self
    }
    /// Keep the selected border while disabling the widget cursor in screen navigation.
    pub fn active(mut self, active: bool) -> Self {
        self.active = Some(active);
        self
    }
    /// Adds a right-aligned title clipped to fit. A nonempty left title limits it
    /// to half the available title width.
    pub fn title_right(mut self, content: impl Into<Line<'a>>) -> Self {
        self.title_right = Some(content.into());
        self
    }
    /// Adds secondary, non-interactive context such as a filename or row count.
    /// Its position follows the interface style. An explicit right title wins.
    pub fn summary(mut self, content: impl Into<Line<'a>>) -> Self {
        self.summary = Some(content.into());
        self
    }
    /// Reserves the first available interior row for `controls`.
    pub fn controls(mut self, controls: Line<'a>) -> Self {
        self.controls = Some(controls);
        self
    }
    /// Returns the row available to [`Self::controls`] so callers can fit
    /// a line and locate its mouse targets before drawing the pane.
    pub fn controls_area(&self, area: Rect) -> Rect {
        let mut block = self.frame_block();
        if !self.bordered && (!self.title.is_empty() || self.right_title(area).is_some()) {
            block = block.title(self.title);
        }
        let inner = block.inner(area);
        Rect {
            height: inner.height.min(1),
            ..inner
        }
    }
    /// Reserves space below the body for the footer after wrapping it to fit.
    pub fn footer(mut self, footer: Footer<'a>) -> Self {
        self.footer = Some(footer);
        self
    }
    /// Removes the border and horizontal padding while keeping the titles.
    pub fn borderless(mut self) -> Self {
        self.bordered = false;
        self
    }
    fn frame_block(&self) -> Block<'a> {
        if self.bordered {
            Block::default()
                .borders(Borders::ALL)
                .padding(Padding::horizontal(1))
        } else {
            Block::default()
        }
    }
    fn right_title(&self, area: Rect) -> Option<Line<'a>> {
        let title_width = usize::from(area.width.saturating_sub(if self.bordered { 2 } else { 0 }));
        self.title_right
            .as_ref()
            .map(|line| {
                let budget = if self.title.is_empty() {
                    title_width
                } else {
                    title_width.saturating_sub(2).min(title_width / 2)
                };
                let content = crate::table::clip(line, budget.saturating_sub(2));
                let mut spans = vec![Span::raw(" ")];
                spans.extend(content.spans);
                spans.push(Span::raw(" "));
                Line::from(spans).style(content.style).right_aligned()
            })
            .filter(|line| line.width() <= title_width)
    }
    /// Hit region for the rendered, clipped right title, including its surrounding spaces.
    pub fn title_right_area(&self, area: Rect) -> Option<Rect> {
        let width = self.right_title(area)?.width() as u16;
        if area.height == 0 || width == 0 {
            return None;
        }
        Some(Rect::new(
            area.right()
                .saturating_sub(u16::from(self.bordered) + width),
            area.y,
            width,
            1,
        ))
    }
    /// Draws the pane's frame, titles, controls, and footer within `area`.
    /// Returns the remaining rectangle in terminal cells for the caller to draw into.
    pub fn render(mut self, frame: &mut Frame, area: Rect, theme: Theme) -> Rect {
        let mut surface = self.surface(theme);
        if let Some(bg) = self.screen_tint(theme) {
            surface = surface.bg(bg);
        }
        let mut inner = self.draw_frame(frame, area, theme, surface);
        if let Some(controls) = self.controls
            && inner.height > 0
        {
            frame.render_widget(Paragraph::new(controls), Rect { height: 1, ..inner });
            inner.y += 1;
            inner.height -= 1;
        }
        if let Some(footer) = self.footer {
            if self.bordered && theme.inset_pane_edge() && inner.height > 1 {
                inner.height -= 1;
            }
            footer.render_styled(frame, inner, surface)
        } else {
            inner
        }
    }
}

impl<W> Pane<'_, W> {
    fn screen_focused(&self) -> bool {
        self.focused && self.active == Some(false)
    }

    fn screen_tint(&self, theme: Theme) -> Option<Color> {
        if self.screen_focused() && theme.color {
            theme.focus_highlight.bg
        } else {
            None
        }
    }
}

impl<'a> Pane<'a> {
    /// Attaches a widget while preserving the pane settings. Pass `&mut widget`
    /// to keep its state in the application after the pane is dropped.
    pub fn with_widget<W: crate::Widget>(self, widget: W) -> Pane<'a, W> {
        Pane {
            widget,
            title: self.title,
            shortcut_index: self.shortcut_index,
            section: self.section,
            title_right: self.title_right,
            summary: self.summary,
            controls: self.controls,
            footer: self.footer,
            bordered: self.bordered,
            focused: self.focused,
            active: self.active,
        }
    }
}
impl<W: crate::Widget> Pane<'_, W> {
    /// Draws the pane in `area` and renders the widget in the remaining body.
    /// The widget sees focus only when the pane is focused and active.
    pub fn draw(&mut self, frame: &mut Frame, area: Rect, theme: Theme) {
        let inside = Pane {
            widget: (),
            title: self.title,
            shortcut_index: self.shortcut_index,
            section: self.section,
            title_right: self.title_right.clone(),
            summary: self.summary.clone(),
            controls: self.controls.clone(),
            footer: self.footer.clone(),
            bordered: self.bordered,
            focused: self.focused,
            active: self.active,
        }
        .render(frame, area, theme);
        self.widget.render(
            frame,
            crate::widget::View {
                area: inside,
                outer: area,
                focused: self.focused && self.active.unwrap_or(true),
                bordered: self.bordered,
                theme,
            },
        );
        if let Some(tint) = self.screen_tint(theme) {
            let buffer = frame.buffer_mut();
            let base = theme.base_style().bg.unwrap_or(Color::Reset);
            let paper = theme.pane_style().bg.unwrap_or(base);
            // Widgets can repaint their base surface or supply a meaningful background of their own.
            for pos in inside.intersection(buffer.area).positions() {
                let cell = &mut buffer[pos];
                if cell.bg == base || cell.bg == paper {
                    cell.set_bg(tint);
                }
            }
        }
        #[cfg(feature = "layout-config")]
        crate::clipboard::frame::capture(area, &self.widget);
    }
    /// Forwards the event and its timestamp to the widget and returns its outcome.
    /// Returns `Outcome::Ignored` without delivery if the pane is unfocused or inactive.
    pub fn event(
        &mut self,
        event: crate::widget::Event,
        now: std::time::Instant,
    ) -> crate::widget::Outcome<W::Message> {
        if self.focused && self.active.unwrap_or(true) {
            self.widget.event(event, now)
        } else {
            crate::widget::Outcome::Ignored
        }
    }
}

/// Join the inward half of the border to the row highlight without shifting table cells.
pub fn row_marker(frame: &mut Frame, pane: Rect, row: Option<Rect>, theme: Theme) {
    table_row_marker(frame, pane, row, theme, true);
}

pub(crate) fn table_row_marker(
    frame: &mut Frame,
    pane: Rect,
    row: Option<Rect>,
    theme: Theme,
    focused: bool,
) {
    let Some(row) = row else { return };
    let padding_x = pane.x.saturating_add(1);
    if pane.width < 3
        || pane.height < 3
        || row.is_empty()
        || row.y <= pane.y
        || row.y >= pane.bottom() - 1
        || row.x < padding_x
        || row.right() >= pane.right()
    {
        return;
    }
    let role = if focused { Role::Accent2 } else { Role::Muted };
    let marker = match theme.interface_style() {
        InterfaceStyle::Classic => "▐",
        InterfaceStyle::Ribbon => {
            let bar = if focused {
                theme.highlight()
            } else {
                theme.band()
            }
            .patch(theme.style(role));
            frame.render_widget(Span::styled("▌", bar), Rect::new(row.x - 1, row.y, 1, 1));
            return;
        }
        InterfaceStyle::Commander => return,
        InterfaceStyle::Folio | InterfaceStyle::Desktop | InterfaceStyle::Tiles => {
            frame.render_widget(theme.line("›", role), Rect::new(row.x - 1, row.y, 1, 1));
            return;
        }
    };
    frame.render_widget(
        Paragraph::new(theme.line(marker, Role::Accent)),
        Rect::new(pane.x, row.y, 1, 1),
    );
    frame.render_widget(
        Paragraph::new("").style(theme.cursor()),
        Rect::new(padding_x, row.y, row.x - padding_x, 1),
    );
}

/// Clears the cells selected by `placement` within `parent` and returns the cleared area.
pub fn clear_overlay(frame: &mut Frame, parent: Rect, placement: Placement) -> Rect {
    let area = placement.area(parent);
    overlays::clear(frame, area);
    area
}

/// Draws one line of input. A focused field scrolls to keep the terminal cursor
/// visible. An unfocused field shows the beginning of the value with an ellipsis
/// if it overflows.
pub fn input(frame: &mut Frame, area: Rect, value: &TextInput, focused: bool, theme: Theme) {
    let (text, cursor) = value.viewport(area.width as usize);
    let line = if focused {
        theme.line(text, Role::Text)
    } else {
        crate::table::clip(&theme.line(value.value(), Role::Text), area.width as usize)
    };
    frame.render_widget(Paragraph::new(line), area);
    if focused && !area.is_empty() {
        frame.set_cursor_position((area.x + cursor as u16, area.y));
    }
}

/// Returns one owned, styled line per binding in input order, with the key before its label.
pub fn help_lines(bindings: &[&Binding], theme: Theme) -> Vec<Line<'static>> {
    bindings
        .iter()
        .map(|b| {
            Line::from(vec![
                theme.span(format!("{:<18}", b.key_label()), Role::Keybind),
                theme.span(b.label.as_ref(), Role::Text),
            ])
        })
        .collect()
}

/// Draws a help overlay at the bottom of the frame, reserving one row per binding
/// plus two rows for margins. An empty slice leaves the frame untouched.
pub fn key_hints(frame: &mut Frame, bindings: &[&Binding], theme: Theme) {
    if bindings.is_empty() {
        return;
    }
    let area = clear_overlay(
        frame,
        frame.area(),
        Placement::Bottom {
            height: bindings.len() as u16 + 2,
        },
    );
    theme.background(frame, area);
    frame.render_widget(
        Paragraph::new(help_lines(bindings, theme)).wrap(Wrap { trim: false }),
        area.inner(Margin::new(1, 1)),
    );
}

/// Compact discoverability uses the same bindings as dispatch and full help.
pub fn shortcuts(
    map: &Keymap,
    context: Context,
    actions: &[Action],
    width: usize,
    theme: Theme,
) -> Line<'static> {
    let mut spans = vec![];
    let mut used = 0;
    for action in actions {
        let Some(binding) = map.active(context).find(|b| b.action == *action) else {
            continue;
        };
        let text = format!(
            "{}{} {}",
            if spans.is_empty() { "" } else { " · " },
            binding.key_label(),
            binding.label
        );
        let length = unicode_width::UnicodeWidthStr::width(text.as_str());
        if used + length > width {
            continue;
        }
        used += length;
        if !spans.is_empty() {
            spans.push(theme.span(" · ", Role::Muted));
        }
        spans.push(theme.span(binding.key_label(), Role::Keybind));
        spans.push(theme.span(format!(" {}", binding.label), Role::Muted));
    }
    Line::from(spans)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::widget::{Draw, View};
    use ratatui::{Terminal, backend::TestBackend};

    #[test]
    fn controls_area_matches_the_drawn_row_with_and_without_a_title_or_border() {
        let mut terminal = Terminal::new(TestBackend::new(30, 8)).unwrap();
        let area = Rect::new(3, 1, 22, 6);
        for (pane, row) in [
            (Pane::new("list"), Rect::new(5, 2, 18, 1)),
            (Pane::new("").borderless(), Rect::new(3, 1, 22, 1)),
            (Pane::new("list").borderless(), Rect::new(3, 2, 22, 1)),
            (
                Pane::new("").borderless().title_right("info"),
                Rect::new(3, 2, 22, 1),
            ),
        ] {
            assert!(pane.controls_area(Rect::default()).is_empty());
            assert_eq!(pane.controls_area(area), row);
            let frame = terminal
                .draw(|frame| {
                    let body = pane
                        .controls("path".into())
                        .render(frame, area, Theme::new(false));
                    assert_eq!(body.y, row.bottom());
                })
                .unwrap();
            assert_eq!(frame.buffer[(row.x, row.y)].symbol(), "p");
        }
    }

    #[test]
    fn screen_tint_only_replaces_base_backgrounds_in_the_focused_pane() {
        for (color, focused, active) in [
            (true, true, false),
            (true, true, true),
            (true, false, false),
            (false, true, false),
        ] {
            let theme = Theme::new(color);
            let base = theme.base_style();
            let mut pane = Pane::new("one")
                .focused(focused)
                .active(active)
                .footer(Footer::new("footer"))
                .with_widget(Draw(|frame: &mut Frame, view: View| {
                    frame.buffer_mut().set_style(view.area, base);
                    frame.buffer_mut()[(3, 1)]
                        .set_symbol("x")
                        .set_fg(Color::Yellow)
                        .set_bg(Color::Blue);
                }));
            let mut terminal = Terminal::new(TestBackend::new(14, 6)).unwrap();
            let frame = terminal
                .draw(|frame| pane.draw(frame, Rect::new(0, 0, 12, 6), theme))
                .unwrap();
            let buffer = frame.buffer;
            let background = if color && focused && !active {
                theme.focus_highlight.bg.unwrap()
            } else {
                base.bg.unwrap()
            };
            for position in [(0, 0), (2, 2), (2, 4)] {
                assert_eq!(buffer[position].bg, background);
            }
            let cell = &buffer[(3, 1)];
            assert_eq!(
                (cell.symbol(), cell.fg, cell.bg),
                ("x", Color::Yellow, Color::Blue)
            );
            assert_eq!(buffer[(12, 2)].bg, Color::Reset);
        }
    }
}
