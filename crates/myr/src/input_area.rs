use crate::{
    focus::PaneId,
    input::TextInput,
    pane::{self, Pane, Placement},
    theme::{InterfaceStyle, Role, Theme},
    widget::View,
};
use ratatui::{
    Frame,
    layout::{Margin, Rect},
    text::{Line, Span},
    widgets::{Clear, Paragraph},
};
use std::collections::BTreeMap;
use unicode_width::UnicodeWidthStr;

/// The area that anchors a command or filter prompt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InputScope {
    /// Use the screen bounds shared by all panes.
    Screen,
    /// Use the bounds of the pane that opened the prompt.
    Pane,
}

/// Position of an input overlay within its bounds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OverlayStyle {
    /// Cover the bottom row of the chosen area.
    Bottom,
    /// Center the prompt in a bordered pane within the chosen area.
    Floating,
}

/// How a prompt shares its area with the underlying content.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InputPresentation {
    /// Set aside the bottom row for input when laying out content.
    Reserved,
    /// Uses the pane border; without one, reserves the bottom row instead.
    BottomBorder,
    /// Draw over the content without reducing the space available for layout.
    Overlay(OverlayStyle),
}
impl InputPresentation {
    /// Returns the remaining content bounds. `Reserved` and `BottomBorder` take
    /// one bottom row if available. Overlays leave `area` intact.
    pub fn content(self, area: Rect) -> Rect {
        Rect {
            height: area.height.saturating_sub(u16::from(matches!(
                self,
                Self::Reserved | Self::BottomBorder
            ))),
            ..area
        }
    }
}

/// Placement policy for a command or filter prompt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InputPlacement {
    /// The screen or pane that supplies the prompt bounds.
    pub scope: InputScope,
    /// Whether to reserve a row, use a border or overlay the content.
    pub presentation: InputPresentation,
}
impl InputPlacement {
    /// Places input on the originating pane's bottom border, reserving its last
    /// content row when the pane has no border.
    pub const fn bottom_border() -> Self {
        Self {
            scope: InputScope::Pane,
            presentation: InputPresentation::BottomBorder,
        }
    }
    /// Reserves a bottom row for input within `scope`.
    pub const fn reserved(scope: InputScope) -> Self {
        Self {
            scope,
            presentation: InputPresentation::Reserved,
        }
    }
}

/// Compiled command/filter policy: pane overrides screen, then app default.
#[derive(Clone, Debug)]
pub struct InputConfig<Screen: Ord> {
    app: InputPlacement,
    screens: BTreeMap<Screen, InputPlacement>,
    panes: BTreeMap<Screen, BTreeMap<PaneId, InputPlacement>>,
}
impl<Screen: Ord> InputConfig<Screen> {
    /// Builds a placement policy from an application default and per-screen overrides.
    pub fn new(
        app: InputPlacement,
        screens: impl IntoIterator<Item = (Screen, InputPlacement)>,
    ) -> Self {
        Self {
            app,
            screens: screens.into_iter().collect(),
            panes: BTreeMap::new(),
        }
    }
    /// Adds overrides keyed by screen and pane. The last placement for each pair wins.
    pub fn with_panes(
        mut self,
        panes: impl IntoIterator<Item = (Screen, PaneId, InputPlacement)>,
    ) -> Self {
        for (screen, pane, placement) in panes {
            self.panes
                .entry(screen)
                .or_default()
                .insert(pane, placement);
        }
        self
    }
    /// Returns the screen's placement or the application default.
    pub fn placement_for(&self, screen: &Screen) -> InputPlacement {
        self.screens.get(screen).copied().unwrap_or(self.app)
    }
    /// Returns the pane override on `screen`, falling back to the screen placement
    /// and then the application default.
    pub fn placement_for_pane(&self, screen: &Screen, pane: PaneId) -> InputPlacement {
        self.panes
            .get(screen)
            .and_then(|panes| panes.get(&pane))
            .copied()
            .unwrap_or_else(|| self.placement_for(screen))
    }
    /// Creates input regions for this frame using `area` and the overrides for
    /// `screen`. Register panes as you lay them out.
    pub fn regions_for(&self, screen: &Screen, area: Rect) -> InputRegions {
        InputRegions {
            overrides: self.panes.get(screen).cloned().unwrap_or_default(),
            ..InputRegions::new(self.placement_for(screen), area)
        }
    }
}

#[derive(Clone, Copy)]
struct PaneRegion {
    content: Rect,
    bottom_border: Option<Rect>,
}

/// Register pane geometry each frame; input never changes the pane's outer bounds.
pub struct InputRegions {
    placement: InputPlacement,
    overrides: BTreeMap<PaneId, InputPlacement>,
    screen: Rect,
    panes: BTreeMap<PaneId, PaneRegion>,
}
impl InputRegions {
    /// Uses `screen` as the full bounds for this frame, with no panes registered yet.
    pub fn new(placement: InputPlacement, screen: Rect) -> Self {
        Self {
            placement,
            overrides: BTreeMap::new(),
            screen,
            panes: BTreeMap::new(),
        }
    }
    fn placement_for(&self, origin: PaneId) -> InputPlacement {
        self.overrides
            .get(&origin)
            .copied()
            .unwrap_or(self.placement)
    }
    /// Returns the area for laying out panes. Reserves one bottom row if any
    /// screen-scoped placement needs it, including a pane override.
    pub fn screen_content(&self) -> Rect {
        self.overrides
            .values()
            .chain(std::iter::once(&self.placement))
            .filter(|placement| placement.scope == InputScope::Screen)
            .map(|placement| placement.presentation.content(self.screen))
            .min_by_key(|area| area.height)
            .unwrap_or(self.screen)
    }
    /// Borderless panes reserve an interior row when BottomBorder is requested.
    pub fn pane_content(&mut self, ids: &[PaneId], area: Rect) -> Rect {
        self.register_pane(
            ids,
            PaneRegion {
                content: area,
                bottom_border: None,
            },
        )
    }
    /// Registers one bordered pane for all `ids`. Returns `content` clipped to `outer`
    /// with room for any reserved input row. A `BottomBorder` prompt uses the border
    /// without taking a row from the interior.
    pub fn bordered_pane_content(&mut self, ids: &[PaneId], outer: Rect, content: Rect) -> Rect {
        let content = content.intersection(outer);
        let bottom_border =
            (!outer.is_empty()).then(|| Rect::new(content.x, outer.bottom() - 1, content.width, 1));
        self.register_pane(
            ids,
            PaneRegion {
                content,
                bottom_border,
            },
        )
    }
    fn register_pane(&mut self, ids: &[PaneId], region: PaneRegion) -> Rect {
        let mut available = region.content;
        for id in ids {
            self.panes.insert(*id, region);
            let placement = self.placement_for(*id);
            if placement.scope == InputScope::Pane
                && !(placement.presentation == InputPresentation::BottomBorder
                    && region.bottom_border.is_some())
            {
                available.height = available
                    .height
                    .min(placement.presentation.content(region.content).height);
            }
        }
        available
    }
    /// Returns the full screen for `InputScope::Screen`. For `InputScope::Pane`,
    /// returns the registered content bounds for `origin`, extended to include the
    /// bottom border when used for input. An unregistered pane yields an empty rectangle.
    pub fn bounds(&self, scope: InputScope, origin: PaneId) -> Rect {
        match scope {
            InputScope::Screen => self.screen,
            InputScope::Pane => {
                let Some(region) = self.panes.get(&origin) else {
                    return Rect::default();
                };
                if self.placement_for(origin).presentation == InputPresentation::BottomBorder
                    && let Some(border) = region.bottom_border
                {
                    Rect {
                        height: border.bottom().saturating_sub(region.content.y),
                        ..region.content
                    }
                } else {
                    region.content
                }
            }
        }
    }
}

/// Completion results overlay the content above the input; reserved content does not jump.
#[derive(Clone, Copy, Debug)]
pub struct CompletionLayout {
    /// Full overlay rectangle, including the prompt and completion results.
    pub surface: Rect,
    /// Bottom row of `surface` for the prompt, empty when the area has zero height.
    pub input: Rect,
}
impl CompletionLayout {
    /// Fits `results_height` rows plus a title, footer and prompt against the bottom
    /// of `area`, capping the total height at the available space.
    pub fn new(area: Rect, results_height: u16) -> Self {
        let height = results_height.saturating_add(3).min(area.height);
        Self {
            surface: Rect::new(area.x, area.bottom() - height, area.width, height),
            input: bottom_line(area),
        }
    }
}
fn bottom_line(area: Rect) -> Rect {
    Rect::new(
        area.x,
        area.bottom().saturating_sub(area.height.min(1)),
        area.width,
        area.height.min(1),
    )
}

/// Presentation and focus settings for drawing a single line of input.
#[derive(Clone, Copy)]
pub struct InputLine<'a> {
    /// Pane title shown only for a floating prompt.
    pub title: &'a str,
    /// Prompt text drawn before the value. Its cell width reduces the space for editing.
    pub prefix: &'a str,
    /// Position and style of the prompt within the supplied bounds.
    pub presentation: InputPresentation,
    /// Whether to keep the cursor in view and display it when space permits.
    pub active: bool,
}
impl InputLine<'_> {
    /// Render on a pane's bottom border, preserving both corner cells.
    pub fn render_on_border(
        &self,
        frame: &mut Frame,
        pane: Rect,
        input: &TextInput,
        theme: Theme,
    ) -> Rect {
        let area = InputArea::for_border(pane, Rect::default(), theme);
        area.prepare_line(frame, theme, self.title, self.prefix, self.active)
            .render(frame, area.bounds, input, theme)
    }

    /// Render within input-safe bounds, such as those returned by `InputRegions`.
    /// For a whole bordered pane, use `render_on_border` to exclude the corners.
    /// Border inputs grow with their text, leaving the rest of the border untouched.
    pub fn render(&self, frame: &mut Frame, bounds: Rect, input: &TextInput, theme: Theme) -> Rect {
        self.render_with_status(frame, bounds, input, theme, Span::default())
    }

    fn render_with_status(
        &self,
        frame: &mut Frame,
        bounds: Rect,
        input: &TextInput,
        theme: Theme,
        status: Span<'_>,
    ) -> Rect {
        let floating = self.presentation == InputPresentation::Overlay(OverlayStyle::Floating);
        let border = self.presentation == InputPresentation::BottomBorder;
        let surface = if floating {
            Placement::Center {
                width: 80,
                height: 3,
            }
            .area(bounds)
        } else {
            let mut line = bottom_line(bounds);
            if border {
                // Allow one cell for the caret and one for padding on either side.
                let width = self.prefix.width() + input.value().width() + 3 + status.width();
                line.width = width.min(usize::from(line.width)) as u16;
            }
            line
        };
        frame.render_widget(Clear, surface);
        match theme.interface_style() {
            InterfaceStyle::Ribbon | InterfaceStyle::Desktop if border => {
                frame.buffer_mut().set_style(surface, theme.band())
            }
            _ => theme.background(frame, surface),
        }
        let mut line = if floating {
            Pane::new(self.title)
                .focused(self.active)
                .render(frame, surface, theme)
        } else if border {
            surface.inner(Margin::new(1, 0))
        } else {
            surface
        };
        let count = status.width();
        if count > 0 && !line.is_empty() {
            let value = input.value().width();
            let fixed = self.prefix.width() + 1;
            // Preserve the caret and up to one wide glyph before including the count.
            if fixed + value.min(2) + count <= usize::from(line.width) {
                line.width = (fixed + value).min(usize::from(line.width) - count) as u16;
                frame.render_widget(status, Rect::new(line.right(), line.y, count as u16, 1));
                line.width -= u16::from(!self.active);
            }
        }
        let width = self.prefix.width().min(usize::from(line.width)) as u16;
        frame.render_widget(
            Paragraph::new(theme.line(self.prefix, Role::Accent)),
            Rect { width, ..line },
        );
        pane::input(
            frame,
            Rect::new(
                line.x + width,
                line.y,
                line.width - width,
                line.height.min(1),
            ),
            input,
            self.active,
            theme,
        );
        surface
    }
}

/// Places a widget's input without consuming the pane's border corners.
pub struct InputArea {
    /// Rectangle available to the widget after reserving any pane input row.
    pub body: Rect,
    bounds: Rect,
    presentation: InputPresentation,
    edge: Option<Rect>,
}
impl InputArea {
    /// Places a widget prompt using the surrounding pane's style and footer bounds.
    pub fn for_view(placement: InputPlacement, view: View, screen: Rect) -> Self {
        if placement == InputPlacement::bottom_border() && view.bordered {
            return Self::for_border(view.outer, view.area, view.theme);
        }
        Self::new(placement, view.outer, view.area, view.bordered, screen)
    }

    pub(crate) fn for_border(mut outer: Rect, mut body: Rect, theme: Theme) -> Self {
        if theme.inset_pane_edge() {
            outer.height = outer.height.saturating_sub(1);
            body.height = body
                .height
                .min(outer.bottom().saturating_sub(1).saturating_sub(body.y));
        }
        Self::on_edge(outer, body.intersection(outer))
    }

    fn on_edge(outer: Rect, body: Rect) -> Self {
        let edge = if outer.height > 1 {
            bottom_line(outer)
        } else {
            Rect::default()
        };
        Self {
            body,
            bounds: edge.inner(Margin::new(1, 0)),
            presentation: InputPresentation::BottomBorder,
            edge: Some(edge),
        }
    }

    /// Computes prompt bounds and the usable `body` inside the pane's `outer` rectangle.
    /// Set `bordered` if the pane has a border. For input placed on `screen`, reserve
    /// any required row when laying out the screen.
    pub fn new(
        placement: InputPlacement,
        outer: Rect,
        body: Rect,
        bordered: bool,
        screen: Rect,
    ) -> Self {
        let body = if bordered {
            body.intersection(outer)
        } else {
            body
        };
        let presentation = placement.presentation;
        if placement.scope == InputScope::Screen {
            return Self {
                body,
                bounds: screen,
                presentation,
                edge: None,
            };
        }
        if bordered && presentation == InputPresentation::BottomBorder {
            return Self::on_edge(outer, body);
        }
        let presentation = match presentation {
            InputPresentation::BottomBorder => InputPresentation::Reserved,
            other => other,
        };
        Self {
            body: presentation.content(body),
            bounds: body,
            presentation,
            edge: None,
        }
    }

    pub(crate) fn filter(
        frame: &mut Frame,
        view: &mut View,
        screen: Rect,
        placement: InputPlacement,
        editing: bool,
        hint: impl FnOnce(Theme) -> Option<Line<'static>>,
    ) -> (Option<Self>, Rect) {
        if view.focused && editing {
            let editor = Self::for_view(placement, *view, screen);
            view.area = editor.body;
            return (Some(editor), Rect::default());
        }
        let Some(hint) = hint(view.theme) else {
            return (None, Rect::default());
        };
        // An idle hint stays in its pane even when the editor opens over the screen.
        let anchor = if placement == InputPlacement::reserved(InputScope::Pane) {
            placement
        } else {
            InputPlacement::bottom_border()
        };
        let area = Self::for_view(anchor, *view, screen);
        view.area = area.body;
        let mut row = area.controls_row(frame, view.theme);
        if row.is_empty() {
            return (None, Rect::default());
        }
        let mut line = crate::table::clip(&hint, usize::from(row.width));
        row.width = line.width().min(usize::from(row.width)) as u16;
        let target = row;
        if area.edge.is_some() {
            row.x -= 1;
            row.width += 2;
            line.spans.insert(0, Span::raw(" "));
            line.spans.push(Span::raw(" "));
        }
        frame.render_widget(Paragraph::new(line), row);
        (None, target)
    }

    pub(crate) fn controls_row(&self, frame: &mut Frame, theme: Theme) -> Rect {
        if let Some(edge) = self.edge {
            pane::prepare_bottom_edge(frame, edge, theme);
            self.bounds.inner(Margin::new(1, 0))
        } else {
            bottom_line(self.bounds)
        }
    }
    /// Draws the prompt and value, showing the cursor when `active` and space permits.
    /// Floating prompts use the title `filter`.
    pub fn render(
        &self,
        frame: &mut Frame,
        input: &TextInput,
        prefix: &str,
        active: bool,
        theme: Theme,
    ) {
        self.render_with_status(frame, input, prefix, active, theme, Span::default());
    }

    pub(crate) fn render_with_status(
        &self,
        frame: &mut Frame,
        input: &TextInput,
        prefix: &str,
        active: bool,
        theme: Theme,
        status: Span<'_>,
    ) {
        self.prepare_line(frame, theme, "filter", prefix, active)
            .render_with_status(frame, self.bounds, input, theme, status);
    }

    pub(crate) fn render_command(
        &self,
        frame: &mut Frame,
        input: &TextInput,
        active: bool,
        theme: Theme,
    ) -> Rect {
        self.prepare_line(frame, theme, "Command", ": ", active)
            .render(frame, self.bounds, input, theme)
    }

    fn prepare_line<'a>(
        &self,
        frame: &mut Frame,
        theme: Theme,
        title: &'a str,
        prefix: &'a str,
        active: bool,
    ) -> InputLine<'a> {
        if let Some(edge) = self.edge {
            pane::prepare_bottom_edge(frame, edge, theme);
        }
        InputLine {
            title,
            prefix,
            presentation: self.presentation,
            active,
        }
    }
}

const INPUT_STYLES: &[(&str, InputPresentation)] = &[
    ("reserved", InputPresentation::Reserved),
    ("bottomBorder", InputPresentation::BottomBorder),
    (
        "bottomOverlay",
        InputPresentation::Overlay(OverlayStyle::Bottom),
    ),
    (
        "floating",
        InputPresentation::Overlay(OverlayStyle::Floating),
    ),
];

#[cfg(feature = "layout-config")]
pub(crate) fn input_descriptor() -> crate::layout::catalog::Setting {
    crate::layout::catalog::Setting::choice("input", INPUT_STYLES, "How to display the input")
}

pub(crate) fn input_presentation(
    values: &crate::layout::Options,
) -> Result<InputPresentation, crate::layout::Error> {
    Ok(values.choice(INPUT_STYLES)?.value)
}

pub(crate) fn filter_settings<T: Send + Sync + 'static>(
    make: fn(bool, InputPlacement) -> T,
) -> crate::layout::WidgetSettings {
    use crate::layout::{Options, WidgetSettings};
    const LOCATIONS: &[(&str, InputScope)] =
        &[("pane", InputScope::Pane), ("screen", InputScope::Screen)];
    let settings = WidgetSettings::new(
        Options::object([
            (
                "filter",
                Options::object([("enable", true.into()), ("location", "pane".into())]),
            ),
            ("input", "bottomBorder".into()),
        ]),
        move |values| {
            values.only(&["filter", "input"])?;
            let filter = values.get("filter")?;
            filter.only(&["enable", "location"])?;
            Ok(make(
                filter.get("enable")?.boolean()?.value,
                InputPlacement {
                    scope: filter.get("location")?.choice(LOCATIONS)?.value,
                    presentation: input_presentation(values.get("input")?)?,
                },
            ))
        },
    );
    #[cfg(feature = "layout-config")]
    let settings = {
        use crate::layout::catalog::{Kind, Setting};
        settings.with_catalog_settings([
            Setting::new("filter", Kind::Object, "Filter controls"),
            Setting::new("enable", Kind::Boolean, "Allow filtering").under("filter"),
            Setting::choice("location", LOCATIONS, "Where to show the filter").under("filter"),
            input_descriptor(),
        ])
    };
    settings
}
