use crate::{
    keys::Action,
    picker::{Item, Picker},
    table::{Column, Table},
    theme::{Role, Theme},
};
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq)]
pub struct Command {
    pub name: &'static str,
    pub description: std::borrow::Cow<'static, str>,
    pub aliases: &'static [&'static str],
    pub action: Action,
    pub accepts_arguments: bool,
}
impl Command {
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
        }
    }
    pub fn go(description: impl Into<std::borrow::Cow<'static, str>>) -> Self {
        Self::new("go", description, Action::Custom("goto")).aliases(&["goto"])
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
    pub fn aliases(mut self, aliases: &'static [&'static str]) -> Self {
        self.aliases = aliases;
        self
    }
}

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

#[derive(Debug, PartialEq)]
pub struct Commands {
    entries: Vec<Command>,
}
impl Commands {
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
    pub fn entries(&self) -> &[Command] {
        &self.entries
    }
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
    pub(crate) fn exact_index(&self, input: &str) -> Option<usize> {
        self.invocation(input).map(|(index, _)| index).or_else(|| {
            let name = input.trim();
            self.entries
                .iter()
                .position(|command| command.name == name || command.aliases.contains(&name))
        })
    }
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
