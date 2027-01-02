use super::{Frame, InterfaceStyle, Line, Pane, Rect, Role, Span, Theme};
use ratatui::{
    style::{Modifier, Style},
    symbols::border,
};

pub(crate) fn prepare_bottom_edge(frame: &mut Frame, edge: Rect, theme: Theme) {
    use InterfaceStyle::*;
    if edge.width < 3 || edge.is_empty() || edge.intersection(frame.area()) != edge {
        return;
    }
    let buffer = frame.buffer_mut();
    match theme.interface_style() {
        Ribbon | Desktop => {
            let inset = u16::from(theme.interface_style() == Desktop);
            buffer.set_style(
                Rect::new(edge.x + inset, edge.y, edge.width - inset - 1, 1),
                theme.band(),
            );
        }
        Commander => {
            // The prompt temporarily replaces the pane summary, including any longer suffix.
            let style = buffer[(edge.x, edge.y)].style();
            for x in edge.x + 1..edge.right() - 1 {
                let cell = &mut buffer[(x, edge.y)];
                cell.reset();
                cell.set_symbol(border::DOUBLE.horizontal_bottom)
                    .set_style(style);
            }
        }
        Classic | Folio | Tiles => {}
    }
}

impl<'a> Pane<'a> {
    fn appearance(&self, theme: Theme) -> InterfaceStyle {
        if self.bordered {
            theme.interface_style()
        } else {
            InterfaceStyle::Classic
        }
    }

    pub(super) fn surface(&self, theme: Theme) -> Style {
        if self.bordered {
            theme.pane_style()
        } else {
            theme.base_style()
        }
    }

    fn edge(&self, theme: Theme) -> Style {
        if matches!(
            self.appearance(theme),
            InterfaceStyle::Ribbon | InterfaceStyle::Tiles
        ) {
            return Style::default();
        }
        if self.appearance(theme) != InterfaceStyle::Classic {
            return if self.focused {
                theme.style(Role::Accent2)
            } else {
                theme.frame_rule()
            };
        }
        if self.screen_focused() {
            theme.style(Role::Accent).add_modifier(Modifier::BOLD)
        } else if self.focused {
            theme.style(Role::Accent)
        } else {
            theme.style(Role::Muted)
        }
    }

    fn place_summary(&mut self, area: Rect, theme: Theme) -> Option<Line<'a>> {
        use InterfaceStyle::*;
        let summary = self.summary.take()?;
        if !self.bordered || self.title_right.is_some() || summary.width() == 0 {
            return None;
        }
        let style = self.appearance(theme);
        let mut summary = summary.style(if self.focused && style == Folio {
            theme.style(Role::Accent2)
        } else if self.focused && style == Ribbon {
            theme.style(Role::Text)
        } else {
            theme.style(Role::Muted)
        });
        if matches!(style, Classic | Commander | Desktop) {
            if let Some(controls) = self.controls.as_mut() {
                let room = usize::from(area.width.saturating_sub(4));
                let used = controls.width() + summary.width();
                if used + 2 <= room {
                    controls.spans.push(Span::raw(" ".repeat(room - used)));
                    for span in &mut summary.spans {
                        span.style = summary.style.patch(span.style);
                    }
                    controls.spans.extend(summary.spans);
                }
                return None;
            }
            if style == Commander && area.height > 1 {
                let clipped = crate::table::clip(&summary, area.width.saturating_sub(6).into());
                if clipped.width() != 0 {
                    return Some(Line::styled(format!(" {clipped} "), summary.style));
                }
            }
            return None;
        }
        self.title_right = Some(summary);
        None
    }

    fn borders(&self, theme: Theme) -> border::Set<'static> {
        use InterfaceStyle::*;
        match self.appearance(theme) {
            Classic if self.screen_focused() => border::DOUBLE,
            Classic => border::PLAIN,
            Ribbon | Tiles => border::EMPTY,
            Commander => border::DOUBLE,
            Folio if self.focused => border::Set {
                top_left: "┍",
                horizontal_top: "━",
                top_right: "┑",
                ..border::ROUNDED
            },
            Folio => border::ROUNDED,
            Desktop => border::Set {
                top_left: "═",
                horizontal_top: "═",
                top_right: " ",
                vertical_left: "▎",
                vertical_right: "▌",
                bottom_left: "▝",
                horizontal_bottom: "▀",
                bottom_right: "▘",
            },
        }
    }

    pub(super) fn draw_frame(
        &mut self,
        frame: &mut Frame,
        area: Rect,
        theme: Theme,
        surface: Style,
    ) -> Rect {
        use InterfaceStyle::*;
        let appearance = self.appearance(theme);
        let mut frame_style = surface;
        if self.bordered && appearance != Tiles && theme.custom_background() {
            // The background shows through the frame. Keep the entire interior opaque,
            // including the padding and any screen-focus tint.
            let body = area.inner(ratatui::layout::Margin::new(1, 1));
            frame.buffer_mut().set_style(body, surface);
            frame_style.bg = None;
        }
        let mut block = self
            .frame_block()
            .border_set(self.borders(theme))
            .style(frame_style)
            .border_style(self.edge(theme));
        let bottom = self.place_summary(area, theme);
        let right = self.right_title(area);
        let width = usize::from(area.width.saturating_sub(if self.bordered { 2 } else { 0 }));
        let available = width.saturating_sub(right.as_ref().map_or(0, |line| line.width() + 1));
        if matches!(appearance, Ribbon | Desktop | Tiles) && !area.is_empty() {
            let inner = block.inner(area);
            frame.render_widget(block, area);
            match appearance {
                Ribbon => self.ribbon(frame, area, theme, surface, available),
                Desktop => self.desktop(frame, area, theme, available),
                _ => self.tiles(frame, area, theme, available),
            }
            if let Some(title) = right {
                // A Line applies its style to the entire target, including any other title.
                let width = title.width() as u16;
                let start = area.right().saturating_sub(1 + width);
                frame.render_widget(title, Rect::new(start, area.y, width, 1));
            }
            return inner;
        }
        if !self.title.is_empty() {
            block = block.title(self.caption(theme, available, width));
        }
        if let Some(right) = right {
            block = block.title(right);
        }
        if let Some(bottom) = bottom {
            block = block.title_bottom(bottom);
        }
        let inner = block.inner(area);
        frame.render_widget(block, area);
        inner
    }

    fn tiles(&self, frame: &mut Frame, area: Rect, theme: Theme, available: usize) {
        for x in [area.x, area.right() - 1] {
            theme.paint_gutter(frame, Rect::new(x, area.y, 1, area.height));
        }
        if theme.inset_pane_edge() {
            theme.paint_gutter(frame, Rect::new(area.x, area.bottom() - 1, area.width, 1));
        }
        let top = Rect::new(area.x + 1, area.y, area.width.saturating_sub(2), 1);
        let mut band = theme.paper();
        if band.bg == theme.base_style().bg || (self.focused && self.title.is_empty()) {
            band = theme.contrasting_band();
        }
        frame.buffer_mut().set_style(top, band);
        if self.title.is_empty() || available == 0 {
            return;
        }
        let name = format!(" {} ", self.title.to_uppercase());
        let focus = if theme.color {
            theme.inverse(Role::Accent2)
        } else {
            theme
                .style(Role::Strong)
                .remove_modifier(Modifier::REVERSED)
        };
        let title = if let Some(key) = self.shortcut() {
            let (badge, ink) = if self.focused {
                (
                    focus,
                    theme.style(Role::Accent2).add_modifier(Modifier::BOLD),
                )
            } else {
                (theme.style(Role::Muted), theme.style(Role::Strong))
            };
            Line::from(vec![
                Span::styled(format!(" {key} "), badge),
                Span::styled(name, ink),
            ])
        } else {
            let ink = if self.focused {
                focus
            } else {
                theme.style(Role::Strong)
            };
            Line::from(Span::styled(name, ink))
        };
        frame.render_widget(crate::table::clip(&title, available), top);
    }

    fn ribbon(
        &self,
        frame: &mut Frame,
        area: Rect,
        theme: Theme,
        surface: Style,
        available: usize,
    ) {
        let top = Rect::new(area.x, area.y, area.width.saturating_sub(1), 1);
        let buffer = frame.buffer_mut();
        if !theme.custom_background() {
            let gutter = if surface.bg == theme.base_style().bg {
                theme.contrasting_band()
            } else {
                theme.base_style()
            };
            buffer.set_style(Rect::new(area.right() - 1, area.y, 1, area.height), gutter);
            buffer.set_style(Rect::new(area.x, area.bottom() - 1, area.width, 1), gutter);
        }
        let band = if theme.band().bg == surface.bg {
            theme.contrasting_band()
        } else {
            theme.band()
        };
        buffer.set_style(top, band);
        if area.width > 1 {
            let rail = surface.patch(theme.style(Role::Accent2));
            for y in area.y + 1..area.bottom() - 1 {
                let cell = &mut buffer[(area.x, y)];
                if self.focused {
                    cell.set_symbol("▎").set_style(rail);
                } else {
                    cell.set_style(surface);
                }
            }
        }
        if self.title.is_empty() {
            return;
        }
        let name = self.display_title();
        let key = self.shortcut();
        let face = if self.focused {
            theme.inverse(Role::Accent2)
        } else {
            theme.highlight().add_modifier(Modifier::BOLD)
        };
        let mut label = theme.tab(format!("  {name}  "), face);
        if let Some(key) = key {
            let ink = if self.focused {
                face
            } else {
                face.patch(theme.style(Role::Muted))
            };
            label.spans.insert(0, Span::styled(format!(" {key}"), ink));
        }
        frame.render_widget(crate::table::clip(&label, available + 1), top);
    }

    fn desktop(&self, frame: &mut Frame, area: Rect, theme: Theme, available: usize) {
        let stripe = if self.focused {
            theme.inverse(Role::Accent2)
        } else {
            theme
                .band()
                .patch(theme.style(Role::Muted))
                .add_modifier(Modifier::BOLD)
        };
        let mut shadow = theme.shadow();
        if theme.custom_background() {
            shadow.bg = None;
        }
        let top = Rect::new(area.x, area.y, area.width.saturating_sub(1), 1);
        let buffer = frame.buffer_mut();
        buffer.set_style(top, stripe);
        let end = area.right() - 1;
        buffer.set_style(Rect::new(end, area.y, 1, 1), theme.base_style());
        if area.height > 1 {
            buffer.set_style(Rect::new(end, area.y + 1, 1, area.height - 1), shadow);
            buffer.set_style(Rect::new(area.x, area.bottom() - 1, area.width, 1), shadow);
        }
        if self.title.is_empty() {
            return;
        }
        let title = Line::styled(format!(" {} ", self.display_title()), stripe);
        let key = self
            .shortcut()
            .map(|k| format!(" [{k}] "))
            .unwrap_or_default();
        let start = usize::from(top.width).saturating_sub(title.width()) / 2;
        if start > key.len() && start + title.width() <= available {
            frame.render_widget(Span::styled(key, stripe), top);
            frame.render_widget(title.centered(), top);
        } else {
            let text = Line::styled(format!("{key}{title}"), stripe);
            frame.render_widget(crate::table::clip(&text, available), top);
        }
    }

    fn display_title(&self) -> String {
        let mut chars = self.title.chars();
        match chars.next() {
            Some(initial) => format!("{}{}", initial.to_uppercase(), chars.as_str()),
            None => String::new(),
        }
    }

    fn shortcut(&self) -> Option<char> {
        self.shortcut_index
            .and_then(|i| self.title[i..].chars().next())
    }

    fn keyed_title(&self, ink: Style, hot: Style) -> Line<'a> {
        if let Some(i) = self.shortcut_index
            && let Some(key) = self.title[i..].chars().next()
        {
            let end = i + key.len_utf8();
            return Line::from(vec![
                Span::styled(format!(" {}", &self.title[..i]), ink),
                Span::styled(&self.title[i..end], hot),
                Span::styled(format!("{} ", &self.title[end..]), ink),
            ]);
        }
        Line::styled(format!(" {} ", self.title), ink)
    }

    fn caption(&self, theme: Theme, available: usize, total: usize) -> Line<'a> {
        use InterfaceStyle::*;
        let appearance = self.appearance(theme);
        let edge = self.edge(theme);
        let title = match appearance {
            Commander => {
                let style = if self.focused {
                    theme.inverse(Role::Accent2)
                } else {
                    theme.base_style().add_modifier(Modifier::BOLD)
                };
                Line::styled(format!(" {} ", self.display_title()), style)
            }
            Folio => {
                let ink = if self.focused {
                    theme.style(Role::Strong)
                } else {
                    theme.style(Role::Muted).add_modifier(Modifier::BOLD)
                };
                let mut line = Line::from(Span::raw(" "));
                if let Some(number) = self.section.filter(|_| available >= 11) {
                    let label = if self.focused { edge } else { ink };
                    line.spans.push(Span::styled(
                        format!("{number:02}  "),
                        label.add_modifier(Modifier::BOLD),
                    ));
                }
                line.spans
                    .push(Span::styled(format!("{} ", self.title.to_uppercase()), ink));
                line
            }
            _ => self.keyed_title(edge, theme.style(Role::Keybind)),
        };
        let title = crate::table::clip(&title, available);
        if appearance == Commander && (total + title.width()).div_ceil(2) <= available {
            return title.centered();
        }
        title
    }
}
