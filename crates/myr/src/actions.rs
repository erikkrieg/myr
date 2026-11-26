//! Application-selected action metadata shared by keys, commands and contextual help.
use crate::{
    commands::{Command, Commands},
    focus::{Kind, Mode, PaneId},
    help::Help,
    keys::{Action, Binding, BindingGroup, CommandScope, Key},
};
use std::borrow::Cow;

#[derive(Clone, Debug)]
pub struct Shortcut {
    pub keys: Vec<Key>,
    pub modes: Vec<Mode>,
    pub pane: Option<PaneId>,
    pub kind: Option<Kind>,
}
impl Shortcut {
    pub fn new(keys: Vec<Key>) -> Self {
        Self {
            keys,
            modes: vec![Mode::Normal],
            pane: None,
            kind: None,
        }
    }
}

#[derive(Clone, Debug)]
pub struct CommandName {
    pub name: &'static str,
    pub aliases: &'static [&'static str],
    pub accepts_arguments: bool,
}

#[derive(Clone, Debug)]
pub struct ActionDefinition {
    pub action: Action,
    pub label: Cow<'static, str>,
    pub scope: CommandScope,
    pub group: BindingGroup,
    pub shortcuts: Vec<Shortcut>,
    pub command: Option<CommandName>,
}
impl ActionDefinition {
    pub fn new(action: Action, label: impl Into<Cow<'static, str>>) -> Self {
        Self {
            action,
            label: label.into(),
            scope: CommandScope::Application,
            group: BindingGroup::for_action(action),
            shortcuts: vec![],
            command: None,
        }
    }
    pub fn scope(mut self, scope: CommandScope) -> Self {
        self.scope = scope;
        self
    }
    pub fn group(mut self, group: BindingGroup) -> Self {
        self.group = group;
        self
    }
    pub fn shortcut(mut self, shortcut: Shortcut) -> Self {
        self.shortcuts.push(shortcut);
        self
    }
    pub fn command(mut self, name: &'static str) -> Self {
        self.command = Some(CommandName {
            name,
            aliases: &[],
            accepts_arguments: false,
        });
        self
    }
    pub fn bindings(&self) -> Vec<Binding> {
        self.shortcuts
            .iter()
            .map(|shortcut| Binding {
                keys: shortcut.keys.clone(),
                action: self.action,
                label: self.label.clone(),
                command_name: self.command.as_ref().map(|c| c.name),
                modes: shortcut.modes.clone(),
                pane: shortcut.pane,
                kind: shortcut.kind,
                command_scope: self.scope,
                group: self.group,
            })
            .collect()
    }
    pub fn as_command(&self) -> Option<Command> {
        self.command.as_ref().map(|command| Command {
            name: command.name,
            description: self.label.clone(),
            aliases: command.aliases,
            action: self.action,
            accepts_arguments: command.accepts_arguments,
        })
    }
}
impl From<Binding> for ActionDefinition {
    fn from(binding: Binding) -> Self {
        Self {
            action: binding.action,
            label: binding.label,
            scope: binding.command_scope,
            group: binding.group,
            shortcuts: vec![Shortcut {
                keys: binding.keys,
                modes: binding.modes,
                pane: binding.pane,
                kind: binding.kind,
            }],
            command: binding.command_name.map(|name| CommandName {
                name,
                aliases: &[],
                accepts_arguments: false,
            }),
        }
    }
}
impl From<Command> for ActionDefinition {
    fn from(command: Command) -> Self {
        Self {
            action: command.action,
            label: command.description,
            scope: CommandScope::Application,
            group: BindingGroup::for_action(command.action),
            shortcuts: vec![],
            command: Some(CommandName {
                name: command.name,
                aliases: command.aliases,
                accepts_arguments: command.accepts_arguments,
            }),
        }
    }
}

/// A snapshot of available actions. The app filters by context and domain state before building it.
#[derive(Clone, Debug, Default)]
pub struct ActionCatalog {
    pub entries: Vec<ActionDefinition>,
}
impl ActionCatalog {
    pub fn new(entries: Vec<ActionDefinition>) -> Self {
        Self { entries }
    }
    /// Replace an action's metadata, retaining shortcuts imported from an existing keymap.
    pub fn define(&mut self, mut definition: ActionDefinition) {
        self.entries.retain(|previous| {
            if previous.action == definition.action {
                definition
                    .shortcuts
                    .extend(previous.shortcuts.iter().cloned());
                false
            } else {
                true
            }
        });
        self.entries.push(definition);
    }
    pub fn bindings(&self) -> Vec<Binding> {
        self.entries
            .iter()
            .flat_map(ActionDefinition::bindings)
            .collect()
    }
    pub fn commands(&self) -> Result<Commands, String> {
        Commands::new(
            self.entries
                .iter()
                .filter_map(ActionDefinition::as_command)
                .collect(),
        )
    }
    pub fn help(&self, pane: &str, screen: &str, application: &str) -> Help {
        let bindings = self.bindings();
        let scopes = [
            (CommandScope::Pane, pane),
            (CommandScope::Screen, screen),
            (CommandScope::Application, application),
        ];
        let groups = scopes
            .iter()
            .map(|(scope, title)| {
                (
                    *title,
                    bindings
                        .iter()
                        .filter(|b| b.command_scope == *scope)
                        .collect(),
                )
            })
            .collect::<Vec<_>>();
        let mut help = Help::new(&groups);
        for (scope, title) in scopes {
            for entry in self.entries.iter().filter(|entry| entry.scope == scope) {
                if let Some(command) = entry.as_command() {
                    help = help.with_commands(title, entry.group, [command]);
                }
            }
        }
        help
    }
}
