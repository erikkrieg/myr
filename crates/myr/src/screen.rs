use crate::{
    commands::validate_name,
    navigation::{History, HistoryEntry, HistoryEntryId},
};
use std::{collections::BTreeSet, num::NonZeroUsize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ScreenId(pub &'static str);

/// Parameters and model identity belong in the application's typed route, never its title.
pub trait Route: Clone + Eq {
    fn screen_id(&self) -> ScreenId;
}

pub struct ScreenDefinition {
    pub id: ScreenId,
    pub name: &'static str,
    pub description: &'static str,
    pub parameters: &'static [&'static str],
}
impl ScreenDefinition {
    pub fn usage(&self) -> String {
        std::iter::once(self.name.to_owned())
            .chain(self.parameters.iter().map(|name| format!("<{name}>")))
            .collect::<Vec<_>>()
            .join(" ")
    }
}

#[derive(Clone, Debug)]
pub struct Destination<R> {
    pub input: String,
    pub description: String,
    /// A template completion fills the input; a concrete destination can be opened.
    pub route: Option<R>,
}

/// Hosts own model access, parameter validation, titles and destination search.
pub trait ScreenCatalog {
    type Route: Route;
    type State;

    fn definitions(&self) -> &[ScreenDefinition];
    fn load(&self, route: &Self::Route) -> Result<Self::State, String>;
    fn parent(&self, _route: &Self::Route) -> Option<Self::Route> {
        None
    }
    fn title(&self, route: &Self::Route, state: &Self::State) -> String;
    fn resolve(&self, input: &str, current: &Self::Route) -> Result<Self::Route, String>;
    fn complete(&self, input: &str, current: &Self::Route) -> Vec<Destination<Self::Route>>;
}

pub struct Screen<R, State> {
    route: R,
    pub state: State,
}
impl<R, State> Screen<R, State> {
    pub fn route(&self) -> &R {
        &self.route
    }
}

/// Screens are loaded before history changes. Floating panes remain in the host's view state.
pub struct Router<R, State> {
    history: History<Screen<R, State>>,
    protected: fn(&State) -> bool,
    history_limit: Option<NonZeroUsize>,
}
impl<R: Route, State> Router<R, State> {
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
            history: History::new(Self::load(route, catalog)?),
            protected: |_| false,
            history_limit: None,
        })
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
            .any(|s| (self.protected)(&s.state))
        {
            Err(
                "Navigation would discard an unsaved screen. Revisit it to save or discard first."
                    .into(),
            )
        } else {
            Ok(())
        }
    }
    pub fn current_id(&self) -> HistoryEntryId {
        self.history.current_id()
    }
    pub fn screen_mut(&mut self, id: HistoryEntryId) -> Option<&mut Screen<R, State>> {
        self.history.get_mut(id)
    }
    pub fn current(&self) -> &Screen<R, State> {
        self.history.current()
    }
    pub fn current_mut(&mut self) -> &mut Screen<R, State> {
        self.history.current_mut()
    }
    pub fn screens_mut(&mut self) -> impl Iterator<Item = &mut Screen<R, State>> {
        self.history.screens_mut()
    }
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
        self.check_retention()?;
        let screen = Self::load(route, catalog)?;
        self.history.visit(screen);
        if let Some(limit) = self.history_limit {
            self.history
                .retain_recent(limit, |screen| (self.protected)(&screen.state));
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
    pub fn goto_input(
        &mut self,
        input: &str,
        catalog: &impl ScreenCatalog<Route = R, State = State>,
    ) -> Result<bool, String> {
        let route = catalog.resolve(input, self.current().route())?;
        self.goto(route, catalog)
    }
    pub fn history(&self) -> impl DoubleEndedIterator<Item = HistoryEntry<'_, Screen<R, State>>> {
        self.history.entries()
    }
    pub fn jump(&mut self, id: HistoryEntryId) -> bool {
        self.history.jump(id)
    }
    pub fn can_go_back(&self) -> bool {
        self.history.can_go_back()
    }
    pub fn can_go_forward(&self) -> bool {
        self.history.can_go_forward()
    }
    pub fn back(&mut self) -> bool {
        self.history.back()
    }
    pub fn forward(&mut self) -> bool {
        self.history.forward()
    }
}
