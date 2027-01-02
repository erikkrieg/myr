//! Application-selected action metadata shared by keys, commands and contextual help.
use crate::{
    commands::{Command, Commands},
    event::KeyCode,
    focus::{Kind, Mode, PaneId},
    help::Help,
    keys::{Action, Binding, BindingGroup, CommandScope, Key},
    render::{Line, Span},
    theme::{Role, Theme},
};
use std::borrow::Cow;
use unicode_width::UnicodeWidthStr;

pub mod hints;

/// Whether an action is offered and can run in the current pane.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Availability {
    /// Offer the action in Help, Commands and hints. Its bindings work.
    #[default]
    Available,
    /// Offer and run this custom action only when its destination can open.
    /// The app still handles the action and decides when to move focus.
    RequiresPane(PaneId),
    /// Omit the action from discovery but keep its bindings working.
    Hidden,
    /// Omit the action and consume attempts to run it, including stale commands.
    Unavailable,
}

/// An action and its short description in a shortcut row. An empty label shows only the key.
pub type Hint<'a> = (Action, &'a str);

/// One key sequence and the focus conditions under which it triggers an action.
#[derive(Clone, Debug)]
pub struct Shortcut {
    /// Keys to press in order. A valid binding needs at least one key.
    pub keys: Vec<Key>,
    /// Modes in which the sequence is active. At least one is required.
    pub modes: Vec<Mode>,
    /// Restricts the shortcut to this pane ID when set.
    pub pane: Option<PaneId>,
    /// Restricts the shortcut to this widget kind when set.
    pub kind: Option<Kind>,
}
impl Shortcut {
    /// Creates a shortcut for `Mode::Normal` in any pane and widget kind.
    pub fn new(keys: Vec<Key>) -> Self {
        Self {
            keys,
            modes: vec![Mode::Normal],
            pane: None,
            kind: None,
        }
    }
}

/// Names and input policies for exposing an action in the command palette.
#[derive(Clone, Debug)]
pub struct CommandName {
    /// Primary command name. Supply it without the `:` prompt.
    pub name: &'static str,
    /// Alternate spellings that resolve to the same command row.
    pub aliases: &'static [&'static str],
    /// Whether the host can receive argument text after the name or an alias.
    pub accepts_arguments: bool,
    /// Whether the palette must match the full name or alias before activation.
    pub requires_exact_name: bool,
}

/// Shared description of an action for shortcuts, command search, and help.
#[derive(Clone, Debug)]
pub struct ActionDefinition {
    /// Action to dispatch when the user invokes a shortcut or command.
    pub action: Action,
    /// Description shown in help and searched in the command palette.
    pub label: Cow<'static, str>,
    /// Pane, screen, or application scope for commands and help.
    pub scope: CommandScope,
    /// Help category within the scope.
    pub group: BindingGroup,
    /// Alternative key sequences, each with its own focus conditions.
    pub shortcuts: Vec<Shortcut>,
    /// Optional command for invoking the action by name.
    pub command: Option<CommandName>,
}
impl ActionDefinition {
    /// Starts with `CommandScope::Application`, the action's default help group,
    /// and no shortcuts or command name.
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
    /// Sets the command and help scope. Each shortcut keeps its own focus conditions.
    pub fn scope(mut self, scope: CommandScope) -> Self {
        self.scope = scope;
        self
    }
    /// Overrides the help category inferred from the action.
    pub fn group(mut self, group: BindingGroup) -> Self {
        self.group = group;
        self
    }
    /// Adds a keyboard shortcut while retaining all existing shortcuts.
    pub fn shortcut(mut self, shortcut: Shortcut) -> Self {
        self.shortcuts.push(shortcut);
        self
    }
    /// Replaces the command with `name` using the default input policies and no aliases.
    pub fn command(mut self, name: &'static str) -> Self {
        self.command = Some(CommandName {
            name,
            aliases: &[],
            accepts_arguments: false,
            requires_exact_name: false,
        });
        self
    }
    /// Returns one owned binding per shortcut, in declaration order.
    pub fn bindings(&self) -> Vec<Binding> {
        self.shortcuts
            .iter()
            .map(|shortcut| Binding {
                keys: shortcut.keys.clone(),
                action: self.action,
                label: self.label.clone(),
                command_name: self.command.as_ref().map(|c| c.name),
                requires_exact_name: self.command.as_ref().is_some_and(|c| c.requires_exact_name),
                modes: shortcut.modes.clone(),
                pane: shortcut.pane,
                kind: shortcut.kind,
                command_scope: self.scope,
                group: self.group,
            })
            .collect()
    }
    /// Returns an owned command with the action's label, or `None` for an unnamed action.
    pub fn as_command(&self) -> Option<Command> {
        self.command.as_ref().map(|command| Command {
            name: command.name,
            description: self.label.clone(),
            aliases: command.aliases,
            action: self.action,
            accepts_arguments: command.accepts_arguments,
            requires_exact_name: command.requires_exact_name,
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
                requires_exact_name: binding.requires_exact_name,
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
                requires_exact_name: command.requires_exact_name,
            }),
        }
    }
}

/// Action definitions for a screen or a snapshot of the actions offered in one context.
#[derive(Clone, Debug, Default)]
pub struct ActionCatalog {
    /// Available definitions in the order used to build bindings and commands.
    pub entries: Vec<ActionDefinition>,
}
impl ActionCatalog {
    /// Takes ownership of the definitions in order. `commands()` validates names later.
    pub fn new(entries: Vec<ActionDefinition>) -> Self {
        Self { entries }
    }
    /// Start with contextual help and, when a configuration path is available,
    /// the built-in configuration commands. Quit policy stays with the app.
    #[cfg(feature = "layout-config")]
    pub fn configured(has_config: bool) -> Self {
        let mut actions = Self::default();
        actions.add_standard_commands(has_config);
        actions
    }

    /// Append Help and any configuration commands after your app commands.
    /// Use this order to keep the app's actions visible in a short palette.
    #[cfg(feature = "layout-config")]
    pub fn add_standard_commands(&mut self, has_config: bool) {
        self.entries
            .push(ActionDefinition::new(Action::Help, "Show contextual help").command("help"));
        if has_config {
            self.entries.extend(crate::layout::edit_actions());
        }
    }

    /// Add the set's pane shortcuts using this screen's configured titles.
    /// Include other grid variants and floats. Skip absent or passive targets.
    pub fn add_panes<const N: usize>(
        &mut self,
        screen: &crate::layout::ResolvedScreen,
        panes: &crate::pane_hotkeys::PaneSet<N>,
    ) {
        self.entries
            .extend(panes.bindings().into_iter().filter_map(|mut binding| {
                let Action::FocusPane(id) = binding.action else {
                    return None;
                };
                if !screen.layout().is_focusable(id) {
                    return None;
                }
                let title = &screen.pane(id)?.title.value;
                let title = if title.is_empty() {
                    id.0
                } else {
                    title.as_str()
                };
                binding.label = format!("Focus {title}").into();
                Some(ActionDefinition::from(binding))
            }));
    }

    #[cfg(feature = "layout-config")]
    pub(crate) fn pane_shortcut(&self, id: PaneId) -> Option<char> {
        self.entries
            .iter()
            .filter(|entry| entry.action == Action::FocusPane(id))
            .flat_map(|entry| &entry.shortcuts)
            .find_map(|shortcut| {
                let [key] = shortcut.keys.as_slice() else {
                    return None;
                };
                let KeyCode::Char(c) = key.code else {
                    return None;
                };
                (key.modifiers.is_empty()
                    && c.is_ascii_alphanumeric()
                    && shortcut.modes.contains(&Mode::Normal))
                .then_some(c)
            })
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
    /// Collects all shortcuts as bindings in definition order, ready for `Keymap::new`.
    pub fn bindings(&self) -> Vec<Binding> {
        self.entries
            .iter()
            .flat_map(ActionDefinition::bindings)
            .collect()
    }
    /// Builds a `Commands` catalog from named actions. Application quit shortcuts
    /// also supply `:q` when available. Returns an error for invalid or conflicting
    /// names or aliases.
    pub fn commands(&self) -> Result<Commands, String> {
        let commands = self
            .entries
            .iter()
            .filter_map(ActionDefinition::as_command)
            .collect();
        if self
            .entries
            .iter()
            .any(|e| e.action == Action::QUIT && !e.shortcuts.is_empty())
        {
            Commands::from_shortcuts(commands)
        } else {
            Commands::new(commands)
        }
    }
    fn shortcut_label(&self, action: Action) -> Option<String> {
        let preferred = match action {
            Action::Accept | Action::NormalMode => Key::code(KeyCode::Enter),
            Action::Down | Action::NextField => Key::char('j'),
            Action::Up | Action::PreviousField => Key::char('k'),
            _ => Key::char(' '),
        };
        self.entries
            .iter()
            .filter(|entry| entry.action == action)
            .flat_map(|entry| &entry.shortcuts)
            .filter(|shortcut| !shortcut.keys.is_empty())
            .min_by_key(|shortcut| shortcut.keys != [preferred])
            .map(|shortcut| crate::keys::sequence_label(&shortcut.keys))
    }

    /// Resolve an action in the effective catalog for the current input context.
    /// Prefer Enter for acceptance and entering a pane, j/k for vertical navigation,
    /// and Space for other actions. Otherwise use the first shortcut, then the command name
    /// prefixed by the active shortcut for opening Commands.
    pub fn hint_key(&self, action: Action) -> Option<String> {
        self.shortcut_label(action).or_else(|| {
            let name = self
                .entries
                .iter()
                .filter(|entry| entry.action == action)
                .find_map(|entry| entry.command.as_ref())?
                .name;
            Some(format!("{}{name}", self.shortcut_label(Action::Commands)?))
        })
    }

    /// Suggest up to four pane shortcuts and a bound Help key for a footer.
    /// Use the effective catalog from `draw_screen` or
    /// [`ActiveInput::actions`](crate::interaction::ActiveInput::actions), after
    /// applying availability. Command-only actions stay in the palette.
    ///
    /// Within [`CommandScope::Pane`], prefer activation, editing and custom
    /// actions over list controls, keeping catalog order within each set.
    /// Skip movement and pane navigation. Use compact labels for common
    /// controls. Other labels come from the active definitions.
    /// Pass the result to [`Self::hint_line`] or [`Self::hint_groups`].
    pub fn contextual_hints(&self) -> Vec<Hint<'_>> {
        const PANE_LIMIT: usize = 4;
        let mut bound = self
            .entries
            .iter()
            .filter(|entry| entry.shortcuts.iter().any(|s| !s.keys.is_empty()));
        let pane = bound.clone().filter(|entry| {
            entry.scope == CommandScope::Pane
                && !matches!(
                    entry.group,
                    BindingGroup::Movement | BindingGroup::PaneNavigation
                )
        });
        let editing = pane.clone().any(|entry| entry.action == Action::Insert);
        let primary = pane.clone().filter(|entry| {
            if editing && entry.action == Action::Accept {
                return false;
            }
            matches!(
                entry.action,
                Action::Accept
                    | Action::Insert
                    | Action::Save
                    | Action::SaveClose
                    | Action::Custom(_)
            )
        });
        let list = pane
            .filter(|entry| matches!(entry.action, Action::Filter | Action::Sort | Action::Toggle));
        let mut row = Vec::with_capacity(PANE_LIMIT + 1);
        for entry in primary.chain(list) {
            if row.iter().any(|&(action, _)| action == entry.action) {
                continue;
            }
            let hint = hints::TEXT_SEARCH
                .iter()
                .chain([&hints::FILTER, &hints::SORT])
                .find(|&&(action, _)| action == entry.action)
                .copied()
                .unwrap_or_else(|| {
                    (
                        entry.action,
                        match entry.action {
                            Action::Insert => "edit",
                            Action::Save | crate::form::SUBMIT => "save",
                            _ => entry.label.as_ref(),
                        },
                    )
                });
            row.push(hint);
            if row.len() == PANE_LIMIT {
                break;
            }
        }
        if bound.any(|entry| entry.action == Action::Help) {
            row.push(hints::HELP);
        }
        row
    }

    /// Append whole, available hints to a muted prefix in priority order.
    /// Width is in terminal columns. An oversized hint leaves room for later
    /// ones. Consecutive actions with the same nonempty label share one hint,
    /// such as `PgUp/PgDn pages`. The prefix is never truncated here.
    pub fn hint_line(
        &self,
        theme: Theme,
        width: u16,
        prefix: &str,
        hints: &[Hint<'_>],
    ) -> Line<'static> {
        self.hint_groups(theme, width, prefix, &[hints])
    }

    /// Show a mode, a styled application status and the available shortcuts.
    /// Status takes priority over hints when space is tight.
    pub fn status_line(
        &self,
        theme: Theme,
        width: u16,
        mode: &str,
        status: Line<'static>,
        hints: &[Hint<'_>],
    ) -> Line<'static> {
        let mut line = theme.status_prefix(mode, width);
        if status.width() > 0 {
            if line.width() > 0 {
                line.spans.push(Span::raw("  "));
            }
            line.spans.extend(status.spans.into_iter().map(|mut span| {
                span.style = status.style.patch(span.style);
                span
            }));
        }
        self.render_hints(theme, width, line, &[hints], None)
    }

    /// Combine ordered sets of hints under one prefix and width budget.
    /// Each set groups its own adjacent labels as in [`Self::hint_line`].
    /// Sets can borrow application labels without allocating a combined list.
    ///
    /// ```
    /// use myr::{actions::{ActionCatalog, hints}, keys::Action, render::Line, theme::Theme};
    ///
    /// fn preview(actions: &ActionCatalog, theme: Theme, width: u16, copy: &str) -> Line<'static> {
    ///     actions.hint_groups(theme, width, "Preview", &[
    ///         hints::TEXT_SEARCH,
    ///         &[hints::HELP, (Action::Yank, copy)],
    ///     ])
    /// }
    /// ```
    pub fn hint_groups(
        &self,
        theme: Theme,
        width: u16,
        prefix: &str,
        groups: &[&[Hint<'_>]],
    ) -> Line<'static> {
        self.render_hints(
            theme,
            width,
            theme.status_prefix(prefix, width),
            groups,
            None,
        )
    }

    /// Show the current pane in a footer that includes pane shortcuts.
    pub fn pane_hint_line(
        &self,
        theme: Theme,
        width: u16,
        prefix: &str,
        pane: PaneId,
        hints: &[Hint<'_>],
    ) -> Line<'static> {
        self.render_hints(
            theme,
            width,
            theme.status_prefix(prefix, width),
            &[hints],
            Some(pane),
        )
    }

    fn render_hints(
        &self,
        theme: Theme,
        width: u16,
        mut line: Line<'static>,
        groups: &[&[Hint<'_>]],
        pane: Option<PaneId>,
    ) -> Line<'static> {
        use crate::theme::InterfaceStyle;
        let style = theme.interface_style();
        let divider = match style {
            InterfaceStyle::Classic => " · ",
            InterfaceStyle::Folio => "   ",
            _ => "  ",
        };
        let separator_width = divider.width();
        let mut used = line.width();
        let mut fitted = Vec::new();
        for group in groups
            .iter()
            .flat_map(|hints| hints.chunk_by(|a, b| !a.1.is_empty() && a.1 == b.1))
        {
            let label = group[0].1;
            let mut keys = group
                .iter()
                .filter_map(|(action, _)| self.hint_key(*action));
            let Some(mut key) = keys.next() else { continue };
            for other in keys {
                key.push('/');
                key.push_str(&other);
            }
            let active =
                pane.is_some_and(|id| group.iter().any(|(a, _)| *a == Action::FocusPane(id)));
            let hint = theme.status_hint(&key, label, active);
            let separator = if used == 0 { 0 } else { separator_width };
            let next = used + separator + hint.width();
            if next <= usize::from(width) {
                if style == InterfaceStyle::Classic {
                    if separator > 0 {
                        line.spans.push(theme.span(divider, Role::Muted));
                    }
                    line.spans.extend(hint.spans);
                } else {
                    fitted.push((separator, hint, active));
                }
                used = next;
            }
        }
        let mut spare = usize::from(width).saturating_sub(used);
        let mut remaining = fitted.len();
        for (separator, hint, active) in fitted {
            let mut spans = hint.spans.into_iter();
            let share = spare / remaining;
            spare -= share;
            remaining -= 1;
            if style == InterfaceStyle::Commander {
                line.spans.push(Span::raw(" ".repeat(separator)));
                line.spans.extend(spans.next());
                let fill = if active {
                    theme.highlight()
                } else {
                    theme.band()
                };
                line.spans.push(Span::styled(" ".repeat(share / 2), fill));
                line.spans.extend(spans);
                line.spans
                    .push(Span::styled(" ".repeat(share.div_ceil(2)), fill));
            } else {
                line.spans
                    .push(Span::raw(" ".repeat(separator + share / 2)));
                line.spans.extend(spans);
                line.spans.push(Span::raw(" ".repeat(share.div_ceil(2))));
            }
        }
        line
    }

    /// Builds help for shortcuts and named commands using the supplied pane,
    /// screen, and application section titles.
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contextual_hints_follow_the_winning_binding_and_current_focus() {
        use crate::{focus::Context, interaction::InputDispatcher, keys::Keymap};

        let pane = PaneId("records");
        let edit = Action::Custom("edit");
        let application = ActionCatalog::new(vec![
            Binding::new(vec![Key::char('g'), Key::char('e')], edit, "Edit record")
                .pane(pane)
                .kind(Kind::Rows)
                .command_scope(CommandScope::Pane)
                .command("edit")
                .into(),
            Binding::new(vec![Key::char(';')], Action::Commands, "Prompt").into(),
            Binding::new(vec![Key::code(KeyCode::F(1))], Action::Help, "Guide").into(),
        ]);
        let input = InputDispatcher::new(Keymap::new(application.bindings()).unwrap());
        let current = |pane, kind, mode, widget| {
            input
                .active(Context { pane, kind, mode }, widget)
                .unwrap()
                .actions(&application)
        };
        let row = |actions: ActionCatalog| {
            actions
                .hint_line(Theme::new(false), 80, "", &actions.contextual_hints())
                .to_string()
        };
        assert_eq!(
            row(current(pane, Kind::Rows, Mode::Normal, vec![])),
            "g e Edit record · F1 help"
        );
        assert_eq!(
            row(current(PaneId("other"), Kind::Rows, Mode::Normal, vec![])),
            "F1 help"
        );
        assert_eq!(
            row(current(pane, Kind::List, Mode::Normal, vec![])),
            "F1 help"
        );
        assert_eq!(row(current(pane, Kind::Rows, Mode::Visual, vec![])), "");

        let open = Binding::new(vec![Key::char('g')], Action::Accept, "View image")
            .command_scope(CommandScope::Pane);
        let actions = current(pane, Kind::Rows, Mode::Normal, vec![open]);
        assert_eq!(actions.hint_key(edit).as_deref(), Some(";edit"));
        assert_eq!(row(actions), "g View image · F1 help");
    }

    #[test]
    fn contextual_hints_prioritize_pane_tasks_and_limit_the_row() {
        use crate::text::search;

        let pane = |action, key, label| {
            ActionDefinition::new(action, label)
                .scope(CommandScope::Pane)
                .shortcut(Shortcut::new(vec![Key::char(key)]))
        };
        let add = Action::Custom("add");
        let actions = ActionCatalog::new(vec![
            pane(Action::Filter, 'f', "Filter rows"),
            pane(Action::Sort, 'o', "Sort rows"),
            pane(Action::Custom("theme"), 't', "Theme").scope(CommandScope::Application),
            pane(Action::Custom("refresh"), 'r', "Reload").scope(CommandScope::Screen),
            pane(Action::Custom("move"), 'j', "Move").group(BindingGroup::Movement),
            pane(Action::Custom("switch"), 'p', "Focus").group(BindingGroup::PaneNavigation),
            pane(add, 'a', "Add task"),
            pane(add, 'n', "Add task"),
            pane(search::BACKWARD, '?', "Search backward"),
            pane(Action::Toggle, 'x', "Mark"),
            ActionDefinition::new(Action::Help, "Guide").command("help"),
        ]);
        let hints = actions.contextual_hints();
        assert_eq!(
            hints,
            [
                (add, "Add task"),
                (search::BACKWARD, "backward"),
                hints::FILTER,
                hints::SORT
            ]
        );
        assert_eq!(
            actions
                .hint_line(Theme::new(false), 8, "", &hints)
                .to_string(),
            "f filter"
        );
    }

    #[cfg(feature = "layout-config")]
    #[test]
    fn contextual_hints_use_live_availability_and_labels() {
        use crate::{
            focus::Context,
            layout::{self, PaneCatalog, PaneSpec, PaneWidgets, ScreenSetup},
            render::{Frame, Size},
            terminal::AppSession,
            widget::{Draw, View, WidgetRef, no_message},
        };

        const OPEN: Action = Action::Custom("open");
        struct Preview(Availability);
        impl PaneWidgets for Preview {
            type Message = ();
            fn select(&mut self, _: PaneId) -> WidgetRef<'_, ()> {
                WidgetRef::view(Draw(|_: &mut Frame, _: View| {}), no_message)
            }
            fn action_availability(&self) -> impl Fn(Context, Action) -> Availability + 'static {
                let rule = self.0;
                move |_, action| {
                    if action == OPEN {
                        rule
                    } else {
                        Availability::Available
                    }
                }
            }
            fn action_label(&self, _: Context, action: Action) -> Option<Cow<'static, str>> {
                (action == OPEN).then_some("View image".into())
            }
        }

        let help = PaneId("help");
        let commands = PaneId("commands");
        let pane = PaneSpec::new(PaneId("preview"), Kind::Display, Size::new(1, 1));
        let panes = PaneCatalog::with_utilities(help, commands, [pane]).unwrap();
        let definition = layout::parse("test.myr", "screen home [preview]")
            .unwrap()
            .application(&panes)
            .unwrap();
        let (mut app, mut screens) = AppSession::start(definition, None, help, commands, |_, _| {
            ScreenSetup::standard(ActionCatalog::new(vec![
                ActionDefinition::new(OPEN, "Open")
                    .scope(CommandScope::Pane)
                    .shortcut(Shortcut::new(vec![Key::char('o')])),
            ]))
        })
        .unwrap();
        let mut controls =
            app.screen_controls(&mut screens, "Home", Preview(Availability::Available));
        assert_eq!(
            controls.refresh().unwrap().contextual_hints(),
            [(OPEN, "View image")]
        );
        for rule in [
            Availability::Hidden,
            Availability::Unavailable,
            Availability::RequiresPane(help),
        ] {
            controls.widgets.0 = rule;
            assert!(controls.refresh().unwrap().contextual_hints().is_empty());
        }
    }

    #[cfg(feature = "layout-config")]
    #[test]
    fn pane_shortcuts_only_highlight_single_normal_mode_characters() {
        let pane = PaneId("draft");
        let mut actions = ActionCatalog::new(vec![
            ActionDefinition::new(Action::FocusPane(pane), "Draft")
                .shortcut(Shortcut::new(vec![Key::ctrl('d')]))
                .shortcut(Shortcut::new(vec![Key::char('g'), Key::char('d')]))
                .shortcut(Shortcut {
                    modes: vec![Mode::Insert],
                    ..Shortcut::new(vec![Key::char('r')])
                }),
        ]);
        assert_eq!(actions.pane_shortcut(pane), None);
        actions.entries[0]
            .shortcuts
            .push(Shortcut::new(vec![Key::char('a')]));
        assert_eq!(actions.pane_shortcut(pane), Some('a'));
    }

    #[test]
    fn shared_hints_follow_effective_shortcuts_and_fit_whole_keys_across_groups() {
        use crate::text::search;

        let actions = ActionCatalog::new(vec![
            ActionDefinition::new(search::FORWARD, "Find")
                .shortcut(Shortcut::new(vec![Key::char('g'), Key::char('s')])),
            ActionDefinition::new(search::NEXT, "Next")
                .shortcut(Shortcut::new(vec![Key::char(']')])),
            ActionDefinition::new(Action::Commands, "Prompt")
                .shortcut(Shortcut::new(vec![Key::char(';')])),
            ActionDefinition::new(Action::Help, "Show help").command("guide"),
            ActionDefinition::new(Action::Yank, "Copy")
                .shortcut(Shortcut::new(vec![Key::char('y')])),
        ]);
        let label = String::from("copy");
        let local = [hints::HELP, (Action::Yank, label.as_str())];
        let theme = Theme::new(true);
        let line =
            |width| actions.hint_groups(theme, width, "界", &[hints::TEXT_SEARCH, &[], &local]);
        let full = line(100);
        assert_eq!(
            full.to_string(),
            "界 · g s find · ] next · ;guide help · y copy"
        );
        for key in ["g s", "]", ";guide", "y"] {
            assert!(
                full.spans
                    .iter()
                    .any(|span| span.content == key && span.style == theme.style(Role::Keybind))
            );
        }
        assert_eq!(line(11).to_string(), "界 · ] next");
        assert_eq!(line(10).to_string(), "界");
        assert_eq!(line(31).to_string(), "界 · g s find · ] next · y copy");
        assert_eq!(actions.hint_groups(theme, 0, "界", &[]).to_string(), "界");
    }

    #[test]
    fn shared_hints_keep_group_boundaries_and_skip_unavailable_entries() {
        let actions = ActionCatalog::new(vec![
            ActionDefinition::new(Action::Left, "Previous")
                .shortcut(Shortcut::new(vec![Key::char('h')])),
            ActionDefinition::new(Action::Right, "Next")
                .shortcut(Shortcut::new(vec![Key::char('l')])),
        ]);
        let left = [(Action::Left, "move")];
        let right = [(Action::Right, "move")];
        let theme = Theme::new(false);
        let line = actions.hint_groups(theme, 15, "", &[&[hints::HELP], &left, &right]);
        assert_eq!(line.to_string(), "h move · l move");
        let combined = [left[0], right[0]];
        assert_eq!(
            actions.hint_line(theme, 8, "", &combined).to_string(),
            "h/l move"
        );
    }

    #[test]
    fn function_key_hints_use_keyboard_labels() {
        let actions = ActionCatalog::new(vec![
            ActionDefinition::new(Action::Help, "Help")
                .shortcut(Shortcut::new(vec![Key::code(KeyCode::F(1))])),
        ]);
        assert_eq!(actions.hint_key(Action::Help).as_deref(), Some("F1"));
        assert_eq!(Key::code(KeyCode::F(12)).label(), "F12");
    }

    #[test]
    fn navigation_hints_prefer_j_and_k_when_bound() {
        for (action, arrow, letter) in [
            (Action::Down, KeyCode::Down, 'j'),
            (Action::Up, KeyCode::Up, 'k'),
            (Action::NextField, KeyCode::Down, 'j'),
            (Action::PreviousField, KeyCode::Up, 'k'),
        ] {
            let mut actions = ActionCatalog::new(vec![
                ActionDefinition::new(action, "Move")
                    .shortcut(Shortcut::new(vec![Key::code(arrow)]))
                    .shortcut(Shortcut::new(vec![Key::char(letter)])),
            ]);
            assert_eq!(actions.hint_key(action), Some(letter.to_string()));
            actions.entries[0].shortcuts.pop();
            assert_eq!(actions.hint_key(action), Some(Key::code(arrow).label()));
        }
    }

    #[test]
    fn pane_hints_follow_focus_and_use_the_available_width() {
        use crate::theme::InterfaceStyle;
        let files = PaneId("files");
        let preview = PaneId("preview");
        let actions = ActionCatalog::new(
            [(files, 'f'), (preview, 'v')]
                .map(|(id, key)| {
                    ActionDefinition::new(Action::FocusPane(id), "Focus")
                        .shortcut(Shortcut::new(vec![Key::char(key)]))
                })
                .to_vec(),
        );
        let hints = [
            (Action::FocusPane(files), "files"),
            (Action::FocusPane(preview), "preview"),
        ];
        for style in InterfaceStyle::ALL {
            let theme = Theme::new(true).with_interface_style(style);
            let row =
                |width, pane| actions.pane_hint_line(theme, width, "PANE · NORMAL", pane, &hints);
            let line = row(80, files);
            assert!(line.to_string().contains("preview"));
            assert_ne!(line, row(80, preview));
            if style != InterfaceStyle::Classic {
                assert_eq!(line.width(), 80);
            }
            for width in 16..=80 {
                assert!(
                    row(width, files).width() <= width.into(),
                    "{style:?}: {width}"
                );
            }
        }
    }

    #[test]
    fn hints_group_available_keys_and_respect_the_action() {
        let mark = Action::Custom("mark");
        let prev = Action::Custom("previous");
        let next = Action::Custom("next");
        let mut actions = ActionCatalog::new(vec![
            ActionDefinition::new(mark, "Mark")
                .shortcut(Shortcut::new(vec![Key::code(KeyCode::Enter)]))
                .shortcut(Shortcut::new(vec![Key::char(' ')])),
            ActionDefinition::new(prev, "Previous")
                .shortcut(Shortcut::new(vec![Key::code(KeyCode::PageUp)])),
            ActionDefinition::new(next, "Next")
                .shortcut(Shortcut::new(vec![Key::code(KeyCode::PageDown)])),
        ]);
        let hints = [(prev, "pages"), (next, "pages"), (mark, "mark")];
        let line = |actions: &ActionCatalog, width| {
            actions
                .hint_line(Theme::new(false), width, "", &hints)
                .to_string()
        };
        assert_eq!(line(&actions, 40), "PgUp/PgDn pages · Space mark");
        assert_eq!(line(&actions, 14), "Space mark");
        actions.entries.remove(1);
        assert_eq!(line(&actions, 40), "PgDn pages · Space mark");
    }

    #[test]
    fn hints_resolve_sequences_commands_and_alternate_enter_by_display_width() {
        let actions = ActionCatalog::new(vec![
            ActionDefinition::new(Action::Commands, "Open")
                .shortcut(Shortcut::new(vec![Key::char(';')])),
            ActionDefinition::new(Action::Accept, "Use")
                .shortcut(Shortcut::new(vec![Key::char('l')]))
                .shortcut(Shortcut::new(vec![Key::code(KeyCode::Enter)])),
            ActionDefinition::new(Action::Custom("top"), "Top")
                .shortcut(Shortcut::new(vec![Key::char('g'), Key::char('g')])),
            ActionDefinition::new(Action::Help, "Help").command("help"),
        ]);
        let theme = Theme::new(false);
        assert_eq!(actions.hint_key(Action::Accept).as_deref(), Some("Enter"));
        assert_eq!(
            actions.hint_key(Action::Custom("top")).as_deref(),
            Some("g g")
        );
        let hints = [
            (Action::Filter, "missing"),
            (Action::Accept, "a long label"),
            (Action::Help, ""),
        ];
        let line = actions.hint_line(theme, 10, "界", &hints);
        assert_eq!(line.to_string(), "界 · ;help");
        assert_eq!(line.width(), 10);
        assert_eq!(actions.hint_line(theme, 9, "界", &hints).to_string(), "界");
        assert_eq!(actions.hint_line(theme, 5, "", &hints).to_string(), ";help");
        let no_prompt = ActionCatalog::new(vec![
            ActionDefinition::new(Action::Help, "Help").command("help"),
        ]);
        assert_eq!(no_prompt.hint_key(Action::Help), None);
    }
}
