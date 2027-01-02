use super::{Background, InterfaceStyle, Role, Theme};
use crate::render::{Frame, Line, Modifier, Rect, Span, Style};
use crate::table::TableCursor;
use unicode_width::UnicodeWidthStr;

impl Theme {
    /// Change frame and control presentation, keeping the current colors.
    pub fn with_interface_style(mut self, style: InterfaceStyle) -> Self {
        self.interface = style;
        self
    }

    /// The current interface style, including any live preview.
    pub fn interface_style(self) -> InterfaceStyle {
        self.interface
    }

    // Bottom tiles share the screen's footer gap. Other tiles supply their own.
    pub(crate) fn inset_pane_edge(self) -> bool {
        self.interface == InterfaceStyle::Desktop
            || (self.interface == InterfaceStyle::Tiles && !self.gutter_below)
    }

    pub(crate) fn band(self) -> Style {
        self.surface_tint(0.82)
    }

    pub(crate) fn paper(self) -> Style {
        self.surface_tint(0.4)
    }

    /// Surface behind content in a standard pane. Use this when a chart or
    /// image needs an opaque background to blend into its surrounding cells.
    pub fn pane_style(self) -> Style {
        match self.interface {
            InterfaceStyle::Ribbon | InterfaceStyle::Desktop => self.paper(),
            _ => self.base_style(),
        }
    }

    fn surface_tint(self, strength: f64) -> Style {
        let base = self.base_style();
        if !self.color {
            return base;
        }
        let start = base.bg.unwrap_or_default();
        let end = super::terminal_color(self.palette.focus);
        base.bg(super::Gradient::new(start, end).at(strength))
    }

    pub(crate) fn highlight(self) -> Style {
        if !self.color {
            return self.cursor();
        }
        let palette = self.palette;
        self.base_style()
            .bg(self.gradient(palette.focus, palette.accent2).at(0.14))
    }

    pub(crate) fn rule(self) -> Style {
        let palette = self.palette;
        if self.color {
            Style::default().fg(self.gradient(palette.background, palette.muted).at(0.48))
        } else {
            self.style(Role::Muted)
        }
    }

    pub(crate) fn frame_rule(self) -> Style {
        let palette = self.palette;
        Style::default().fg(self.gradient(palette.background, palette.muted).at(0.65))
    }

    pub(crate) fn shadow(self) -> Style {
        let palette = self.palette;
        let base = self.base_style();
        let ink = self.gradient(palette.background, palette.muted).at(0.33);
        if Some(ink) == base.bg {
            base.add_modifier(Modifier::DIM)
        } else {
            base.fg(ink)
        }
    }

    pub(crate) fn inverse(self, role: Role) -> Style {
        let ink = self
            .base_style()
            .patch(self.style(role))
            .add_modifier(Modifier::BOLD)
            .remove_modifier(Modifier::DIM);
        if !self.color {
            return ink.add_modifier(Modifier::REVERSED);
        }
        ink.fg(ink.bg.unwrap_or_default())
            .bg(ink.fg.unwrap_or_default())
    }

    pub(crate) fn tab(self, label: String, face: Style) -> Line<'static> {
        let tip = self.band().fg(face.bg.unwrap_or_default());
        Line::from(vec![
            Span::styled(label, face),
            Span::styled("\u{e0b0}", tip),
        ])
    }

    /// Build a standard application heading. The title, current location and
    /// summary stay separate so the interface can position and clip each part.
    /// Pass empty strings to omit either side.
    pub fn app_heading(
        self,
        width: u16,
        title: &str,
        location: &str,
        summary: &str,
    ) -> Line<'static> {
        self.format_heading(width, title, location, &self.line(summary, Role::Muted))
            .0
    }

    /// Like [`Self::app_heading`], with a styled status. Returns `None` if any
    /// part would be omitted, so a compact layout can keep essential information.
    pub fn try_app_heading<'a>(
        self,
        width: u16,
        title: &str,
        location: &str,
        status: &Line<'a>,
    ) -> Option<Line<'a>> {
        let (line, fits) = self.format_heading(width, title, location, status);
        fits.then_some(line)
    }

    fn format_heading<'a>(
        self,
        width: u16,
        title: &str,
        location: &str,
        status: &Line<'a>,
    ) -> (Line<'a>, bool) {
        use InterfaceStyle::*;
        let width = usize::from(width);
        let mut line = Line::default().left_aligned();
        let mut center = None;
        let mut context = self.span(location, Role::Muted);
        match self.interface {
            Classic => {
                line.spans.push(self.span(title, Role::Strong));
                if !location.is_empty() {
                    line.spans.push(self.span(" · ", Role::Muted));
                }
            }
            Ribbon => {
                line.spans = self
                    .tab(
                        format!("  {}  ", title.to_uppercase()),
                        self.inverse(Role::Accent2),
                    )
                    .spans;
                line.spans.push(Span::raw("  "));
                context.style = self.style(Role::Strong);
            }
            Folio | Commander => {
                let title = title.to_uppercase();
                let spaced = title
                    .split_whitespace()
                    .map(|part| {
                        part.chars()
                            .map(|c| c.to_string())
                            .collect::<Vec<_>>()
                            .join(" ")
                    })
                    .collect::<Vec<_>>()
                    .join("   /   ");
                let text = if self.interface == Folio && width >= 50 && spaced.width() + 4 <= width
                {
                    spaced
                } else {
                    title
                };
                if self.interface == Commander {
                    context.style = self.style(Role::Strong);
                }
                center = Some(self.span(text, Role::Strong));
                line.spans.push(Span::raw(" "));
            }
            Tiles => line
                .spans
                .push(self.span(format!("  {title}  "), Role::Strong)),
            Desktop => {
                let initial = title.chars().next().unwrap_or(' ').to_uppercase();
                let mut name = title.strip_prefix("myr ").unwrap_or(title).chars();
                let first = name.next().unwrap_or(' ').to_uppercase();
                line.spans.push(Span::raw(" "));
                line.spans.push(Span::styled(
                    format!(" {initial} "),
                    self.inverse(Role::Strong),
                ));
                line.spans
                    .push(self.span(format!(" {first}{}  ", name.as_str()), Role::Strong));
                if !location.is_empty() {
                    line.spans.push(self.span("/  ", Role::Muted));
                }
            }
        }

        let mut end = width.saturating_sub(1);
        let minimum = center
            .as_ref()
            .map_or(line.width(), |c| (width + c.width()).div_ceil(2));
        let status_width = status.width();
        let show_status = status_width != 0 && minimum + 2 + status_width <= end;
        if show_status {
            end -= status_width;
        }
        let center_x = center
            .as_ref()
            .map_or(end, |c| width.saturating_sub(c.width()) / 2);
        let room = center_x.saturating_sub(line.width() + 1);
        let fits =
            minimum <= width && context.width() <= room && (show_status || status_width == 0);
        if room > 0 && !location.is_empty() {
            line.spans
                .extend(crate::table::clip(&context.into(), room).spans);
        }
        if let Some(title) = center {
            if center_x == 0 {
                line.spans.clear();
            }
            line.spans
                .push(Span::raw(" ".repeat(center_x.saturating_sub(line.width()))));
            line.spans.push(title);
        }
        if show_status {
            line.spans
                .push(Span::raw(" ".repeat(end.saturating_sub(line.width()))));
            line.spans
                .extend(status.spans.iter().cloned().map(|mut span| {
                    span.style = status.style.patch(span.style);
                    span
                }));
        }
        (crate::table::clip(&line, width).left_aligned(), fits)
    }

    pub(crate) fn header_surface(self, frame: &mut Frame, area: Rect) {
        let Some(row) = area.rows().next() else {
            return;
        };
        use InterfaceStyle::*;
        match self.interface {
            Ribbon | Desktop => frame.buffer_mut().set_style(row, self.band()),
            Tiles => self.paint_gutter(frame, row),
            Classic | Folio if self.custom_background() => self.paint_gutter(frame, row),
            Commander => frame.buffer_mut().set_style(row, self.commander_header()),
            Classic | Folio => self.background(frame, row),
        }
    }

    fn commander_header(self) -> Style {
        let mut bar = self.inverse(Role::Strong);
        bar.add_modifier.remove(Modifier::BOLD);
        bar
    }

    /// Draw one application heading. Explicit alignment and styled spans
    /// take precedence over the style's defaults.
    pub fn draw_header(self, frame: &mut Frame, area: Rect, line: &Line<'_>) {
        self.header_surface(frame, area);
        if let Some(row) = area.rows().next() {
            self.header_content(frame, row, line);
        }
    }

    pub(crate) fn header_content(self, frame: &mut Frame, row: Rect, line: &Line<'_>) {
        if line.alignment.is_none()
            && self.interface != InterfaceStyle::Classic
            && line.spans.len() == 1
            && line.spans[0].style.fg.is_none()
            && line.style.fg.is_none()
        {
            frame.render_widget(
                self.app_heading(row.width, &line.spans[0].content, "", ""),
                row,
            );
        } else {
            frame.render_widget(line, row);
        }
        if self.interface == InterfaceStyle::Commander {
            // Apply the inverse colors last so rich status text stays legible on the light bar.
            frame.buffer_mut().set_style(row, self.commander_header());
        }
    }

    pub(crate) fn footer_surface(self, frame: &mut Frame, row: Rect) {
        match self.interface {
            InterfaceStyle::Ribbon | InterfaceStyle::Commander => {
                frame.buffer_mut().set_style(row, self.band())
            }
            InterfaceStyle::Desktop => frame.buffer_mut().set_style(row, self.paper()),
            // Only a uniform background extends through Rex's bottom padding.
            _ if self.interface == InterfaceStyle::Tiles || self.custom_background() => {
                self.with_background(Background::Default)
                    .paint_gutter(frame, row);
            }
            _ => {}
        }
    }

    /// Draw the application's status line in the last available row.
    pub fn draw_footer(self, frame: &mut Frame, area: Rect, line: &Line<'_>) {
        if let Some(row) = area.rows().next_back() {
            self.footer_surface(frame, row);
            frame.render_widget(line, row);
        }
    }

    pub(crate) fn table_row(self, cursor: TableCursor, marked: bool) -> Option<Style> {
        use InterfaceStyle::*;
        if marked {
            return Some(self.marked_row());
        }
        if cursor == TableCursor::Hidden {
            return None;
        }
        match self.interface {
            Commander | Ribbon | Tiles if cursor == TableCursor::Inactive => Some(self.band()),
            Commander => Some(self.inverse(Role::Accent2).remove_modifier(Modifier::BOLD)),
            Ribbon | Tiles => Some(self.highlight()),
            Classic => Some(self.cursor().remove_modifier(Modifier::BOLD)),
            Folio | Desktop => None,
        }
    }

    pub(crate) fn table_cursor(self, line: &mut Line<'_>, first_column: bool, cursor: TableCursor) {
        use InterfaceStyle::*;
        let focused = cursor == TableCursor::Active;
        let emphasis = match self.interface {
            Classic => return self.on_cursor(line),
            Desktop if first_column && !focused => self.highlight().add_modifier(Modifier::BOLD),
            _ if !focused && first_column => self.style(Role::Strong),
            _ if !focused => return,
            Ribbon | Commander | Tiles => {
                let mut style = self
                    .table_row(cursor, false)
                    .unwrap()
                    .remove_modifier(Modifier::DIM);
                if first_column {
                    style = style.add_modifier(Modifier::BOLD);
                }
                style
            }
            Desktop if first_column => self.inverse(Role::Strong),
            Folio if first_column => self.style(Role::Accent2).add_modifier(Modifier::BOLD),
            Desktop | Folio => return,
        };
        if self.interface != Desktop {
            line.style = line.style.patch(emphasis);
        }
        for span in &mut line.spans {
            span.style = span.style.patch(emphasis);
        }
    }

    pub(crate) fn status_prefix(self, prefix: &str, width: u16) -> Line<'static> {
        if prefix.is_empty() || self.interface == InterfaceStyle::Classic {
            return self.line(prefix, Role::Muted);
        }
        let prefix = prefix.strip_prefix("PANE · ").unwrap_or(prefix);
        let (mode, detail) = prefix.split_once(" · ").unwrap_or((prefix, ""));
        let mut line = match self.interface {
            InterfaceStyle::Ribbon => self.tab(format!("  {mode}  "), self.inverse(Role::Accent3)),
            InterfaceStyle::Folio => Line::from(Span::styled(
                format!(" {}", mode.to_lowercase()),
                self.style(Role::Accent2).add_modifier(Modifier::BOLD),
            )),
            InterfaceStyle::Desktop => Line::from(Span::styled(
                format!("{mode:^9}"),
                self.highlight().add_modifier(Modifier::BOLD),
            )),
            _ => self.line(format!(" {mode} "), Role::Strong),
        };
        if !detail.is_empty() {
            line.spans
                .push(self.span(format!(" · {detail}"), Role::Muted));
        }
        if line.width() > usize::from(width) {
            return self.line(prefix, Role::Muted);
        }
        line
    }

    pub(crate) fn status_hint(self, key: &str, label: &str, active: bool) -> Line<'static> {
        use InterfaceStyle::*;
        let key_role = if active { Role::Accent2 } else { Role::Keybind };
        let ink = self.style(key_role).add_modifier(Modifier::BOLD);
        let key = match self.interface {
            Commander => {
                let ink = self.inverse(if active { Role::Accent3 } else { Role::Keybind });
                Span::styled(format!(" {key} "), ink)
            }
            Desktop => Span::styled(format!("[{key}]"), ink),
            _ => Span::styled(key.to_owned(), ink),
        };
        let mut line = Line::from(key);
        if !label.is_empty() {
            let ink = match (self.interface, active) {
                (Commander, true) => self.highlight(),
                (Commander, false) => self.style(Role::Text),
                (_, true) => self.style(Role::Strong),
                _ => self.style(Role::Muted),
            };
            line.spans.push(Span::styled(format!(" {label}"), ink));
        }
        line
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        pane::Pane,
        render::{Color, Surface},
        theme::BuiltinTheme,
    };

    #[test]
    fn adjacent_panes_keep_visible_edges_when_focus_moves() {
        let mut surface = Surface::new(48, 12);
        let panes = [
            Rect::new(0, 0, 24, 12),
            Rect::new(24, 0, 24, 6),
            Rect::new(24, 6, 24, 6),
        ];
        let palettes = BuiltinTheme::ALL.map(|name| Theme::builtin(name, true));
        for palette in palettes.into_iter().chain([Theme::new(false)]) {
            for style in InterfaceStyle::ALL {
                let theme = palette.with_interface_style(style);
                for focus in 0..panes.len() {
                    let buffer = surface.draw(|frame| {
                        for (i, area) in panes.into_iter().enumerate() {
                            Pane::new("Test")
                                .focused(i == focus)
                                .render(frame, area, theme);
                        }
                    });
                    for area in panes {
                        let body = &buffer[(area.x + 2, area.y + 1)];
                        let x = area.right() - 3;
                        let y = area.y + 2;
                        for pos in [
                            (area.x, y),
                            (area.right() - 1, y),
                            (x, area.y),
                            (x, area.bottom() - 1),
                        ] {
                            let cell = &buffer[pos];
                            if style == InterfaceStyle::Ribbon
                                && pos.0 == area.x
                                && cell.symbol() == " "
                            {
                                assert_eq!(cell.bg, body.bg);
                                continue;
                            }
                            let ink = cell.symbol() != " "
                                && (cell.fg == Color::Reset || cell.fg != cell.bg);
                            let reversed =
                                (cell.modifier ^ body.modifier).contains(Modifier::REVERSED);
                            assert!(
                                ink || cell.bg != body.bg || reversed,
                                "{style:?} at {pos:?}, focus {focus}: {cell:?}"
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn ribbon_uses_filled_panes_a_focus_rail_and_a_solid_controls_row() {
        let theme = Theme::builtin(BuiltinTheme::Lavender, true)
            .with_interface_style(InterfaceStyle::Ribbon);
        let mut surface = Surface::new(48, 8);
        let buffer = surface.draw(|frame| {
            theme.draw_backdrop(frame);
            for i in 0..2 {
                Pane::new("files")
                    .focused(i == 0)
                    .with_shortcut(Some('f'))
                    .render(frame, Rect::new(i * 24, 0, 24, 8), theme);
            }
            crate::pane::prepare_bottom_edge(frame, Rect::new(0, 7, 24, 1), theme);
        });
        let paper = theme.pane_style().bg.unwrap();
        let band = theme.band().bg.unwrap();
        let gutter = theme.base_style().bg.unwrap();
        assert_ne!(paper, gutter);
        assert_ne!(band, paper);
        for y in 1..7 {
            assert_eq!(buffer[(0, y)].symbol(), "▎");
            assert_eq!(buffer[(0, y)].bg, paper);
            assert_eq!(buffer[(1, y)].bg, paper);
            assert_eq!(buffer[(23, y)].bg, gutter);
            assert_eq!(buffer[(23, y)].symbol(), " ");
            assert_eq!(buffer[(24, y)].symbol(), " ");
            assert_eq!(buffer[(24, y)].bg, paper);
            assert_eq!(buffer[(25, y)].bg, paper);
        }
        for x in 0..23 {
            assert_eq!(buffer[(x, 7)].bg, band);
            assert_eq!(buffer[(x, 7)].symbol(), " ");
        }
        assert_eq!(buffer[(23, 7)].bg, gutter);
    }

    #[test]
    fn tiles_separate_surfaces_with_blank_gutters_and_keep_focus_in_the_title() {
        let mut surface = Surface::new(40, 10);
        for palette in BuiltinTheme::ALL {
            let theme = Theme::builtin(palette, true).with_interface_style(InterfaceStyle::Tiles);
            for focus in [0, 1] {
                let buffer = surface.draw(|frame| {
                    for i in 0..2 {
                        Pane::new("cpu")
                            .with_shortcut(Some('c'))
                            .focused(i == focus)
                            .render(frame, Rect::new(i * 20, 0, 20, 10), theme);
                    }
                });
                let pane = buffer[(2, 2)].bg;
                let gutter = buffer[(19, 2)].bg;
                assert_eq!(Some(pane), theme.base_style().bg);
                assert_ne!(pane, gutter, "{palette:?}");
                let key = &buffer[(2 + 20 * focus, 0)];
                assert_eq!(key.symbol(), "c");
                assert_eq!(Some(key.bg), theme.inverse(Role::Accent2).bg);
                assert_ne!(buffer[(2, 0)].bg, buffer[(22, 0)].bg);
                for (x, y) in (0..10)
                    .flat_map(|y| [0, 19, 20, 39].map(|x| (x, y)))
                    .chain((0..40).map(|x| (x, 9)))
                {
                    let cell = &buffer[(x, y)];
                    assert_eq!(cell.symbol(), " ");
                    assert_eq!(cell.bg, gutter);
                }
            }
        }
    }

    #[test]
    fn changing_interface_style_keeps_geometry_controls_and_title_targets() {
        let area = Rect::new(2, 1, 40, 8);
        let mut surface = Surface::new(44, 10);
        for style in InterfaceStyle::ALL {
            let theme = Theme::builtin(BuiltinTheme::Lavender, true).with_interface_style(style);
            let buffer = surface.draw(|frame| {
                let pane = Pane::new("files")
                    .focused(true)
                    .title_right("info")
                    .controls(Line::from("Path"));
                assert_eq!(pane.controls_area(area), Rect::new(4, 2, 36, 1));
                assert_eq!(pane.title_right_area(area), Some(Rect::new(35, 1, 6, 1)));
                assert_eq!(pane.render(frame, area, theme), Rect::new(4, 3, 36, 5));
            });
            assert_eq!(buffer[(36, 1)].symbol(), "i", "{style:?}");
            assert_eq!(buffer[(4, 2)].symbol(), "P", "{style:?}");
            assert_eq!(buffer[(42, 1)].symbol(), " ");
            assert_eq!(buffer[(2, 9)].symbol(), " ");
        }
    }

    #[test]
    fn summaries_do_not_recolor_the_ribbon_or_its_tip() {
        let theme = Theme::builtin(BuiltinTheme::Lavender, true)
            .with_interface_style(InterfaceStyle::Ribbon);
        let area = Rect::new(0, 0, 46, 5);
        let mut surface = Surface::new(46, 5);
        let buffer = surface.draw(|frame| {
            Pane::new("preview")
                .with_shortcut(Some('v'))
                .summary("README.md")
                .render(frame, area, theme);
        });
        let row = &buffer.content[..46];
        let tip = row
            .iter()
            .position(|cell| cell.symbol() == "\u{e0b0}")
            .unwrap();
        assert_eq!(row[tip].fg, row[tip - 1].bg);
        assert_eq!(row[tip].bg, row[tip + 1].bg);
        assert_eq!(row[4].fg, theme.base_style().fg.unwrap());
        assert_eq!(row[35].symbol(), "R");
        assert_eq!(row[35].fg, theme.style(Role::Muted).fg.unwrap());
    }

    #[test]
    fn app_headings_fit_terminal_cells_and_protect_the_title() {
        for style in InterfaceStyle::ALL {
            let theme = Theme::new(true).with_interface_style(style);
            for width in 0..=80 {
                let line =
                    theme.app_heading(width, "myr files", "資料 / very long path", "13 entries");
                assert!(line.width() <= usize::from(width), "{style:?}: {line}");
                if width >= 50 {
                    let text = line.to_string();
                    assert!(text.trim_end().ends_with("13 entries"), "{style:?}: {line}");
                    assert!(text.contains("資料"), "{style:?}: {line}");
                    if matches!(style, InterfaceStyle::Folio | InterfaceStyle::Commander) {
                        let title = if style == InterfaceStyle::Folio {
                            "M Y R   /   F I L E S"
                        } else {
                            "MYR FILES"
                        };
                        let (left, _) = text.split_once(title).unwrap();
                        assert_eq!(left.width(), (usize::from(width) - title.width()) / 2);
                    }
                }
            }
        }
    }

    #[test]
    fn rich_headings_signal_when_context_or_status_needs_a_compact_layout() {
        let status = Line::from("34 / 100");
        for style in InterfaceStyle::ALL {
            let theme = Theme::new(true).with_interface_style(style);
            assert!(
                theme
                    .try_app_heading(8, "myr app", "資料", &status)
                    .is_none()
            );
            for width in 1..=120 {
                let location = "資料 / a very long name";
                if let Some(heading) = theme.try_app_heading(width, "myr app", location, &status) {
                    let text = heading.to_string();
                    assert!(text.contains(location) && text.ends_with("34 / 100"));
                    assert!(heading.width() <= usize::from(width));
                } else {
                    assert!(width < 100, "{style:?} {width}");
                }
            }
        }
    }

    #[test]
    fn screen_bars_preserve_status_and_distinguish_interface_styles() {
        use crate::actions::{ActionCatalog, ActionDefinition, Shortcut};
        use crate::keys::{Action, Key};
        use InterfaceStyle::*;
        let actions = ActionCatalog::new(vec![
            ActionDefinition::new(Action::Down, "Move")
                .shortcut(Shortcut::new(vec![Key::char('j')])),
        ]);
        let mut surface = Surface::new(100, 4);
        for (style, title, mode, key) in [
            (Classic, "myr monitor · demo", "PANE · NORMAL", "j next"),
            (
                Ribbon,
                "  MYR MONITOR  \u{e0b0}  demo",
                "  NORMAL  \u{e0b0}",
                "j next",
            ),
            (Folio, "M Y R   /   M O N I T O R", " normal", "j next"),
            (Commander, "MYR MONITOR", " NORMAL ", " j "),
            (Desktop, " M  Monitor  /  demo", " NORMAL ", "[j] next"),
            (Tiles, "myr monitor  demo", " NORMAL ", "j next"),
        ] {
            let theme = Theme::builtin(BuiltinTheme::Lavender, true).with_interface_style(style);
            let header = theme
                .try_app_heading(
                    100,
                    "myr monitor",
                    "demo",
                    &theme.line("12 cores", Role::Accent),
                )
                .unwrap();
            let footer = actions.status_line(
                theme,
                100,
                "PANE · NORMAL",
                theme.line("LIVE", Role::Positive),
                &[(Action::Down, "next")],
            );
            assert!(header.to_string().contains(title), "{style:?}: {header}");
            assert!(header.to_string().ends_with("12 cores"));
            assert!(footer.to_string().starts_with(mode), "{style:?}: {footer}");
            assert!(footer.to_string().contains(key));
            let buffer = surface.draw(|frame| {
                theme.draw_backdrop(frame);
                theme.draw_header(frame, frame.area(), &header);
                theme.draw_footer(frame, frame.area(), &footer);
            });
            let live = (0..100)
                .find(|&x| buffer[(x, 3)].symbol() == "L" && buffer[(x + 1, 3)].symbol() == "I")
                .unwrap();
            assert_eq!(
                buffer[(live, 3)].fg,
                theme.style(Role::Positive).fg.unwrap()
            );
            let header_bg = match style {
                Ribbon | Desktop => theme.band().bg,
                Commander => theme.inverse(Role::Strong).bg,
                _ => None,
            };
            if let Some(bg) = header_bg {
                assert_eq!(buffer[(99, 0)].bg, bg, "{style:?}");
            }
            let summary = &buffer[(91, 0)];
            assert_ne!(summary.fg, summary.bg);
            if style != Commander {
                assert_eq!(summary.fg, theme.style(Role::Accent).fg.unwrap());
            }
        }
    }

    #[test]
    fn tiny_and_borderless_panes_keep_their_content_in_every_style() {
        let mut surface = Surface::new(16, 6);
        for style in InterfaceStyle::ALL {
            let theme = Theme::new(false).with_interface_style(style);
            for width in 0..=14 {
                surface.draw(|frame| {
                    let row = Rect::new(1, 0, width, 1);
                    theme.draw_header(frame, row, &Line::from("Heading"));
                    let area = Rect::new(1, 1, width, 3);
                    Pane::new("資料")
                        .title_right("i")
                        .render(frame, area, theme);
                    let plain = Rect::new(1, 4, width, 1);
                    let content = Pane::new("").borderless().render(frame, plain, theme);
                    assert_eq!(content, plain);
                    frame.render_widget("text", content);
                    theme.draw_footer(frame, Rect::new(1, 5, width, 1), &Line::from("Status"));
                    // The test backend can retain the trailing cell of a previous
                    // wide glyph. Check the frame before terminal diffing.
                    let buffer = frame.buffer_mut();
                    for y in 0..6 {
                        assert_eq!(
                            buffer[(1 + width, y)].symbol(),
                            " ",
                            "{style:?} at width {width}, row {y}"
                        );
                    }
                    if width > 0 {
                        assert_eq!(buffer[(1, 4)].symbol(), "t");
                    }
                });
            }
        }
    }
}
