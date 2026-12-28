use super::{AppSession, VisitWidgets};
use crate::{
    layout::{self, ResolvedScreen, ScreenNavigation, ScreenSession, ScreenSetup},
    screen::{Route, Router, Screen, ScreenCatalog},
};

impl AppSession {
    /// Prepare a destination's focus, bindings and widgets before changing history.
    /// Returns `Ok(false)` for a missing history entry or the current destination.
    ///
    /// Reuse the setup function from [`Self::start_with_router`]. The last callback
    /// receives the new or retained visit. Finish with `|visit, settings|
    /// settings.configure(&mut visit.state)` if the state implements
    /// [`PaneWidgets`](layout::PaneWidgets). Otherwise pass your usual selector
    /// to [`VisitWidgets::configure`]. Keep any other mutations until after success.
    /// A failed setup, load or widget check preserves the route, focus and history.
    pub fn navigate<R: Route, S>(
        &mut self,
        screens: &mut ScreenSession,
        router: &mut Router<R, S>,
        navigation: ScreenNavigation<R>,
        catalog: &impl ScreenCatalog<Route = R, State = S>,
        setup: impl FnOnce(&R, &ResolvedScreen, bool) -> Result<ScreenSetup, String>,
        bind: impl FnOnce(&mut Screen<R, S>, VisitWidgets<'_>) -> Result<(), layout::Error>,
    ) -> Result<bool, String> {
        let has_path = self.runtime.path().is_some();
        screens.navigate_with(
            router,
            navigation,
            catalog,
            (self.runtime.configuration(), &self.host),
            |route, screen| setup(route, screen, has_path),
            |visit, screen| {
                bind(visit, VisitWidgets::new(&mut self.utilities, screen))
                    .map_err(|error| error.to_string())
            },
        )
    }

    /// As [`Self::navigate`], but always load a fresh visit, even to the
    /// same route. Use this to revisit a heading after scrolling away.
    pub fn open_visit<R: Route, S>(
        &mut self,
        screens: &mut ScreenSession,
        router: &mut Router<R, S>,
        route: R,
        catalog: &impl ScreenCatalog<Route = R, State = S>,
        setup: impl FnOnce(&R, &ResolvedScreen, bool) -> Result<ScreenSetup, String>,
        bind: impl FnOnce(&mut Screen<R, S>, VisitWidgets<'_>) -> Result<(), layout::Error>,
    ) -> Result<(), String> {
        let has_path = self.runtime.path().is_some();
        screens.visit_with(
            router,
            route,
            catalog,
            (self.runtime.configuration(), &self.host),
            |route, screen| setup(route, screen, has_path),
            |visit, screen| {
                bind(visit, VisitWidgets::new(&mut self.utilities, screen))
                    .map_err(|error| error.to_string())
            },
        )
    }
}
