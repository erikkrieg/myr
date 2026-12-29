use super::{AppSession, VisitWidgets};
use crate::{
    layout::{self, ResolvedScreen, RoutedSession, ScreenNavigation, ScreenSetup},
    screen::{Route, ScreenCatalog},
};

impl AppSession {
    /// Prepare a destination's focus, bindings and widgets before changing history.
    /// Returns `Ok(false)` for a missing history entry or the current destination.
    ///
    /// Reuse the setup function from [`Self::start_with_router`]. The last callback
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
        setup: impl FnOnce(&R, &ResolvedScreen, bool) -> Result<ScreenSetup, String>,
        bind: impl FnOnce(&R, &mut S, VisitWidgets<'_>) -> Result<(), layout::Error>,
    ) -> Result<bool, String> {
        let has_path = self.runtime.path().is_some();
        screens.navigate(
            navigation,
            catalog,
            self.runtime.configuration(),
            &self.host,
            |route, screen| setup(route, screen, has_path),
            |route, state, screen| {
                bind(route, state, VisitWidgets::new(&mut self.utilities, screen))
                    .map_err(|error| error.to_string())
            },
        )
    }
}
