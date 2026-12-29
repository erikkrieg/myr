use super::{AppSession, VisitWidgets};
use crate::{
    focus::PaneId,
    layout::{self, RoutedSession, ScreenNavigation, ScreenSession},
    screen::{Route, ScreenCatalog},
};

/// What happens to a pane when its visit is left. A failed or redundant
/// navigation always leaves it in place. Independent modals always block.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PaneNavigation {
    /// Require dismissal before leaving a floating pane. Grid focus is retained.
    #[default]
    Block,
    /// Close the float on departure and retain the underlying grid focus.
    Dismiss,
    /// Like `Dismiss`, but leave the specified pane focused if the dismissed
    /// pane itself was in the grid. Useful for a history picker.
    DismissTo(PaneId),
    /// Restore the active pane by ID in the destination layout when returning.
    Restore,
}

impl AppSession {
    /// Set how these panes participate in navigation across visits.
    pub fn set_pane_navigation(
        &mut self,
        panes: impl IntoIterator<Item = PaneId>,
        policy: PaneNavigation,
    ) {
        self.pane_navigation
            .extend(panes.into_iter().map(|id| (id, policy)));
    }

    /// Dismiss a temporary pane and resolve its opener against the current layout.
    /// Configure openers with [`Focus::set_temporary_panes`](crate::focus::Focus::set_temporary_panes).
    /// If the opener disappeared, keep a usable pane in the grid focused.
    pub fn dismiss_pane<V>(&mut self, screens: &mut ScreenSession<V>, id: PaneId) {
        let layout = screens.screen.layout();
        let focus = &mut screens.focus;
        let size = self.size();
        screens.input.reset();
        let mut next = focus.take_origin(id);
        while let Some(from) = next {
            if self.host.open_from(from, layout, size, focus, None) {
                return;
            }
            next = focus.take_origin(from);
        }
        self.host.close(focus);
        if focus.is_focused(id) || layout.focus_target(focus, focus.context().pane).is_none() {
            for pane in layout.select(size).panes() {
                if pane.id != id && focus.focus_from(pane.id, None) {
                    break;
                }
            }
        }
    }

    /// Prepare a destination's focus, bindings and widgets before changing history.
    /// Returns `Ok(false)` for a missing history entry or the current destination.
    ///
    /// Myr calls the setup registered with [`Self::start_with_router`] for the
    /// destination, including Back and Forward. The binding callback
    /// receives a read-only route and mutable visit state. Use `|_, state, settings|
    /// settings.configure(state)` if the state implements
    /// [`PaneWidgets`](layout::PaneWidgets). Otherwise pass your usual selector
    /// to [`VisitWidgets::configure`]. Keep any other mutations until after success.
    /// A failed setup, load or widget check preserves the route, focus and history.
    pub fn navigate<R: Route, S>(
        &mut self,
        screens: &mut RoutedSession<R, S>,
        navigation: ScreenNavigation<R>,
        catalog: &impl ScreenCatalog<Route = R, State = S>,
        bind: impl FnOnce(&R, &mut S, VisitWidgets<'_>) -> Result<(), layout::Error>,
    ) -> Result<bool, String> {
        let setup = screens.visits.setup.clone().ok_or(
            "Use AppSession::start_with_router for managed navigation or call RoutedSession::navigate",
        )?;
        let has_path = self.runtime.path().is_some();
        let previous = screens.current_id();
        let active = self.active_pane(screens);
        let policy = self
            .pane_navigation
            .get(&active)
            .copied()
            .unwrap_or_default();
        let blocked = self.host.has_modal()
            || (self.host.floating().is_some() && policy == PaneNavigation::Block);
        let changed = screens.navigate_inner(
            navigation,
            catalog,
            self.runtime.configuration(),
            blocked,
            |route, screen| setup(route, screen, has_path),
            |route, state, screen| {
                bind(route, state, VisitWidgets::new(&mut self.utilities, screen))
                    .map_err(|error| error.to_string())
            },
        )?;
        if changed {
            if let Some((_, Some(saved))) = screens.visits.router.retained(previous) {
                saved.resume_pane = match policy {
                    PaneNavigation::Restore => Some(active),
                    PaneNavigation::DismissTo(pane) if self.host.floating().is_none() => Some(pane),
                    _ => None,
                };
            }
            self.host.close(&mut screens.focus);
            if let Some(id) = screens.focus.resume_pane.take() {
                self.host.open_from(
                    id,
                    screens.screen.layout(),
                    self.size(),
                    &mut screens.focus,
                    None,
                );
            }
            self.utilities.reset_origin(self.active_pane(screens));
        }
        Ok(changed)
    }
}
