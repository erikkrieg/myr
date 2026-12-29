use super::{Configuration, ResolvedScreen};
use crate::{
    actions::ActionCatalog,
    focus::{Focus, PaneId},
    interaction::InputDispatcher,
    keys::{DefaultBindings, Keymap, KeymapOptions},
    navigation::{HistoryEntry, HistoryEntryId},
    pane::PaneHost,
    screen::{Route, Router, Screen, ScreenCatalog},
};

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

/// Select a new or retained visit. A missing or already current destination is a no-op.
pub enum ScreenNavigation<R> {
    /// Open a fresh visit only if the route differs.
    Goto(R),
    /// Always load a fresh visit, for example to return to the same heading.
    Visit(R),
    /// Restore the previous visit and its focus.
    Back,
    /// Restore the next visit after going back.
    Forward,
    /// Restore a specific visit even if several share a route.
    Jump(HistoryEntryId),
}

#[cfg(feature = "layout-config")]
type Rebuild<V> = dyn Fn(&V, &ResolvedScreen, bool) -> Result<ScreenSetup, String>;

/// Active layout, focus, input and actions. Standalone screens carry no history.
/// Use [`RoutedSession`] when moving between visits.
pub struct ScreenSession<V = ()> {
    pub(crate) screen: ResolvedScreen,
    /// Pane focus and input mode, saved when leaving a visit.
    pub focus: Focus,
    /// The session's input dispatcher with the current screen's bindings.
    pub input: InputDispatcher,
    /// Actions supplied by the host for the current screen.
    pub actions: ActionCatalog,
    pub(crate) visits: V,
    #[cfg(feature = "layout-config")]
    pub(crate) rebuild: Option<Box<Rebuild<V>>>,
}

/// The managed route setup stays beside the history, outside the model
/// and the individual visits. Use [`RoutedSession`] to access the history.
pub struct RoutedVisits<R, S> {
    pub(crate) router: Router<R, S, Option<Focus>>,
    #[cfg(feature = "layout-config")]
    pub(crate) setup: Option<std::rc::Rc<Rebuild<R>>>,
}

/// A screen session that owns navigation. The route and history cursor can
/// only change together with the layout. Application state stays editable.
///
/// ```compile_fail
/// use myr::{layout::RoutedSession, screen::Route};
/// fn bypass<R: Route, S>(screens: &mut RoutedSession<R, S>) {
///     screens.router().back();
/// }
/// ```
pub type RoutedSession<R, S> = ScreenSession<RoutedVisits<R, S>>;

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
    /// Initialize a screen without history. Fails if there is no focusable pane.
    pub fn standalone(screen: &ResolvedScreen, setup: ScreenSetup) -> Result<Self, String> {
        Ok(Self::start(Prepared::for_screen(screen, None, setup)?, ()))
    }

    #[cfg(feature = "layout-config")]
    pub(crate) fn switch_screen(
        &mut self,
        screen: &ResolvedScreen,
        setup: impl FnOnce(&Self) -> Result<ScreenSetup, String>,
        configure: impl FnOnce() -> Result<(), super::Error>,
    ) -> Result<(), String> {
        if self.input.captured_pointer().is_some() || self.input.editor_owner().is_some() {
            return Err(
                "Finish the pointer gesture or editor request before switching screens".into(),
            );
        }
        let mut prepared = Prepared::for_screen(screen, None, setup(self)?)?;
        prepared.focus.inherit_temporary_panes(&self.focus);
        configure().map_err(|error| error.to_string())?;
        self.install(prepared);
        Ok(())
    }
}

impl<V> ScreenSession<V> {
    /// The current visit's resolved layout and pane settings.
    pub fn screen(&self) -> &ResolvedScreen {
        &self.screen
    }

    fn start(prepared: Prepared, visits: V) -> Self {
        Self {
            screen: prepared.screen,
            focus: prepared.focus,
            input: InputDispatcher::new(prepared.setup.keymap),
            actions: prepared.setup.actions,
            visits,
            #[cfg(feature = "layout-config")]
            rebuild: None,
        }
    }
    #[cfg(feature = "layout-config")]
    pub(crate) fn prepare_reload(
        &self,
        screen: &ResolvedScreen,
        has_path: bool,
    ) -> Result<(Focus, Option<ScreenSetup>), String> {
        let setup = self
            .rebuild
            .as_ref()
            .map(|make| make(&self.visits, screen, has_path))
            .transpose()?;
        let mut focus = self.focus.clone();
        focus.replace_targets(screen.layout().panes())?;
        Ok((focus, setup))
    }

    #[cfg(feature = "layout-config")]
    pub(crate) fn install_reload(
        &mut self,
        screen: &ResolvedScreen,
        (focus, setup): (Focus, Option<ScreenSetup>),
    ) {
        if let Some(setup) = setup {
            self.install(Prepared {
                screen: screen.clone(),
                focus,
                setup,
            });
        } else {
            // Standalone sessions keep their manually installed bindings.
            self.screen = screen.clone();
            self.focus = focus;
            self.input.reset();
            self.input.activate(screen.name());
        }
    }

    fn install(&mut self, prepared: Prepared) -> Focus {
        self.screen = prepared.screen;
        self.actions = prepared.setup.actions;
        self.input.set_keymap(prepared.setup.keymap);
        self.input.activate(self.screen.name());
        std::mem::replace(&mut self.focus, prepared.focus)
    }
}

impl<R: Route, S> RoutedSession<R, S> {
    /// Take ownership of a router, keeping the active visit, IDs, drafts and both
    /// directions of history. Prepare the initial layout and key bindings.
    pub fn new(
        router: Router<R, S>,
        config: &Configuration,
        setup: impl FnOnce(&R, &ResolvedScreen) -> Result<ScreenSetup, String>,
    ) -> Result<Self, String> {
        let prepared = Prepared::new(router.current().route(), config, None, setup)?;
        Ok(Self::start(
            prepared,
            RoutedVisits {
                router: router.with_saved(),
                #[cfg(feature = "layout-config")]
                setup: None,
            },
        ))
    }

    /// Access titles, ancestry and navigation queries without moving the cursor.
    pub fn router(&self) -> &Router<R, S, Option<Focus>> {
        &self.visits.router
    }

    /// Borrow the active route and its state.
    pub fn current(&self) -> &Screen<R, S> {
        self.visits.router.current()
    }

    /// Stable identity for asynchronous work initiated by this visit.
    pub fn current_id(&self) -> HistoryEntryId {
        self.visits.router.current_id()
    }

    /// Update the active state without replacing the route.
    pub fn current_state_mut(&mut self) -> &mut S {
        &mut self.visits.router.current_mut().state
    }

    /// Update a retained visit, or ignore a result whose visit has expired.
    pub fn state_mut(&mut self, id: HistoryEntryId) -> Option<&mut S> {
        self.visits
            .router
            .screen_mut(id)
            .map(|visit| &mut visit.state)
    }

    /// Update the views of shared data across history, including forward visits.
    pub fn states_mut(&mut self) -> impl Iterator<Item = (&R, &mut S)> {
        self.visits.router.screens_mut().map(Screen::parts)
    }

    /// Read every retained visit in history order.
    pub fn history(&self) -> impl DoubleEndedIterator<Item = HistoryEntry<'_, Screen<R, S>>> {
        self.visits.router.history()
    }

    fn check_navigation(input: &InputDispatcher, blocked: bool) -> Result<(), String> {
        if blocked {
            return Err("Close the floating pane before navigating".into());
        }
        if input.captured_pointer().is_some() {
            return Err("Finish or cancel the pointer gesture before navigating".into());
        }
        if input.editor_owner().is_some() {
            return Err("Finish the widget edit before navigating".into());
        }
        Ok(())
    }

    /// Navigate with a custom host that manages widget settings itself.
    /// Configured terminal applications should use `AppSession::navigate`.
    /// Validate the destination before mutating any widget in `bind`.
    pub fn navigate(
        &mut self,
        navigation: ScreenNavigation<R>,
        catalog: &impl ScreenCatalog<Route = R, State = S>,
        config: &Configuration,
        host: &PaneHost<()>,
        setup: impl FnOnce(&R, &ResolvedScreen) -> Result<ScreenSetup, String>,
        bind: impl FnOnce(&R, &mut S, &ResolvedScreen) -> Result<(), String>,
    ) -> Result<bool, String> {
        self.navigate_inner(
            navigation,
            catalog,
            config,
            host.floating().is_some(),
            setup,
            bind,
        )
    }

    pub(crate) fn navigate_inner(
        &mut self,
        navigation: ScreenNavigation<R>,
        catalog: &impl ScreenCatalog<Route = R, State = S>,
        config: &Configuration,
        blocked: bool,
        setup: impl FnOnce(&R, &ResolvedScreen) -> Result<ScreenSetup, String>,
        bind: impl FnOnce(&R, &mut S, &ResolvedScreen) -> Result<(), String>,
    ) -> Result<bool, String> {
        use ScreenNavigation::*;
        let previous = self.current_id();
        let destination = match navigation {
            Goto(route) if &route == self.current().route() => return Ok(false),
            Goto(route) | Visit(route) => {
                Self::check_navigation(&self.input, blocked)?;
                let prepared = Prepared::new(&route, config, None, setup)?;
                self.visits.router.visit_with(route, catalog, |visit| {
                    let (route, state) = visit.parts();
                    bind(route, state, &prepared.screen)
                })?;
                self.activate(previous, prepared);
                return Ok(true);
            }
            Back => self.visits.router.adjacent(false),
            Forward => self.visits.router.adjacent(true),
            Jump(id) => Some(id),
        };
        let Some(id) = destination.filter(|&id| id != previous) else {
            return Ok(false);
        };
        let Some((visit, saved)) = self.visits.router.retained(id) else {
            return Ok(false);
        };
        Self::check_navigation(&self.input, blocked)?;
        let (route, state) = visit.parts();
        let prepared = Prepared::new(route, config, saved.as_ref(), setup)?;
        bind(route, state, &prepared.screen)?;
        *saved = None;
        self.visits.router.jump(id);
        self.activate(previous, prepared);
        Ok(true)
    }

    fn activate(&mut self, previous: HistoryEntryId, prepared: Prepared) {
        let previous_focus = self.install(prepared);
        if let Some((_, saved)) = self.visits.router.retained(previous) {
            *saved = Some(previous_focus);
        }
    }

    /// Reconcile the active visit with new settings without navigating.
    pub fn refresh(
        &mut self,
        config: &Configuration,
        setup: impl FnOnce(&R, &ResolvedScreen) -> Result<ScreenSetup, String>,
    ) -> Result<(), String> {
        let prepared = Prepared::new(self.current().route(), config, Some(&self.focus), setup)?;
        self.install(prepared);
        Ok(())
    }

    /// Stage updates to visits on both sides of the current one. A configured
    /// application calls this from `prepare_config`. The runner takes care of
    /// the active widgets. Apply the result to the same session after acceptance.
    pub fn prepare_inactive<F, P>(
        &self,
        config: &Configuration,
        prepare: P,
    ) -> Result<impl FnOnce(&mut Self) + use<R, S, F, P>, super::Error>
    where
        F: FnOnce(&mut S),
        P: FnMut(&S, &ResolvedScreen) -> Result<F, super::Error>,
    {
        let updates = self.stage_visits(config, false, prepare)?;
        Ok(move |session: &mut Self| session.apply_visits(updates))
    }

    fn stage_visits<F>(
        &self,
        config: &Configuration,
        include_current: bool,
        mut prepare: impl FnMut(&S, &ResolvedScreen) -> Result<F, super::Error>,
    ) -> Result<Vec<(HistoryEntryId, F)>, super::Error> {
        self.history()
            .filter(|visit| include_current || !visit.is_current)
            .map(|visit| {
                let screen = visit.screen;
                let name = screen.route().screen_id().0;
                let resolved = config.screen(name).ok_or_else(|| {
                    super::Error::new(
                        &config.app().start_screen.source,
                        format!("Missing configured screen: {name}"),
                    )
                })?;
                prepare(&screen.state, resolved).map(|update| (visit.id, update))
            })
            .collect()
    }

    fn apply_visits(&mut self, updates: Vec<(HistoryEntryId, impl FnOnce(&mut S))>) {
        for (id, update) in updates {
            if let Some(state) = self.state_mut(id) {
                update(state);
            }
        }
    }

    /// Validate all retained visits before applying any changes. A failed
    /// setting or setup preserves the screen, input and both history branches.
    pub fn refresh_visits<F: FnOnce(&mut S)>(
        &mut self,
        config: &Configuration,
        setup: impl FnOnce(&R, &ResolvedScreen) -> Result<ScreenSetup, String>,
        prepare: impl FnMut(&S, &ResolvedScreen) -> Result<F, super::Error>,
    ) -> Result<(), String> {
        let updates = self
            .stage_visits(config, true, prepare)
            .map_err(|error| error.to_string())?;
        self.refresh(config, setup)?;
        self.apply_visits(updates);
        Ok(())
    }
}

#[cfg(test)]
mod tests;
