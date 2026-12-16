use super::{Configuration, ResolvedScreen};
use crate::{
    actions::ActionCatalog,
    focus::{Focus, PaneId},
    interaction::InputDispatcher,
    keys::Keymap,
    navigation::HistoryEntryId,
    pane::PaneHost,
    screen::{Route, Router, ScreenCatalog},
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

/// Optional configured UI state for an app-owned router. Widgets and data stay in
/// the router's application state. Focus is saved per visit, never per screen name.
/// Use `navigate` for history changes and `refresh` before publishing a configuration.
pub struct ScreenSession {
    /// The current visit's resolved layout and pane settings.
    pub screen: ResolvedScreen,
    /// Pane focus and input mode saved when leaving this visit.
    pub focus: Focus,
    /// The session's input dispatcher, with bindings for the current screen.
    pub input: InputDispatcher,
    /// Actions supplied by the host for the current visit.
    pub actions: ActionCatalog,
    visit: HistoryEntryId,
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
            .ok_or_else(|| format!("Missing configured screen: {}", route.screen_id().0))?
            .clone();
        let setup = setup(route, &screen)?;
        let targets = screen.layout().panes();
        let mut focus = if let Some(previous) = previous {
            previous.clone()
        } else {
            let first = setup
                .initial_focus
                .filter(|id| targets.iter().any(|t| t.id == *id))
                .or_else(|| targets.first().map(|t| t.id))
                .ok_or("Screen needs a pane")?;
            Focus::new(targets.clone(), first)?
        };
        focus.replace_targets(targets)?;
        Ok(Self {
            screen,
            focus,
            setup,
        })
    }
}
impl ScreenSession {
    /// Prepare the router's current visit without changing history. `setup` receives
    /// the current route and its resolved screen to supply actions, bindings, and focus.
    /// Returns an error if the screen is missing, setup fails, or focus cannot be initialized.
    pub fn new<R: Route, S>(
        router: &Router<R, S>,
        config: &Configuration,
        setup: impl FnOnce(&R, &ResolvedScreen) -> Result<ScreenSetup, String>,
    ) -> Result<Self, String> {
        let prepared = Prepared::new(router.current().route(), config, None, setup)?;
        Ok(Self {
            screen: prepared.screen,
            focus: prepared.focus,
            input: InputDispatcher::new(prepared.setup.keymap),
            actions: prepared.setup.actions,
            visit: router.current_id(),
            saved_focus: BTreeMap::new(),
        })
    }
    fn check_navigation(&self, host: &PaneHost<()>) -> Result<(), String> {
        if host.floating().is_some() {
            return Err("Close the floating pane before navigating".into());
        }
        if self.input.captured_pointer().is_some() {
            return Err("Finish or cancel the pointer gesture before navigating".into());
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
        self.check_navigation(host)?;
        let prepared = Prepared::new(&route, config, None, setup)?;
        router.visit(route, catalog)?;
        self.activate(router, prepared);
        Ok(())
    }

    /// Prepare layout, focus and bindings before changing history. A failed setup
    /// or catalog load leaves the current visit and UI state intact. The host must
    /// close or guard a floating task and cancel captured pointer input first.
    pub fn navigate<R: Route, S>(
        &mut self,
        router: &mut Router<R, S>,
        navigation: ScreenNavigation<R>,
        catalog: &impl ScreenCatalog<Route = R, State = S>,
        config: &Configuration,
        host: &PaneHost<()>,
        setup: impl FnOnce(&R, &ResolvedScreen) -> Result<ScreenSetup, String>,
    ) -> Result<bool, String> {
        let destination = match navigation {
            ScreenNavigation::Goto(route) if &route == router.current().route() => {
                return Ok(false);
            }
            ScreenNavigation::Goto(route) => {
                return self
                    .visit(router, route, catalog, config, host, setup)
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
        let focus = if self.visit == router.current_id() {
            Some(&self.focus)
        } else {
            self.saved_focus.get(&router.current_id())
        };
        let prepared = Prepared::new(router.current().route(), config, focus, setup)?;
        self.activate(router, prepared);
        Ok(())
    }
    fn activate<R: Route, S>(&mut self, router: &Router<R, S>, prepared: Prepared) {
        if self.visit != router.current_id() {
            self.saved_focus.insert(self.visit, self.focus.clone());
        }
        let retained: BTreeSet<_> = router.history().map(|e| e.id).collect();
        self.saved_focus.retain(|id, _| retained.contains(id));
        self.visit = router.current_id();
        self.screen = prepared.screen;
        self.focus = prepared.focus;
        self.actions = prepared.setup.actions;
        self.input.set_keymap(prepared.setup.keymap);
    }
}

#[cfg(test)]
mod tests;
