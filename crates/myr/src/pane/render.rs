use super::{PaneHost, Presentation};
use crate::{
    focus::{Focus, PaneId, Target},
    layout::{ArrangeError, ResolvedScreen},
    theme::Theme,
};
#[cfg(feature = "layout-config")]
use crate::{
    interaction::UtilityPanes,
    layout::{ConfigSession, Error, PaneSettings},
};
use ratatui::{
    Frame,
    layout::{Rect, Size},
};

/// Geometry prepared for one draw. Owns no widgets or configuration borrows, so the
/// draw callback can borrow the application's state freely. Rebuild each frame.
#[must_use]
pub struct PaneFrame {
    fixed: Vec<Target>,
    floating: Option<(PaneId, Rect)>,
    pub(crate) footer_gap: Option<u16>,
    focused: PaneId,
    error: Option<ArrangeError>,
}

/// One pane's identity and presentation, supplied in fixed-then-floating order.
#[derive(Clone, Copy)]
pub struct PaneRender {
    /// Stable ID for looking up the pane's settings and retained widget.
    pub id: PaneId,
    /// Bounds, focus state, and theme for this pane in the current frame.
    pub presentation: Presentation,
}
#[cfg(feature = "layout-config")]
impl PaneRender {
    /// Draw framework content first, then optional help/commands. `None` leaves
    /// rendering to the app; `Some(Err(_))` is handled content with a settings error.
    pub fn draw_builtin(
        self,
        frame: &mut Frame,
        settings: &PaneSettings,
        session: &mut ConfigSession,
        utilities: Option<&mut UtilityPanes>,
    ) -> Option<Result<(), Error>> {
        if session.draw_pane(frame, self.id, settings, self.presentation) {
            return Some(Ok(()));
        }
        utilities.and_then(|panes| panes.draw(frame, self.id, settings, self.presentation))
    }
}
impl PaneFrame {
    #[cfg(feature = "layout-config")]
    pub(crate) fn fit_float(&mut self, focus: &mut Focus, limit: Size) {
        if let Some((id, area)) = &mut self.floating {
            let width = area.width.min(limit.width);
            let height = area.height.min(limit.height);
            area.x += (area.width - width) / 2;
            area.y += (area.height - height) / 2;
            area.width = width;
            area.height = height;
            focus.set_area(*id, *area);
        }
    }

    /// Fixed panes in draw order, including non-focusable panes. Excludes the
    /// active float and unavailable panes. Empty when the fixed layout cannot fit.
    /// Composite app content can inspect these rectangles without arranging the layout again.
    pub fn fixed_targets(&self) -> &[Target] {
        &self.fixed
    }

    /// A failed fixed layout does not prevent an active floating pane from drawing.
    /// The app can paint its own resize message before calling `draw`.
    pub fn error(&self) -> Option<&ArrangeError> {
        self.error.as_ref()
    }
    /// Draw without resizing app chrome. `entered` is false in screen-level Pane
    /// mode; other modes let the focused widget show its active treatment.
    pub fn draw(
        self,
        frame: &mut Frame,
        theme: Theme,
        entered: bool,
        mut draw: impl FnMut(&mut Frame, PaneRender),
    ) {
        for target in &self.fixed {
            let mut theme = theme;
            theme.gutter_below = self.footer_gap == Some(target.area.bottom());
            draw(
                frame,
                self.pane(target.id, target.area, frame.area(), theme, entered),
            );
        }
        if let Some((id, area)) = self.floating {
            super::overlays::clear(frame, area);
            draw(frame, self.pane(id, area, frame.area(), theme, entered));
        }
    }
    fn pane(
        &self,
        id: PaneId,
        area: Rect,
        screen: Rect,
        theme: Theme,
        entered: bool,
    ) -> PaneRender {
        #[cfg(feature = "layout-config")]
        crate::clipboard::frame::drawing_pane(id, area);
        let focused = self.focused == id;
        PaneRender {
            id,
            presentation: Presentation {
                area,
                screen,
                theme,
                focused,
                active: focused && entered,
            },
        }
    }
}
impl<W> PaneHost<W> {
    /// Arrange fixed panes and the active float, registering both scopes' hit areas.
    /// `terminal` selects responsive variants; `area` excludes app headers/footers.
    /// Supply an area inside the frame and consume the result during the same draw.
    pub fn prepare(
        &mut self,
        screen: &ResolvedScreen,
        terminal: Size,
        area: Rect,
        focus: &mut Focus,
    ) -> PaneFrame {
        self.prepare_anchored(screen, terminal, area, focus, None)
    }

    /// Place the active float relative to a fixed pane in this frame. With no
    /// visible anchor, the float uses the entire content area as in [`Self::prepare`].
    pub fn prepare_anchored(
        &mut self,
        screen: &ResolvedScreen,
        terminal: Size,
        area: Rect,
        focus: &mut Focus,
        anchor: Option<PaneId>,
    ) -> PaneFrame {
        let (fixed, error) = match self.arrange(screen.layout(), terminal, area, focus) {
            Ok(targets) => (targets, None),
            Err(error) => (Vec::new(), Some(error)),
        };
        let floating = self.floating().and_then(|id| {
            screen.pane(id).map(|settings| {
                let bounds = anchor
                    .and_then(|anchor| fixed.iter().find(|target| target.id == anchor))
                    .map_or(area, |target| target.area);
                let rect = settings.floating.area(bounds);
                self.focus_mut(focus).set_area(id, rect);
                (id, rect)
            })
        });
        PaneFrame {
            fixed,
            floating,
            footer_gap: None,
            focused: self.focus(focus).context().pane,
            error,
        }
    }
}
