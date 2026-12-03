mod access;
mod chooser;
pub use access::{pane_chooser, panes_action};
pub use chooser::{PANE_CHOOSER, PaneChooser};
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
    theme::{Role, Theme},
};
use ratatui::{
    Frame,
    layout::{Margin, Rect},
    text::{Line, Span, Text},
    widgets::{Block, Borders, Clear, Padding, Paragraph, Wrap},
};

#[derive(Clone, Copy, Debug)]
pub enum Placement {
    Fill,
    Center { width: u16, height: u16 },
    Bottom { height: u16 },
}
impl Placement {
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
    pub area: Rect,
    pub screen: Rect,
    pub focused: bool,
    pub active: bool,
    pub theme: Theme,
}
impl Presentation {
    pub fn pane(self, settings: &crate::layout::PaneSettings) -> Pane<'_> {
        let mut pane = Pane::new(&settings.title.value)
            .focused(self.focused)
            .active(self.active);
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
    pub fn new(content: impl Into<Text<'a>>) -> Self {
        Self {
            content: content.into(),
        }
    }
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

pub struct Pane<'a, W = ()> {
    pub widget: W,
    title: &'a str,
    shortcut_index: Option<usize>,
    title_right: Option<Line<'a>>,
    pub controls: Option<Line<'a>>,
    pub footer: Option<Footer<'a>>,
    pub bordered: bool,
    pub focused: bool,
    pub active: Option<bool>,
}
impl<'a> Pane<'a> {
    pub fn new(title: &'a str) -> Self {
        Self {
            widget: (),
            title,
            shortcut_index: None,
            title_right: None,
            controls: None,
            footer: None,
            bordered: true,
            focused: false,
            active: None,
        }
    }
    pub fn from_definition(definition: PaneDefinition) -> Self {
        Self {
            shortcut_index: definition.shortcut_index(),
            ..Self::new(definition.title())
        }
    }
    pub fn from_metadata(metadata: &'a crate::pane_hotkeys::PaneMetadata<'_>) -> Self {
        Self {
            shortcut_index: metadata.shortcut_index(),
            ..Self::new(metadata.title())
        }
    }
    pub fn with_title(mut self, title: &'a str) -> Self {
        let key = self
            .shortcut_index
            .and_then(|index| self.title.as_bytes().get(index).copied().map(char::from));
        self.shortcut_index = key.and_then(|key| title.find(key));
        self.title = title;
        self
    }
    pub fn focused(mut self, focused: bool) -> Self {
        self.focused = focused;
        self
    }
    /// Keep the selected border while disabling the widget cursor in screen navigation.
    pub fn active(mut self, active: bool) -> Self {
        self.active = Some(active);
        self
    }
    pub fn title_right(mut self, content: impl Into<Line<'a>>) -> Self {
        self.title_right = Some(content.into());
        self
    }
    pub fn controls(mut self, controls: Line<'a>) -> Self {
        self.controls = Some(controls);
        self
    }
    pub fn footer(mut self, footer: Footer<'a>) -> Self {
        self.footer = Some(footer);
        self
    }
    pub fn borderless(mut self) -> Self {
        self.bordered = false;
        self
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
    pub fn render(self, frame: &mut Frame, area: Rect, theme: Theme) -> Rect {
        let style = theme.style(if self.focused {
            Role::Accent
        } else {
            Role::Muted
        });
        let block = Block::default()
            .style(theme.base_style())
            .borders(if self.bordered {
                Borders::ALL
            } else {
                Borders::NONE
            })
            .padding(if self.bordered {
                Padding::horizontal(1)
            } else {
                Padding::ZERO
            })
            .border_style(style);
        let title_width = usize::from(area.width.saturating_sub(if self.bordered { 2 } else { 0 }));
        let right = self.right_title(area);
        let left_width =
            title_width.saturating_sub(right.as_ref().map_or(0, |line| line.width() + 1));
        let block = if self.title.is_empty() {
            block
        } else {
            let title = if let Some(index) = self.shortcut_index {
                Line::from(vec![
                    Span::styled(format!(" {}", &self.title[..index]), style),
                    Span::styled(&self.title[index..index + 1], theme.style(Role::Keybind)),
                    Span::styled(format!("{} ", &self.title[index + 1..]), style),
                ])
            } else {
                Line::styled(format!(" {} ", self.title), style)
            };
            block.title(crate::table::clip(&title, left_width))
        };
        let block = if let Some(right) = right {
            block.title(right)
        } else {
            block
        };
        let mut inner = block.inner(area);
        frame.render_widget(block, area);
        if let Some(controls) = self.controls
            && inner.height > 0
        {
            frame.render_widget(Paragraph::new(controls), Rect { height: 1, ..inner });
            inner.y += 1;
            inner.height -= 1;
        }
        if let Some(footer) = self.footer {
            footer.render_styled(frame, inner, theme.base_style())
        } else {
            inner
        }
    }
}

impl<'a> Pane<'a> {
    pub fn with_widget<W: crate::Widget>(self, widget: W) -> Pane<'a, W> {
        Pane {
            widget,
            title: self.title,
            shortcut_index: self.shortcut_index,
            title_right: self.title_right,
            controls: self.controls,
            footer: self.footer,
            bordered: self.bordered,
            focused: self.focused,
            active: self.active,
        }
    }
}
impl<W: crate::Widget> Pane<'_, W> {
    pub fn draw(&mut self, frame: &mut Frame, area: Rect, theme: Theme) {
        let inside = Pane {
            widget: (),
            title: self.title,
            shortcut_index: self.shortcut_index,
            title_right: self.title_right.clone(),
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
        #[cfg(feature = "layout-config")]
        crate::clipboard::frame::capture(area, &self.widget);
    }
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
    frame.render_widget(
        Paragraph::new(theme.line("▐", Role::Accent)),
        Rect::new(pane.x, row.y, 1, 1),
    );
    frame.render_widget(
        Paragraph::new("").style(theme.cursor()),
        Rect::new(padding_x, row.y, row.x - padding_x, 1),
    );
}

pub fn clear_overlay(frame: &mut Frame, parent: Rect, placement: Placement) -> Rect {
    let area = placement.area(parent);
    frame.render_widget(Clear, area);
    area
}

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
