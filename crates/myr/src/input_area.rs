use crate::{
    focus::PaneId,
    input::TextInput,
    pane::{self, Pane, Placement},
    theme::{Role, Theme},
};
use ratatui::{
    Frame,
    layout::{Margin, Rect},
    widgets::{Clear, Paragraph},
};
use std::collections::BTreeMap;
use unicode_width::UnicodeWidthStr;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InputScope {
    Screen,
    Pane,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OverlayStyle {
    Bottom,
    Floating,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InputPresentation {
    Reserved,
    /// Uses the pane border; without one, reserves the bottom row instead.
    BottomBorder,
    Overlay(OverlayStyle),
}
impl InputPresentation {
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InputPlacement {
    pub scope: InputScope,
    pub presentation: InputPresentation,
}
impl InputPlacement {
    pub const fn bottom_border() -> Self {
        Self {
            scope: InputScope::Pane,
            presentation: InputPresentation::BottomBorder,
        }
    }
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
    pub fn placement_for(&self, screen: &Screen) -> InputPlacement {
        self.screens.get(screen).copied().unwrap_or(self.app)
    }
    pub fn placement_for_pane(&self, screen: &Screen, pane: PaneId) -> InputPlacement {
        self.panes
            .get(screen)
            .and_then(|panes| panes.get(&pane))
            .copied()
            .unwrap_or_else(|| self.placement_for(screen))
    }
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
    pub surface: Rect,
    pub input: Rect,
}
impl CompletionLayout {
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

#[derive(Clone, Copy)]
pub struct InputLine<'a> {
    pub title: &'a str,
    pub prefix: &'a str,
    pub presentation: InputPresentation,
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
        Self {
            presentation: InputPresentation::BottomBorder,
            ..*self
        }
        .render(frame, pane.inner(Margin::new(1, 0)), input, theme)
    }

    /// Render within input-safe bounds, such as those returned by `InputRegions`.
    /// For a whole bordered pane, use `render_on_border` to exclude the corners.
    /// Border inputs grow with their text, leaving the rest of the border untouched.
    pub fn render(&self, frame: &mut Frame, bounds: Rect, input: &TextInput, theme: Theme) -> Rect {
        let floating = self.presentation == InputPresentation::Overlay(OverlayStyle::Floating);
        let surface = if floating {
            Placement::Center {
                width: 80,
                height: 3,
            }
            .area(bounds)
        } else {
            let mut line = bottom_line(bounds);
            if self.presentation == InputPresentation::BottomBorder {
                // Include padding on both sides and one cell for the caret.
                line.width = (self.prefix.width() + input.value().width() + 3)
                    .min(usize::from(line.width)) as u16;
            }
            line
        };
        frame.render_widget(Clear, surface);
        theme.background(frame, surface);
        let line = if floating {
            Pane::new(self.title)
                .focused(self.active)
                .render(frame, surface, theme)
        } else if self.presentation == InputPresentation::BottomBorder {
            surface.inner(Margin::new(1, 0))
        } else {
            surface
        };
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
    pub body: Rect,
    bounds: Rect,
    presentation: InputPresentation,
}
impl InputArea {
    pub fn new(
        placement: InputPlacement,
        outer: Rect,
        body: Rect,
        bordered: bool,
        screen: Rect,
    ) -> Self {
        let id = PaneId("input");
        let mut regions = InputRegions::new(placement, screen);
        let body = if bordered {
            regions.bordered_pane_content(&[id], outer, body)
        } else {
            regions.pane_content(&[id], body)
        };
        let bounds = if bordered
            && placement.scope == InputScope::Pane
            && placement.presentation == InputPresentation::BottomBorder
        {
            outer.inner(Margin::new(1, 0))
        } else {
            regions.bounds(placement.scope, id)
        };
        Self {
            body,
            bounds,
            presentation: placement.presentation,
        }
    }
    pub fn render(
        &self,
        frame: &mut Frame,
        input: &TextInput,
        prefix: &str,
        active: bool,
        theme: Theme,
    ) {
        InputLine {
            title: "filter",
            prefix,
            presentation: self.presentation,
            active,
        }
        .render(frame, self.bounds, input, theme);
    }
}

pub(crate) fn input_presentation(
    values: &crate::layout::Options,
) -> Result<InputPresentation, crate::layout::Error> {
    Ok(values
        .choice(&[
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
        ])?
        .value)
}
