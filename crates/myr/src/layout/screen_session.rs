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
    pub actions: ActionCatalog,
    pub keymap: Keymap,
    pub initial_focus: Option<PaneId>,
}
impl ScreenSetup {
    pub fn new(actions: ActionCatalog, keymap: Keymap) -> Self {
        Self {
            actions,
            keymap,
            initial_focus: None,
        }
    }
    pub fn focus(mut self, pane: PaneId) -> Self {
        self.initial_focus = Some(pane);
        self
    }
}

pub enum ScreenNavigation<R> {
    Goto(R),
    Back,
    Forward,
    Jump(HistoryEntryId),
}

/// Optional configured UI state for an app-owned router. Widgets and data stay in
/// the router's application state. Focus is saved per visit, never per screen name.
/// Use `navigate` for history changes and `refresh` before publishing a configuration.
pub struct ScreenSession {
    pub screen: ResolvedScreen,
    pub focus: Focus,
    pub input: InputDispatcher,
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
