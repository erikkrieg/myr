use super::{Configuration, ResolvedScreen};
use crate::{
    actions::ActionCatalog,
    focus::{Focus, PaneId},
    interaction::InputDispatcher,
    keys::{DefaultBindings, Keymap, KeymapOptions},
    navigation::HistoryEntryId,
    pane::PaneHost,
    screen::{Route, Router, Screen, ScreenCatalog},
};
use std::collections::{BTreeMap, BTreeSet};

/// App-supplied actions, bindings and preferred initial pane for a configured screen.
pub struct ScreenSetup {
    /// Actions the host exposes for this route and screen.
    pub actions: ActionCatalog,
    /// Bindings to install in the input dispatcher when this screen becomes active.
    pub keymap: Keymap,
    /// Preferred pane for a fresh visit. `None` selects the first focusable target.
    pub initial_focus: Option<PaneId>,
}
impl ScreenSetup {
    /// Use the supplied actions and bindings with the layout's default focus order.
    pub fn new(actions: ActionCatalog, keymap: Keymap) -> Self {
        Self {
            actions,
            keymap,
            initial_focus: None,
        }
    }
    /// Use the catalog's shortcuts with application quit, common commands
    /// and pane navigation. See [`Self::standard_with`] for counts or extra groups.
    pub fn standard(actions: ActionCatalog) -> Result<Self, String> {
        Self::standard_with(actions, KeymapOptions::default(), [])
    }

    /// Add binding groups to the standard screen controls and validate the
    /// catalog with the supplied options. Counted motions reserve leading
    /// digits in Normal and Visual modes. Explicit shortcuts still take priority.
    /// Use [`Self::new`] to supply a completely custom keymap.
    pub fn standard_with(
        actions: ActionCatalog,
        options: KeymapOptions,
        extra: impl IntoIterator<Item = DefaultBindings>,
    ) -> Result<Self, String> {
        let standard = [DefaultBindings::Common, DefaultBindings::PaneNavigation];
        let keymap = Keymap::application_with_options(actions.bindings(), options)?
            .with_defaults(standard.into_iter().chain(extra))?;
        Ok(Self::new(actions, keymap))
    }

    /// Prefer `pane` on a new visit. If it is missing or cannot receive focus,
    /// the first focusable target takes its place.
    pub fn focus(mut self, pane: PaneId) -> Self {
        self.initial_focus = Some(pane);
        self
    }
}

/// A route or history destination for `ScreenSession::navigate`. Selecting the
/// current destination or a missing history entry returns `Ok(false)`.
pub enum ScreenNavigation<R> {
    /// Open a new visit unless this route is already current. Use `ScreenSession::visit`
    /// to open the same route again.
    Goto(R),
    /// Restore the previous visit in history, including its saved focus.
    Back,
    /// Restore the next retained visit after navigating back.
    Forward,
    /// Restore a specific visit by its history entry ID, even if several visits share a route.
    Jump(HistoryEntryId),
}

/// Configuration, focus and bindings for one screen or an app-owned router.
/// Use [`Self::standalone`] without history or [`Self::new`] for routed visits.
/// Widgets and data stay in the app. Focus is saved per visit.
pub struct ScreenSession {
    /// The current visit's resolved layout and pane settings.
    pub screen: ResolvedScreen,
    /// Pane focus and input mode saved when leaving this visit.
    pub focus: Focus,
    /// The session's input dispatcher, with bindings for the current screen.
    pub input: InputDispatcher,
    /// Actions supplied by the host for the current visit.
    pub actions: ActionCatalog,
    visit: Option<HistoryEntryId>,
    saved_focus: BTreeMap<HistoryEntryId, Focus>,
}
struct Prepared {
    screen: ResolvedScreen,
    focus: Focus,
    setup: ScreenSetup,
}
impl Prepared {
    fn new<R: Route>(
        route: &R,
        config: &Configuration,
        previous: Option<&Focus>,
        setup: impl FnOnce(&R, &ResolvedScreen) -> Result<ScreenSetup, String>,
    ) -> Result<Self, String> {
        let screen = config
            .screen(route.screen_id().0)
            .ok_or_else(|| format!("Missing configured screen: {}", route.screen_id().0))?;
        Self::for_screen(screen, previous, setup(route, screen)?)
    }

    fn for_screen(
        screen: &ResolvedScreen,
        previous: Option<&Focus>,
        setup: ScreenSetup,
    ) -> Result<Self, String> {
        let targets = screen.layout().panes();
        let focus = if let Some(previous) = previous {
            let mut focus = previous.clone();
            focus.replace_targets(targets)?;
            focus
        } else {
            let first = setup
                .initial_focus
                .filter(|id| targets.iter().any(|t| t.id == *id && t.focusable))
                .or_else(|| targets.iter().find(|t| t.focusable).map(|t| t.id))
                .ok_or("Screen needs a pane")?;
            Focus::new(targets, first)?
        };
        Ok(Self {
            screen: screen.clone(),
            focus,
            setup,
        })
    }
}
impl ScreenSession {
    /// Initialize a screen without a router. Fails if there is no focusable pane.
    pub fn standalone(screen: &ResolvedScreen, setup: ScreenSetup) -> Result<Self, String> {
        Ok(Self::start(
            Prepared::for_screen(screen, None, setup)?,
            None,
        ))
    }

    /// Prepare the router's current visit without changing history. `setup` receives
    /// the current route and its resolved screen to supply actions, bindings, and focus.
    /// Returns an error if the screen is missing, setup fails, or focus cannot be initialized.
    pub fn new<R: Route, S>(
        router: &Router<R, S>,
        config: &Configuration,
        setup: impl FnOnce(&R, &ResolvedScreen) -> Result<ScreenSetup, String>,
    ) -> Result<Self, String> {
        let prepared = Prepared::new(router.current().route(), config, None, setup)?;
        Ok(Self::start(prepared, Some(router.current_id())))
    }

    fn start(prepared: Prepared, visit: Option<HistoryEntryId>) -> Self {
        Self {
            screen: prepared.screen,
            focus: prepared.focus,
            input: InputDispatcher::new(prepared.setup.keymap),
            actions: prepared.setup.actions,
            visit,
            saved_focus: BTreeMap::new(),
        }
    }
    fn check_navigation(&self, host: &PaneHost<()>) -> Result<(), String> {
        if host.floating().is_some() {
            return Err("Close the floating pane before navigating".into());
        }
        if self.input.captured_pointer().is_some() {
            return Err("Finish or cancel the pointer gesture before navigating".into());
        }
        if self.input.editor_owner().is_some() {
            return Err("Finish the widget edit before navigating".into());
        }
        Ok(())
    }

    /// Open a fresh visit even if the destination equals the current route.
    ///
    /// Use this when the current visit has moved away from its initial state,
    /// for example after scrolling away from a linked heading. The host decides
    /// when the move is meaningful. The same preparation and retention guards
    /// apply as in [`navigate`](Self::navigate).
    pub fn visit<R: Route, S>(
        &mut self,
        router: &mut Router<R, S>,
        route: R,
        catalog: &impl ScreenCatalog<Route = R, State = S>,
        config: &Configuration,
        host: &PaneHost<()>,
        setup: impl FnOnce(&R, &ResolvedScreen) -> Result<ScreenSetup, String>,
    ) -> Result<(), String> {
        self.visit_with(router, route, catalog, (config, host), setup, |_, _| Ok(()))
    }

    pub(crate) fn visit_with<R: Route, S>(
        &mut self,
        router: &mut Router<R, S>,
        route: R,
        catalog: &impl ScreenCatalog<Route = R, State = S>,
        (config, host): (&Configuration, &PaneHost<()>),
        setup: impl FnOnce(&R, &ResolvedScreen) -> Result<ScreenSetup, String>,
        bind: impl FnOnce(&mut Screen<R, S>, &ResolvedScreen) -> Result<(), String>,
    ) -> Result<(), String> {
        self.check_navigation(host)?;
        let prepared = Prepared::new(&route, config, None, setup)?;
        router.visit_with(route, catalog, |visit| bind(visit, &prepared.screen))?;
        self.activate(router, prepared);
        Ok(())
    }

    /// Prepare layout, focus and bindings before changing history. A failed setup
    /// or catalog load leaves the current visit and UI state intact. The host must
    /// close a floating task and finish captured pointer input first. While a
    /// widget owns an editor request, the visit stays active so its pane gets
    /// the result even if another visit reuses the pane ID.
    pub fn navigate<R: Route, S>(
        &mut self,
        router: &mut Router<R, S>,
        navigation: ScreenNavigation<R>,
        catalog: &impl ScreenCatalog<Route = R, State = S>,
        config: &Configuration,
        host: &PaneHost<()>,
        setup: impl FnOnce(&R, &ResolvedScreen) -> Result<ScreenSetup, String>,
    ) -> Result<bool, String> {
        self.navigate_with(
            router,
            navigation,
            catalog,
            (config, host),
            setup,
            |_, _| Ok(()),
        )
    }

    pub(crate) fn navigate_with<R: Route, S>(
        &mut self,
        router: &mut Router<R, S>,
        navigation: ScreenNavigation<R>,
        catalog: &impl ScreenCatalog<Route = R, State = S>,
        (config, host): (&Configuration, &PaneHost<()>),
        setup: impl FnOnce(&R, &ResolvedScreen) -> Result<ScreenSetup, String>,
        bind: impl FnOnce(&mut Screen<R, S>, &ResolvedScreen) -> Result<(), String>,
    ) -> Result<bool, String> {
        let destination = match navigation {
            ScreenNavigation::Goto(route) if &route == router.current().route() => {
                return Ok(false);
            }
            ScreenNavigation::Goto(route) => {
                return self
                    .visit_with(router, route, catalog, (config, host), setup, bind)
                    .map(|()| true);
            }
            ScreenNavigation::Back => router
                .history()
                .take_while(|e| !e.is_current)
                .last()
                .map(|e| (e.id, e.screen.route())),
            ScreenNavigation::Forward => router
                .history()
                .skip_while(|e| !e.is_current)
                .nth(1)
                .map(|e| (e.id, e.screen.route())),
            ScreenNavigation::Jump(id) => router
                .history()
                .find(|e| e.id == id && !e.is_current)
                .map(|e| (e.id, e.screen.route())),
        };
        let Some((id, route)) = destination else {
            return Ok(false);
        };
        self.check_navigation(host)?;
        let prepared = Prepared::new(route, config, self.saved_focus.get(&id), setup)?;
        let visit = router.screen_mut(id).expect("Destination is retained");
        bind(visit, &prepared.screen)?;
        let moved = router.jump(id);
        if moved {
            self.activate(router, prepared);
        }
        Ok(moved)
    }
    /// Reconcile the current visit with a validated configuration, without navigating.
    /// Publish the candidate only after this succeeds. App widget settings remain
    /// applied through the app's existing typed widget bindings.
    pub fn refresh<R: Route, S>(
        &mut self,
        router: &Router<R, S>,
        config: &Configuration,
        setup: impl FnOnce(&R, &ResolvedScreen) -> Result<ScreenSetup, String>,
    ) -> Result<(), String> {
        let focus = if self.visit == Some(router.current_id()) {
            Some(&self.focus)
        } else {
            self.saved_focus.get(&router.current_id())
        };
        let prepared = Prepared::new(router.current().route(), config, focus, setup)?;
        self.activate(router, prepared);
        Ok(())
    }

    /// Prepare settings for every retained visit, including forward history,
    /// before changing any of them. Return an infallible update per visit.
    /// A missing screen, rejected setting or failed setup leaves the session
    /// and all visits intact. Publish only after this succeeds.
    pub fn refresh_visits<R: Route, S, F: FnOnce(&mut S)>(
        &mut self,
        router: &mut Router<R, S>,
        config: &Configuration,
        setup: impl FnOnce(&R, &ResolvedScreen) -> Result<ScreenSetup, String>,
        mut prepare: impl FnMut(&S, &ResolvedScreen) -> Result<F, super::Error>,
    ) -> Result<(), String> {
        let updates = router
            .history()
            .map(|visit| {
                let name = visit.screen.route().screen_id().0;
                let screen = config
                    .screen(name)
                    .ok_or_else(|| format!("Missing configured screen: {name}"))?;
                prepare(&visit.screen.state, screen).map_err(|error| error.to_string())
            })
            .collect::<Result<Vec<_>, String>>()?;
        self.refresh(router, config, setup)?;
        for (visit, update) in router.screens_mut().zip(updates) {
            update(&mut visit.state);
        }
        Ok(())
    }

    #[cfg(feature = "layout-config")]
    pub(crate) fn switch_screen(
        &mut self,
        screen: &ResolvedScreen,
        setup: impl FnOnce() -> Result<ScreenSetup, String>,
        configure: impl FnOnce() -> Result<(), super::Error>,
    ) -> Result<(), String> {
        if self.visit.is_some() {
            return Err("Use the router to change screens in a routed session".into());
        }
        if self.input.captured_pointer().is_some() || self.input.editor_owner().is_some() {
            return Err(
                "Finish the pointer gesture or editor request before switching screens".into(),
            );
        }
        let prepared = Prepared::for_screen(screen, None, setup()?)?;
        configure().map_err(|error| error.to_string())?;
        self.install(prepared);
        Ok(())
    }

    #[cfg(feature = "layout-config")]
    pub(crate) fn refresh_screen(
        &mut self,
        config: &Configuration,
        setup: impl FnOnce(&ResolvedScreen) -> Result<ScreenSetup, String>,
        configure: impl FnOnce(&ResolvedScreen) -> Result<(), super::Error>,
    ) -> Result<(), String> {
        let name = self.screen.name();
        let screen = config
            .screen(name)
            .ok_or_else(|| format!("Missing configured screen: {name}"))?;
        let prepared = Prepared::for_screen(screen, Some(&self.focus), setup(screen)?)?;
        configure(screen).map_err(|error| error.to_string())?;
        self.install(prepared);
        Ok(())
    }

    fn activate<R: Route, S>(&mut self, router: &Router<R, S>, prepared: Prepared) {
        if let Some(previous) = self.visit
            && previous != router.current_id()
        {
            self.saved_focus.insert(previous, self.focus.clone());
        }
        let retained: BTreeSet<_> = router.history().map(|e| e.id).collect();
        self.saved_focus.retain(|id, _| retained.contains(id));
        self.visit = Some(router.current_id());
        self.install(prepared);
    }
    fn install(&mut self, prepared: Prepared) {
        self.screen = prepared.screen;
        self.focus = prepared.focus;
        self.actions = prepared.setup.actions;
        self.input.set_keymap(prepared.setup.keymap);
    }
}

#[cfg(test)]
mod tests;
