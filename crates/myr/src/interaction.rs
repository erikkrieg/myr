//! Optional compositions. Hosts choose layout, commands and persistence behavior.
mod command_dialog;
mod input_dispatch;
mod utilities;
pub use command_dialog::{CommandDialog, CommandResult, CommandSettings, CommandView};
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

#[derive(Clone)]
pub enum CommandChoice<R> {
    Action(Action),
    Destination(Destination<R>),
}
pub struct CommandMenu<R> {
    catalog: Commands,
    pub choices: Vec<CommandChoice<R>>,
    pub error: Option<String>,
}
impl<R> CommandMenu<R> {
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
    pub fn action_arguments(&self, input: &str, action: Action) -> Option<String> {
        self.catalog
            .invocation(input)
            .filter(|(index, _)| self.catalog.entries()[*index].action == action)
            .map(|(_, args)| args.to_owned())
            .filter(|args| !args.trim().is_empty())
    }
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

pub struct HistoryChoices {
    pub picker: Picker<usize>,
    pub table: Table<usize>,
    pub entries: Vec<HistoryEntryId>,
}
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
    pub input: TextInput,
    original: String,
    state: S,
}
impl<S> FilterSession<S> {
    pub fn new(query: impl Into<String>, state: S) -> Self {
        let original = query.into();
        Self {
            input: TextInput::new(&original),
            original,
            state,
        }
    }
    pub(crate) fn update_snapshot(&mut self, update: impl FnOnce(&str, &mut S)) {
        update(&self.original, &mut self.state);
    }
    pub fn cancel(self) -> (String, S) {
        (self.original, self.state)
    }
    pub fn accept(self) -> String {
        self.input.value().to_owned()
    }
}
