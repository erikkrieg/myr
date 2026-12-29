use crate::{
    commands::validate_name,
    navigation::{History, HistoryEntry, HistoryEntryId},
};
use std::{collections::BTreeSet, num::NonZeroUsize};

/// Identifies a screen definition across all parameter values and visits.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ScreenId(pub &'static str);

/// Parameters and model identity belong in the application's typed route, never its title.
pub trait Route: Clone + Eq {
    /// Returns the catalog ID shared by all routes using this screen definition.
    fn screen_id(&self) -> ScreenId;
}

/// Catalog entry describing a screen and the arguments used to open it.
pub struct ScreenDefinition {
    /// Unique ID returned by `Route::screen_id` for this screen.
    pub id: ScreenId,
    /// Destination name made of ASCII letters and digits, starting with a lowercase letter.
    /// Names must be unique regardless of case.
    pub name: &'static str,
    /// Short explanation of what the user can do on this screen.
    pub description: &'static str,
    /// Parameter names in input order, without angle brackets. Use `&[]` for none.
    pub parameters: &'static [&'static str],
}
impl ScreenDefinition {
    /// Formats the name and parameter placeholders, such as `record <id>`.
    pub fn usage(&self) -> String {
        std::iter::once(self.name.to_owned())
            .chain(self.parameters.iter().map(|name| format!("<{name}>")))
            .collect::<Vec<_>>()
            .join(" ")
    }
}

/// A suggested completion for the destination part of a navigation command.
#[derive(Clone, Debug)]
pub struct Destination<R> {
    /// Text to insert after the command name. A trailing space can prompt for an argument.
    pub input: String,
    /// Text shown beside the suggestion to help users distinguish destinations.
    pub description: String,
    /// A template completion fills the input; a concrete destination can be opened.
    pub route: Option<R>,
}

/// Hosts own model access, parameter validation, titles and destination search.
pub trait ScreenCatalog {
    /// Typed destination carrying the parameters needed to open a screen.
    type Route: Route;
    /// View state owned by each visit, such as its cursor, focus, or draft.
    type State;

    /// Lists the screen definitions the router may load. Each ID and name must be unique.
    fn definitions(&self) -> &[ScreenDefinition];
    /// Creates fresh state for a visit to `route`. Return an error to reject the visit
    /// and leave history intact.
    fn load(&self, route: &Self::Route) -> Result<Self::State, String>;
    /// Returns the logical parent used for breadcrumbs and parent navigation.
    /// Defaults to `None`, making the route a root.
    fn parent(&self, _route: &Self::Route) -> Option<Self::Route> {
        None
    }
    /// Builds the display title from the route and the visit's current state.
    fn title(&self, route: &Self::Route, state: &Self::State) -> String;
    /// Parses destination text in the context of `current`. Return an error message
    /// if the name or arguments are invalid.
    fn resolve(&self, input: &str, current: &Self::Route) -> Result<Self::Route, String>;
    /// Suggests templates and concrete routes for partial input relative to `current`.
    /// Defaults to no suggestions.
    fn complete(&self, _input: &str, _current: &Self::Route) -> Vec<Destination<Self::Route>> {
        Vec::new()
    }
}

/// A single visit pairing a route with its own retained view state.
pub struct Screen<R, State> {
    route: R,
    /// State restored when the user returns to this visit.
    pub state: State,
}
impl<R, State> Screen<R, State> {
    pub(crate) fn parts(&mut self) -> (&R, &mut State) {
        (&self.route, &mut self.state)
    }

    /// Borrows the destination and parameters used to load this visit.
    pub fn route(&self) -> &R {
        &self.route
    }
}

/// Screens are loaded before history changes. Floating panes remain in the host's view state.
pub struct Router<R, State, Saved = ()> {
    history: History<(Screen<R, State>, Saved)>,
    protected: fn(&State) -> bool,
    history_limit: Option<NonZeroUsize>,
}
impl<R: Route, State> Router<R, State> {
    /// Validates the catalog and loads `route` as the first visit.
    /// Returns an error for invalid names, duplicate names or IDs, an unregistered
    /// route, or a failed load. History starts unlimited with no protected visits.
    pub fn new(
        route: R,
        catalog: &impl ScreenCatalog<Route = R, State = State>,
    ) -> Result<Self, String> {
        let mut ids = BTreeSet::new();
        let mut names = BTreeSet::new();
        for definition in catalog.definitions() {
            validate_name(definition.name)?;
            if !ids.insert(definition.id) || !names.insert(definition.name.to_ascii_lowercase()) {
                return Err(format!("Duplicate screen definition: {}", definition.name));
            }
        }
        Ok(Self {
            history: History::new((Self::load(route, catalog)?, ())),
            protected: |_| false,
            history_limit: None,
        })
    }
    pub(crate) fn with_saved<T: Default>(self) -> Router<R, State, T> {
        Router {
            history: self.history.map(|(screen, ())| (screen, T::default())),
            protected: self.protected,
            history_limit: self.history_limit,
        }
    }
}

impl<R: Route, State, Saved: Default> Router<R, State, Saved> {
    pub(crate) fn retained(
        &mut self,
        id: HistoryEntryId,
    ) -> Option<&mut (Screen<R, State>, Saved)> {
        self.history.get_mut(id)
    }

    pub(crate) fn adjacent(&self, forward: bool) -> Option<HistoryEntryId> {
        self.history.adjacent(forward)
    }

    fn load(
        route: R,
        catalog: &impl ScreenCatalog<Route = R, State = State>,
    ) -> Result<Screen<R, State>, String> {
        if !catalog
            .definitions()
            .iter()
            .any(|d| d.id == route.screen_id())
        {
            return Err(format!("Unregistered screen: {}", route.screen_id().0));
        }
        let state = catalog.load(&route)?;
        Ok(Screen { route, state })
    }
    /// Protect dirty drafts or in-flight writes from branch replacement and history limits.
    pub fn protect_history_with(mut self, protected: fn(&State) -> bool) -> Self {
        self.protected = protected;
        self
    }
    /// Keep the newest `limit` visits (including the current one) plus any older
    /// [protected visits](Self::protect_history_with). History is unlimited by default.
    /// Only a successful new visit prunes history. Back, Forward and jump never do.
    pub fn with_history_limit(mut self, limit: NonZeroUsize) -> Self {
        self.history_limit = Some(limit);
        self
    }
    fn check_retention(&self) -> Result<(), String> {
        if self
            .history
            .forward_entries()
            .any(|(s, _)| (self.protected)(&s.state))
        {
            Err(
                "Navigation would discard an unsaved screen. Revisit it to save or discard first."
                    .into(),
            )
        } else {
            Ok(())
        }
    }
    /// Returns the current visit's ID. Keep it to deliver a result to this visit
    /// even if the user opens the same route again.
    pub fn current_id(&self) -> HistoryEntryId {
        self.history.current_id()
    }
    /// Borrows a visit by ID without making it current. Returns `None` if the visit
    /// has been discarded or pruned.
    pub fn screen_mut(&mut self, id: HistoryEntryId) -> Option<&mut Screen<R, State>> {
        self.history.get_mut(id).map(|(screen, _)| screen)
    }
    /// Borrows the active visit, including its route and retained state.
    pub fn current(&self) -> &Screen<R, State> {
        &self.history.current().0
    }
    /// Borrows the active visit so the application can update its state in place.
    pub fn current_mut(&mut self) -> &mut Screen<R, State> {
        &mut self.history.current_mut().0
    }
    /// Yields every retained visit for updates, oldest first, including forward visits.
    pub fn screens_mut(&mut self) -> impl Iterator<Item = &mut Screen<R, State>> {
        self.history.screens_mut().map(|(screen, _)| screen)
    }
    /// Asks the catalog to compute the title from the current route and state on each call.
    pub fn title(&self, catalog: &impl ScreenCatalog<Route = R, State = State>) -> String {
        catalog.title(self.current().route(), &self.current().state)
    }
    /// Load a new visit only if the destination differs from the current route.
    /// See [`visit`](Self::visit) for explicit repeat visits.
    pub fn goto(
        &mut self,
        route: R,
        catalog: &impl ScreenCatalog<Route = R, State = State>,
    ) -> Result<bool, String> {
        if self.current().route() == &route {
            return Ok(false);
        }
        self.visit(route, catalog)?;
        Ok(true)
    }
    /// Load an independent visit, including to the current route. A protected
    /// forward branch or a load error leaves the current visit intact.
    pub fn visit(
        &mut self,
        route: R,
        catalog: &impl ScreenCatalog<Route = R, State = State>,
    ) -> Result<(), String> {
        self.visit_with(route, catalog, |_| Ok(()))
    }

    pub(crate) fn visit_with(
        &mut self,
        route: R,
        catalog: &impl ScreenCatalog<Route = R, State = State>,
        prepare: impl FnOnce(&mut Screen<R, State>) -> Result<(), String>,
    ) -> Result<(), String> {
        self.check_retention()?;
        let mut screen = Self::load(route, catalog)?;
        prepare(&mut screen)?;
        self.history.visit((screen, Saved::default()));
        if let Some(limit) = self.history_limit {
            self.history
                .retain_recent(limit, |(screen, _)| (self.protected)(&screen.state));
        }
        Ok(())
    }
    /// Root-to-current routes, independent of the sequence of visits.
    pub fn ancestry(
        &self,
        catalog: &impl ScreenCatalog<Route = R, State = State>,
    ) -> Result<Vec<R>, String> {
        let mut routes = vec![self.current().route().clone()];
        while let Some(parent) = catalog.parent(routes.last().expect("Current route exists")) {
            if routes.contains(&parent) {
                return Err("Screen parent links contain a cycle".into());
            }
            if !catalog
                .definitions()
                .iter()
                .any(|d| d.id == parent.screen_id())
            {
                return Err(format!(
                    "Unregistered parent screen: {}",
                    parent.screen_id().0
                ));
            }
            routes.push(parent);
        }
        routes.reverse();
        Ok(routes)
    }
    /// Opens the logical parent as a new visit. Returns `Ok(true)` on success and
    /// `Ok(false)` at a root. Returns `Err` without changing history if the ancestry
    /// is invalid, a forward visit is protected, or loading fails.
    pub fn go_parent(
        &mut self,
        catalog: &impl ScreenCatalog<Route = R, State = State>,
    ) -> Result<bool, String> {
        let routes = self.ancestry(catalog)?;
        match routes.into_iter().rev().nth(1) {
            Some(parent) => self.goto(parent, catalog),
            None => Ok(false),
        }
    }
    /// Resolves `input` relative to the current route and opens a new visit if it differs.
    /// Pass only the destination, such as `record 2`. Returns `Ok(false)` for the current
    /// route and `Ok(true)` for a new visit. Resolution and navigation errors preserve history.
    pub fn goto_input(
        &mut self,
        input: &str,
        catalog: &impl ScreenCatalog<Route = R, State = State>,
    ) -> Result<bool, String> {
        let route = catalog.resolve(input, self.current().route())?;
        self.goto(route, catalog)
    }
    /// Yields retained visits from oldest to newest, including the current and forward visits.
    pub fn history(&self) -> impl DoubleEndedIterator<Item = HistoryEntry<'_, Screen<R, State>>> {
        self.history.entries().map(|entry| HistoryEntry {
            id: entry.id,
            is_current: entry.is_current,
            screen: &entry.screen.0,
        })
    }
    /// Restores a visit by ID without reloading or discarding forward history.
    /// Returns `false` if the visit is already current or no longer retained.
    pub fn jump(&mut self, id: HistoryEntryId) -> bool {
        self.history.jump(id)
    }
    /// Returns `true` if Back can restore an earlier visit.
    pub fn can_go_back(&self) -> bool {
        self.history.can_go_back()
    }
    /// Returns `true` if Forward can restore a later visit.
    pub fn can_go_forward(&self) -> bool {
        self.history.can_go_forward()
    }
    /// Restores the previous visit and its state. Returns `false` at the oldest retained visit.
    pub fn back(&mut self) -> bool {
        self.history.back()
    }
    /// Restores the next visit and its state. Returns `false` at the newest visit.
    pub fn forward(&mut self) -> bool {
        self.history.forward()
    }
}
