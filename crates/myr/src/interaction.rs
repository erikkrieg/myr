//! Optional compositions. Hosts choose layout, commands and persistence behavior.
mod command_dialog;
mod input_dispatch;
mod utilities;
pub use command_dialog::{CommandDialog, CommandResult, CommandSettings, CommandView};
#[cfg(feature = "layout-config")]
pub(crate) use input_dispatch::EditorOwner;
pub use input_dispatch::{ActiveInput, InputDispatcher, InputResult};
pub use utilities::{UtilityIntent, UtilityMessage, UtilityPanes, UtilityReturn};

use crate::{
    commands::{Command, Commands, arguments},
    input::TextInput,
    keys::Action,
    navigation::HistoryEntryId,
    picker::{Item, Picker, fuzzy_matches},
    screen::{Destination, Route, Router, ScreenCatalog},
    table::{Column, Table},
    theme::{Role, Theme},
};

/// A command picker row for the current query.
#[derive(Clone)]
pub enum CommandChoice<R> {
    /// An action selected by command name, alias, or search.
    Action(Action),
    /// A screen suggestion that can supply a route or complete part of the input.
    Destination(Destination<R>),
}
/// Command and destination completions for a host that draws its own palette.
pub struct CommandMenu<R> {
    catalog: Commands,
    /// Choices indexed by picker ID. Each `refresh` replaces this list.
    pub choices: Vec<CommandChoice<R>>,
    /// Feedback supplied by the host and cleared on the next `refresh`.
    pub error: Option<String>,
}
impl<R> CommandMenu<R> {
    /// Takes ownership of the catalog. Call `refresh` to populate the first choices.
    pub fn new(catalog: Commands) -> Self {
        Self {
            catalog,
            choices: vec![],
            error: None,
        }
    }
    fn destination_command(&self) -> Option<&Command> {
        self.catalog
            .entries()
            .iter()
            .find(|command| command.action == Action::Custom("goto"))
    }
    fn destination_name(&self) -> &'static str {
        self.destination_command()
            .map_or("goto", |command| command.name)
    }
    /// Match the registered page command or one of its aliases before completing its argument.
    pub fn destination_arguments<'a>(&self, input: &'a str) -> Option<&'a str> {
        match self.destination_command() {
            Some(command) => command.arguments(input),
            None => arguments(input, "goto"),
        }
    }
    /// Copies the arguments when `input` invokes a command registered for `action`.
    /// Returns `None` for a different action, disabled arguments, or blank text.
    pub fn action_arguments(&self, input: &str, action: Action) -> Option<String> {
        self.catalog
            .invocation(input)
            .filter(|(index, _)| self.catalog.entries()[*index].action == action)
            .map(|(_, args)| args.to_owned())
            .filter(|args| !args.trim().is_empty())
    }
    /// Rebuilds `choices` and returns a picker and table keyed by index into that list.
    /// For destination queries, `screens` supplies suggestions relative to `current`.
    /// Exact, prefix, and fuzzy name matches rank ahead of the remaining suggestions.
    pub fn refresh(
        &mut self,
        input: &TextInput,
        screens: &impl ScreenCatalog<Route = R>,
        current: &R,
        theme: Theme,
    ) -> (Picker<usize>, Table<usize>)
    where
        R: Route,
    {
        self.refresh_with(input, Some(&RouteDestinations(screens, current)), theme)
    }
    fn refresh_with(
        &mut self,
        input: &TextInput,
        destinations: Option<&dyn Destinations<R>>,
        theme: Theme,
    ) -> (Picker<usize>, Table<usize>) {
        self.error = None;
        if let Some(destinations) = destinations
            && let Some(query) = self.destination_arguments(input.value())
        {
            let mut destinations = destinations.complete(query);
            let query = query.trim().to_lowercase();
            if !query.is_empty() {
                destinations.sort_by_key(|destination| {
                    let name = destination.input.trim().to_lowercase();
                    if name == query {
                        0
                    } else if name.starts_with(&query) {
                        1
                    } else if fuzzy_matches(&query, &name) {
                        2
                    } else {
                        3
                    }
                });
            }
            let mut picker = Picker::new(
                destinations
                    .iter()
                    .enumerate()
                    .map(|(id, d)| Item::new(id, &d.input, &d.description))
                    .collect(),
            )
            .unwrap();
            picker.query = input.clone();
            let table = Table::new(
                vec![
                    Column::content("Destination", |d: &&Destination<R>| {
                        d.input.trim_end().to_owned().into()
                    })
                    .role(Role::Text)
                    .unsortable(),
                    Column::text("Description", |d: &&Destination<R>| {
                        d.description.clone().into()
                    })
                    .role(Role::Muted)
                    .unsortable(),
                ],
                destinations.iter().enumerate().collect(),
                None,
            )
            .unwrap()
            .without_header();
            self.choices = destinations
                .into_iter()
                .map(CommandChoice::Destination)
                .collect();
            (picker, table)
        } else {
            self.choices = self
                .catalog
                .entries()
                .iter()
                .map(|c| CommandChoice::Action(c.action))
                .collect();
            (self.catalog.complete(input), self.catalog.table(theme))
        }
    }
}

trait Destinations<R> {
    fn complete(&self, input: &str) -> Vec<Destination<R>>;
    fn resolve(&self, input: &str) -> Result<R, String>;
}
struct RouteDestinations<'a, C: ScreenCatalog>(&'a C, &'a C::Route);
impl<C: ScreenCatalog> Destinations<C::Route> for RouteDestinations<'_, C> {
    fn complete(&self, input: &str) -> Vec<Destination<C::Route>> {
        self.0.complete(input, self.1)
    }
    fn resolve(&self, input: &str) -> Result<C::Route, String> {
        self.0.resolve(input, self.1)
    }
}

/// A searchable snapshot of retained screen visits, newest first.
pub struct HistoryChoices {
    /// Searches titles and context, with the current visit initially selected.
    pub picker: Picker<usize>,
    /// Displays the picker's visits and marks the current one.
    pub table: Table<usize>,
    /// Maps each picker ID to the stable visit ID accepted by `Router::jump`.
    pub entries: Vec<HistoryEntryId>,
}
/// Lists all retained visits, including forward history, using titles from `catalog`.
/// `context` supplies extra searchable text for each route. Return an empty string
/// for every route to omit the context column.
pub fn history_choices<R: Route, S>(
    router: &Router<R, S>,
    catalog: &impl ScreenCatalog<Route = R, State = S>,
    theme: Theme,
    context: impl Fn(&R) -> String,
) -> HistoryChoices {
    let visits = router.history().rev().collect::<Vec<_>>();
    let snapshot = visits
        .iter()
        .enumerate()
        .map(|(index, visit)| crate::history::HistoryEntry {
            id: index,
            title: catalog.title(visit.screen.route(), &visit.screen.state),
            context: context(visit.screen.route()),
            is_current: visit.is_current,
        })
        .collect::<Vec<_>>();
    let (picker, table) =
        crate::history::choices(&snapshot, theme).expect("History IDs are unique");
    let entries = visits.iter().map(|v| v.id).collect();
    HistoryChoices {
        picker,
        table,
        entries,
    }
}

/// Snapshot a filter's query and host-owned viewport/selection state for Escape restoration.
pub struct FilterSession<S> {
    /// Editable query for previewing the filter while the session is open.
    pub input: TextInput,
    original: String,
    state: S,
}
impl<S> FilterSession<S> {
    /// Saves the original query and takes ownership of the state to restore on cancel.
    /// The cursor starts at the end of the query.
    pub fn new(query: impl Into<String>, state: S) -> Self {
        let original = query.into();
        Self {
            input: TextInput::new(&original),
            original,
            state,
        }
    }
    pub(crate) fn snapshot(&self) -> (&str, &S) {
        (&self.original, &self.state)
    }
    pub(crate) fn update_snapshot<R>(&mut self, update: impl FnOnce(&str, &mut S) -> R) -> R {
        update(&self.original, &mut self.state)
    }
    /// Consumes the session and returns the original query and saved state for restoration.
    pub fn cancel(self) -> (String, S) {
        (self.original, self.state)
    }
    /// Consumes the session and returns the edited query, dropping the saved state.
    pub fn accept(self) -> String {
        self.input.value().to_owned()
    }
}
