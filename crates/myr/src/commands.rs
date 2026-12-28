use crate::{
    keys::Action,
    picker::{Item, Picker},
    table::{Column, Table},
    theme::{Role, Theme},
};
use std::collections::BTreeMap;

/// A named action with searchable text and optional aliases in the command palette.
#[derive(Clone, Debug, PartialEq)]
pub struct Command {
    /// Primary spelling shown in the palette, without the `:` prompt.
    pub name: &'static str,
    /// Searchable explanation displayed beside the name.
    pub description: std::borrow::Cow<'static, str>,
    /// Alternate spellings for this row. An alias may end in a single `!`.
    pub aliases: &'static [&'static str],
    /// Action the host receives when the command is accepted.
    pub action: Action,
    /// Whether an exact name or alias can introduce arguments for the host to validate.
    pub accepts_arguments: bool,
    /// Require the full command name or an alias before the palette can run it.
    pub requires_exact_name: bool,
}
impl Command {
    /// Creates a command with no aliases or arguments. `Commands::new` validates the name.
    pub fn new(
        name: &'static str,
        description: impl Into<std::borrow::Cow<'static, str>>,
        action: Action,
    ) -> Self {
        Self {
            name,
            description: description.into(),
            aliases: &[],
            action,
            accepts_arguments: false,
            requires_exact_name: false,
        }
    }
    /// Creates `go` with alias `goto` and action `Action::Custom("goto")`.
    /// A routed `CommandDialog` uses it to offer destinations from the screen catalog.
    pub fn go(description: impl Into<std::borrow::Cow<'static, str>>) -> Self {
        Self::new("go", description, Action::Custom("goto")).aliases(&["goto"])
    }
    /// Request an ordinary quit with `:quit` or `:q`. The host decides whether
    /// to close. No alias forces a discard.
    pub fn quit() -> Self {
        Self::new("quit", "Quit", Action::QUIT).aliases(&["q"])
    }
    /// Opt in to `:forceQuit` and `:q!`. Only an exact spelling activates the
    /// command. The host must explicitly handle [`Action::FORCE_QUIT`].
    pub fn force_quit() -> Self {
        Self::new(
            "forceQuit",
            "Discard unsaved changes and quit",
            Action::FORCE_QUIT,
        )
        .aliases(&["q!"])
        .require_exact_name()
    }
    pub(crate) fn arguments<'a>(&self, input: &'a str) -> Option<&'a str> {
        std::iter::once(self.name)
            .chain(self.aliases.iter().copied())
            .find_map(|name| arguments(input, name))
    }
    /// Register only when the target has loadable resources; the host performs the refresh.
    pub fn refresh(target: crate::request::RefreshTarget) -> Self {
        Self::new(
            "refresh",
            match target {
                crate::request::RefreshTarget::Pane(_) => "Reload this pane",
                crate::request::RefreshTarget::Screen => "Reload this screen's loadable panes",
            },
            Action::Refresh(target),
        )
        .aliases(&["r"])
    }
    /// The host validates the argument text; commands without this opt-in never consume it.
    pub fn with_arguments(mut self) -> Self {
        self.accepts_arguments = true;
        self
    }
    /// Keep search results visible but require an exact name or alias for activation.
    /// Tab can complete a result. This does not restrict keyboard shortcuts.
    pub fn require_exact_name(mut self) -> Self {
        self.requires_exact_name = true;
        self
    }
    /// Match the case-sensitive name or alias and any explicitly allowed arguments.
    pub fn matches_exactly(&self, input: &str) -> bool {
        let name = input.trim();
        self.name == name
            || self.aliases.contains(&name)
            || (self.accepts_arguments && self.arguments(input).is_some())
    }
    /// Replaces all aliases. `Commands::new` checks their spelling and uniqueness.
    pub fn aliases(mut self, aliases: &'static [&'static str]) -> Self {
        self.aliases = aliases;
        self
    }
}

/// Checks a primary command name. Returns an error unless it starts with an ASCII
/// lowercase letter and contains only ASCII letters and digits.
pub fn validate_name(name: &str) -> Result<(), String> {
    if !name.as_bytes().first().is_some_and(u8::is_ascii_lowercase)
        || !name.bytes().all(|c| c.is_ascii_alphanumeric())
    {
        return Err(format!(
            "Invalid command name {name:?}: use a lowercase word or camelCase, without spaces or punctuation"
        ));
    }
    Ok(())
}

/// Validated commands in registration order. Picker and table IDs index `entries()`.
#[derive(Debug, PartialEq)]
pub struct Commands {
    entries: Vec<Command>,
}
impl Commands {
    pub(crate) fn from_shortcuts(mut entries: Vec<Command>) -> Result<Self, String> {
        // An explicit command or alias takes precedence over the short quit spelling.
        let q_taken = entries.iter().any(|command| {
            command.name.eq_ignore_ascii_case("q")
                || command
                    .aliases
                    .iter()
                    .any(|alias| alias.eq_ignore_ascii_case("q"))
        });
        if !q_taken {
            for entry in &mut entries {
                if entry.action == Action::QUIT && entry.name == "quit" && entry.aliases.is_empty()
                {
                    entry.aliases = Command::quit().aliases;
                }
            }
        }
        Self::new(entries)
    }

    /// Registers commands in order. Invalid names or aliases and case-insensitive
    /// name or alias conflicts return an error. Aliases may end in a single `!`.
    ///
    /// A repeated name is allowed only when its spelling, action, aliases, and
    /// argument and activation policies match the first entry. The first description wins.
    pub fn new(entries: Vec<Command>) -> Result<Self, String> {
        let mut names = BTreeMap::<String, usize>::new();
        let mut unique: Vec<Command> = vec![];
        for command in entries {
            validate_name(command.name)?;
            let name = command.name.to_ascii_lowercase();
            if let Some(index) = names.get(&name) {
                let previous = &unique[*index];
                if previous.name != command.name
                    || previous.action != command.action
                    || previous.aliases != command.aliases
                    || previous.accepts_arguments != command.accepts_arguments
                    || previous.requires_exact_name != command.requires_exact_name
                {
                    return Err(format!(
                        "Conflicting command names: {} and {}",
                        previous.name, command.name
                    ));
                }
                continue;
            }
            names.insert(name, unique.len());
            unique.push(command);
        }
        for (index, command) in unique.iter().enumerate() {
            for alias in command.aliases {
                validate_name(alias.strip_suffix('!').unwrap_or(alias))?;
                let alias = alias.to_ascii_lowercase();
                if let Some(other) = names.insert(alias.clone(), index) {
                    return Err(format!(
                        "Alias {alias} for {} conflicts with {}",
                        command.name, unique[other].name
                    ));
                }
            }
        }
        Ok(Self { entries: unique })
    }
    /// Borrows the commands in registration order, with one entry per primary name.
    pub fn entries(&self) -> &[Command] {
        &self.entries
    }
    /// Builds a picker that searches names, aliases, and descriptions.
    /// Each item ID indexes `entries()` even after filtering.
    pub fn picker(&self) -> Picker<usize> {
        Picker::new(
            self.entries
                .iter()
                .enumerate()
                .map(|(id, command)| {
                    Item::new(id, command.name, command.description.as_ref()).search_terms(format!(
                        "{} {}",
                        command.description,
                        command.aliases.join(" ")
                    ))
                })
                .collect(),
        )
        .expect("Command indices are unique")
    }
    /// Returns the entry index and borrowed arguments for an exact name or alias
    /// followed by whitespace. Leading whitespace is skipped before both parts.
    /// The arguments may be empty. Returns `None` if no matching command accepts them.
    pub fn invocation<'a>(&self, input: &'a str) -> Option<(usize, &'a str)> {
        self.entries
            .iter()
            .enumerate()
            .find_map(|(index, command)| {
                if !command.accepts_arguments {
                    return None;
                }
                command.arguments(input).map(|args| (index, args))
            })
    }
    fn exact_index(&self, input: &str) -> Option<usize> {
        self.entries
            .iter()
            .position(|command| command.matches_exactly(input))
    }
    /// Copies the input into a picker. An exact name, alias, or invocation selects
    /// that command alone. Other input uses fuzzy search.
    pub fn complete(&self, input: &crate::input::TextInput) -> Picker<usize> {
        let mut picker = self.picker();
        picker.query = input.clone();
        if let Some(index) = self.exact_index(input.value()) {
            picker
                .rows
                .set_visible(vec![index])
                .expect("Command index exists");
        } else {
            picker.refresh();
        }
        picker
    }
    /// Builds a headerless table of names and descriptions keyed by picker ID.
    /// Styling uses the theme passed to `Table::render`.
    pub fn table(&self, _theme: Theme) -> Table<usize> {
        Table::new(
            vec![
                Column::content("Command", |c: &&Command| c.name.into())
                    .role(Role::Text)
                    .unsortable(),
                Column::text("Description", |c: &&Command| {
                    c.description.to_string().into()
                })
                .role(Role::Muted)
                .unsortable(),
            ],
            self.entries.iter().enumerate().collect(),
            None,
        )
        .expect("Command identities are unique")
        .without_header()
    }
}

/// Preserve argument text for the command's resolver; command-name matching can remain fuzzy.
pub fn arguments<'a>(input: &'a str, command: &str) -> Option<&'a str> {
    let input = input.trim_start();
    let (name, arguments) = input.split_once(char::is_whitespace)?;
    (name == command).then_some(arguments.trim_start())
}
