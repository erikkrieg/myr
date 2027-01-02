use super::{CommandDialog, CommandResult};
use crate::{
    actions::ActionCatalog,
    commands::Commands,
    focus::{Focus, PaneId},
    help::{Help, HelpPane},
    keys::Action,
    layout::{Error, Layout, PaneSettings},
    pane::{PaneHost, Presentation},
    theme::Theme,
    widget::WidgetRef,
};
use ratatui::{Frame, layout::Size};

/// Optional lifecycle for ordinary help and command-only panes.
/// Apps still supply the active actions, scope labels, IDs and pane settings.
pub struct UtilityPanes {
    /// Help for the originating pane, with its own filter and scroll position.
    pub help: HelpPane,
    /// Command palette for the originating pane's available actions.
    pub commands: CommandDialog,
    help_id: PaneId,
    commands_id: PaneId,
    origin: Origin,
    #[cfg(feature = "layout-config")]
    pub(crate) inspector: Option<InspectorCommand>,
}

#[cfg(feature = "layout-config")]
pub(crate) struct InspectorCommand {
    pub(crate) page: Option<usize>,
    pub(crate) action: Option<Action>,
}

#[cfg(feature = "layout-config")]
impl InspectorCommand {
    pub(crate) fn register(&self, actions: &mut ActionCatalog) -> Option<Action> {
        let name = ["inspect", "myrInspect", "myrInspector"]
            .into_iter()
            .find(|name| {
                !actions
                    .entries
                    .iter()
                    .filter_map(|entry| entry.command.as_ref())
                    .any(|command| {
                        std::iter::once(&command.name)
                            .chain(command.aliases)
                            .any(|candidate| candidate.eq_ignore_ascii_case(name))
                    })
            })?;
        let action = ["myr.inspect", "myr.inspector"]
            .into_iter()
            .map(Action::Custom)
            .find(|action| !actions.entries.iter().any(|entry| entry.action == *action))?;
        let command = crate::commands::Command::new(
            name,
            "Toggle the developer inspector or show page N",
            action,
        )
        .with_arguments()
        .require_exact_name();
        actions.entries.push(command.into());
        Some(action)
    }

    pub(crate) fn invoke(&mut self, intent: &UtilityIntent) -> bool {
        let (action, argument) = match intent {
            UtilityIntent::Action(action) => (*action, ""),
            UtilityIntent::Invocation(action, argument) => (*action, argument.trim()),
        };
        if self.action != Some(action) {
            return false;
        }
        if argument.is_empty() {
            self.page = self.page.is_none().then_some(0);
        } else if let Ok(page) = argument.parse::<usize>() {
            self.page = Some(page.saturating_sub(1));
        }
        true
    }
}

#[derive(Clone, Copy)]
enum Origin {
    Initial(PaneId),
    Snapshot(PaneId),
    #[cfg(feature = "layout-config")]
    Content(crate::focus::Context),
}

/// A message from a utility widget to pass to `UtilityPanes::complete`.
pub enum UtilityMessage {
    /// An action from help, including `Action::Escape` to cancel.
    Help(Action),
    /// The command palette's result, with no screen routes.
    Command(CommandResult<()>),
}
/// An accepted action for the host to handle after restoring the originating pane.
#[derive(Debug, PartialEq, Eq)]
pub enum UtilityIntent {
    /// Dispatch the action without arguments.
    Action(Action),
    /// Validate the argument text and dispatch the action in the original context.
    Invocation(Action, String),
}
/// Where to resume after a utility closes and what to do once focus returns.
pub struct UtilityReturn {
    /// Pane that supplied the actions shown in the utility.
    pub origin: PaneId,
    /// Action to run after restoring focus, or `None` on cancellation.
    pub intent: Option<UtilityIntent>,
}
impl UtilityReturn {
    /// Resume the originating fixed or floating pane. If it disappeared, keep visible focus
    /// and drop the intent rather than dispatching it to unrelated content.
    pub fn restore(
        self,
        host: &mut PaneHost<()>,
        focus: &mut Focus,
        layout: &Layout,
        terminal: Size,
    ) -> Option<UtilityIntent> {
        if !host.open_from(self.origin, layout, terminal, focus, None) {
            host.close(focus);
            focus.ensure_visible();
            return None;
        }
        self.intent
    }
}
impl UtilityPanes {
    /// Register Help and Commands under their pane IDs in the layout.
    /// Use each pane's own `spec` when its layout name and ID differ.
    pub fn specs(help: PaneId, commands: PaneId) -> [crate::layout::PaneSpec; 2] {
        [
            HelpPane::spec(help.0, help),
            CommandDialog::<()>::spec(commands.0, commands),
        ]
    }

    /// Creates empty utility panes with `origin` as their initial return target.
    /// Returns an error if help and commands share a pane ID.
    pub fn new(
        help: PaneId,
        commands: PaneId,
        origin: PaneId,
        theme: Theme,
    ) -> Result<Self, String> {
        if help == commands {
            return Err("Help and commands must use distinct pane IDs".into());
        }
        Ok(Self {
            help: HelpPane::new(Help::new(&[])),
            commands: CommandDialog::from_commands(Commands::new(vec![])?, theme),
            help_id: help,
            commands_id: commands,
            origin: Origin::Initial(origin),
            #[cfg(feature = "layout-config")]
            inspector: None,
        })
    }
    #[cfg(feature = "layout-config")]
    pub(crate) fn enable_inspector(&mut self, enabled: bool) {
        self.inspector = enabled.then_some(InspectorCommand {
            page: Some(0),
            action: None,
        });
    }
    /// Returns whether `id` identifies either of the two utility panes.
    pub fn owns(&self, id: PaneId) -> bool {
        id == self.help_id || id == self.commands_id
    }
    #[cfg(feature = "layout-config")]
    pub(crate) fn destination(&self, action: Action) -> Option<PaneId> {
        match action {
            Action::FocusPane(id) => Some(id),
            Action::Custom("theme" | "style" | "background") => Some(crate::theme::THEMES),
            Action::Custom("panes") => Some(crate::pane::PANE_CHOOSER),
            Action::Help => Some(self.help_id),
            Action::Commands => Some(self.commands_id),
            _ => None,
        }
    }
    /// Returns the pane to resume when the utility closes.
    pub fn origin(&self) -> PaneId {
        match self.origin {
            Origin::Initial(id) | Origin::Snapshot(id) => id,
            #[cfg(feature = "layout-config")]
            Origin::Content(context) => context.pane,
        }
    }
    #[cfg(feature = "layout-config")]
    pub(crate) fn content_origin(&self) -> Option<crate::focus::Context> {
        match self.origin {
            Origin::Content(context) => Some(context),
            _ => None,
        }
    }
    #[cfg(feature = "layout-config")]
    pub(crate) fn reset_origin(&mut self, origin: PaneId) {
        self.origin = Origin::Initial(origin);
    }
    /// Refresh from the active app widget before opening a utility and while it is unfocused.
    /// Utility-to-utility navigation retains the original context instead of describing itself.
    pub fn refresh(
        &mut self,
        source: PaneId,
        actions: &ActionCatalog,
        scopes: [&str; 3],
        theme: Theme,
    ) -> Result<(), String> {
        if self.owns(source) && !matches!(self.origin, Origin::Initial(_)) {
            return Ok(());
        }
        self.update(Origin::Snapshot(source), actions, scopes, theme)
    }

    #[cfg(feature = "layout-config")]
    pub(crate) fn refresh_content(
        &mut self,
        context: crate::focus::Context,
        actions: &mut ActionCatalog,
        scopes: [&str; 3],
        theme: Theme,
    ) -> Result<(), String> {
        let action = self
            .inspector
            .as_ref()
            .and_then(|inspector| inspector.register(actions));
        self.update(Origin::Content(context), actions, scopes, theme)?;
        if let Some(inspector) = &mut self.inspector {
            inspector.action = action;
        }
        Ok(())
    }

    fn update(
        &mut self,
        source: Origin,
        actions: &ActionCatalog,
        scopes: [&str; 3],
        theme: Theme,
    ) -> Result<(), String> {
        let commands = actions.commands()?;
        #[cfg(feature = "layout-config")]
        if let Some(inspector) = &mut self.inspector {
            // Only a command inserted into this exact palette belongs to the inspector.
            inspector.action = None;
        }
        self.help
            .update(actions.help(scopes[0], scopes[1], scopes[2]));
        self.commands.update_actions(commands, theme);
        self.origin = source;
        Ok(())
    }
    /// Borrows the requested utility as a widget that emits `UtilityMessage`.
    /// Returns `None` for any other pane ID.
    pub fn widget(&mut self, id: PaneId) -> Option<WidgetRef<'_, UtilityMessage>> {
        if id == self.help_id {
            Some(WidgetRef::retained(&mut self.help, UtilityMessage::Help))
        } else if id == self.commands_id {
            Some(WidgetRef::retained(
                &mut self.commands,
                UtilityMessage::Command,
            ))
        } else {
            None
        }
    }
    /// Apply normal pane settings and draw once; no separate overlay or focus stack.
    pub fn draw(
        &mut self,
        frame: &mut Frame,
        id: PaneId,
        settings: &PaneSettings,
        presentation: Presentation,
    ) -> Option<Result<(), Error>> {
        if id == self.help_id {
            Some(self.help.draw(frame, settings, presentation))
        } else if id == self.commands_id {
            Some(self.commands.draw(frame, settings, presentation))
        } else {
            None
        }
    }
    /// Command acceptance and cancellation clear the input for the next opening.
    pub fn complete(&mut self, message: UtilityMessage) -> Option<UtilityReturn> {
        let intent = match message {
            UtilityMessage::Help(Action::Escape) => None,
            UtilityMessage::Command(CommandResult::Close) => {
                self.commands.reset_input();
                None
            }
            UtilityMessage::Help(action) => Some(UtilityIntent::Action(action)),
            UtilityMessage::Command(CommandResult::Action(action)) => {
                self.commands.reset_input();
                Some(UtilityIntent::Action(action))
            }
            UtilityMessage::Command(CommandResult::Invocation(action, args)) => {
                self.commands.reset_input();
                Some(UtilityIntent::Invocation(action, args))
            }
            UtilityMessage::Command(CommandResult::None | CommandResult::Destination(())) => {
                return None;
            }
        };
        Some(UtilityReturn {
            origin: self.origin(),
            intent,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Widget,
        commands::Command,
        crossterm::event::KeyCode,
        focus::Kind,
        layout::*,
        widget::{Event, Outcome},
    };
    use std::time::Instant;
    const HELP: PaneId = PaneId("help");
    const COMMANDS: PaneId = PaneId("commands");
    const RECORDS: PaneId = PaneId("records");
    fn actions() -> ActionCatalog {
        ActionCatalog::new(vec![
            Command::new("cd", "Change directory", Action::Custom("cd"))
                .with_arguments()
                .into(),
        ])
    }
    fn config(floating: bool) -> Configuration {
        let panes = PaneCatalog::new(vec![
            HelpPane::spec("help", HELP),
            CommandDialog::<()>::spec("commands", COMMANDS),
            PaneSpec {
                name: "records".to_owned().into(),
                id: RECORDS,
                kind: Kind::Display,
                minimum: Size::new(1, 1),
                widget: WidgetSettings::default(),
                defaults: PanePatch::default(),
            },
        ])
        .unwrap();
        let mut grid = LayoutSpec::new(GridSpec::rows(&[&["records", "help", "commands"]]));
        if floating {
            grid.variants.push((
                Condition::Compare(Dimension::Cols, Comparison::Less, 50).into(),
                GridSpec::rows(&[&["help"]]).into(),
            ));
            grid.variants.push((
                Condition::Compare(Dimension::Cols, Comparison::Less, 100).into(),
                GridSpec::rows(&[&["records"]]).into(),
            ));
        }
        resolve(
            &panes,
            &[ScreenSpec::new("home", grid)],
            &Overrides::default(),
        )
        .unwrap()
    }
    fn send(utilities: &mut UtilityPanes, id: PaneId, event: Event) -> Option<UtilityMessage> {
        utilities
            .widget(id)
            .unwrap()
            .event(event, Instant::now())
            .message()
    }
    #[test]
    fn utility_panes_clear_cancelled_drafts_and_return_arguments_to_fixed_or_floating_origin() {
        for width in [120, 80, 40] {
            let config = config(true);
            let layout = config.screen("home").unwrap().layout();
            let size = Size::new(width, 30);
            let mut host = PaneHost::default();
            let mut focus = Focus::new(layout.panes(), RECORDS).unwrap();
            let mut utilities =
                UtilityPanes::new(HELP, COMMANDS, RECORDS, Theme::new(false)).unwrap();
            utilities
                .refresh(
                    RECORDS,
                    &actions(),
                    ["Pane", "Screen", "App"],
                    Theme::new(false),
                )
                .unwrap();
            host.open(COMMANDS, layout, size, &mut focus);
            send(
                &mut utilities,
                COMMANDS,
                Event::Paste("cd folder with spaces".into()),
            );
            let close = send(&mut utilities, COMMANDS, Event::Key(KeyCode::Esc.into())).unwrap();
            assert!(
                utilities
                    .complete(close)
                    .unwrap()
                    .restore(&mut host, &mut focus, layout, size)
                    .is_none()
            );
            assert_eq!(host.focus(&focus).context().pane, RECORDS);
            host.open(COMMANDS, layout, size, &mut focus);
            let empty = send(&mut utilities, COMMANDS, Event::Key(KeyCode::Enter.into())).unwrap();
            assert_eq!(
                utilities.complete(empty).unwrap().intent,
                Some(UtilityIntent::Action(Action::Custom("cd")))
            );
            send(
                &mut utilities,
                COMMANDS,
                Event::Paste("cd folder with spaces".into()),
            );
            let accepted =
                send(&mut utilities, COMMANDS, Event::Key(KeyCode::Enter.into())).unwrap();
            assert_eq!(
                utilities
                    .complete(accepted)
                    .unwrap()
                    .restore(&mut host, &mut focus, layout, size),
                Some(UtilityIntent::Invocation(
                    Action::Custom("cd"),
                    "folder with spaces".into()
                ))
            );
            assert_eq!(host.focus(&focus).context().pane, RECORDS);
            // The accepted draft was cleared; an empty query now accepts cd without arguments.
            let accepted =
                send(&mut utilities, COMMANDS, Event::Key(KeyCode::Enter.into())).unwrap();
            assert_eq!(
                utilities.complete(accepted).unwrap().intent,
                Some(UtilityIntent::Action(Action::Custom("cd")))
            );
        }
    }
    #[test]
    fn utility_panes_never_dispatch_to_a_fallback_when_the_origin_disappears() {
        let config = config(true);
        let layout = config.screen("home").unwrap().layout();
        let mut host = PaneHost::default();
        let mut focus = Focus::new(layout.panes(), RECORDS).unwrap();
        let size = Size::new(80, 30);
        host.open(COMMANDS, layout, size, &mut focus);
        let returned = UtilityReturn {
            origin: PaneId("removed"),
            intent: Some(UtilityIntent::Action(Action::Accept)),
        };
        assert!(
            returned
                .restore(&mut host, &mut focus, layout, size)
                .is_none()
        );
        assert!(host.floating().is_none());
        assert_eq!(host.focus(&focus).context().pane, RECORDS);
    }
    #[test]
    fn utility_panes_can_start_with_help_as_the_only_context() {
        let theme = Theme::new(false);
        let mut utilities = UtilityPanes::new(HELP, COMMANDS, HELP, theme).unwrap();
        utilities
            .refresh(HELP, &actions(), ["Pane", "Screen", "App"], theme)
            .unwrap();
        assert!(
            utilities
                .help
                .lines(theme, 100)
                .iter()
                .any(|l| l.to_string().contains("Change directory"))
        );
        utilities
            .refresh(COMMANDS, &ActionCatalog::new(vec![]), ["", "", ""], theme)
            .unwrap();
        assert_eq!(utilities.origin(), HELP);
        let accepted = send(&mut utilities, COMMANDS, Event::Key(KeyCode::Enter.into())).unwrap();
        assert_eq!(
            utilities.complete(accepted).unwrap().intent,
            Some(UtilityIntent::Action(Action::Custom("cd")))
        );
    }
    #[test]
    fn utility_panes_keep_help_context_and_filter_when_switching_utilities() {
        let theme = Theme::new(false);
        let mut utilities = UtilityPanes::new(HELP, COMMANDS, RECORDS, theme).unwrap();
        utilities
            .refresh(RECORDS, &actions(), ["Pane", "Screen", "App"], theme)
            .unwrap();
        send(&mut utilities, HELP, Event::Action(Action::Filter, 1));
        send(&mut utilities, HELP, Event::Paste("directory".into()));
        send(&mut utilities, HELP, Event::Action(Action::Accept, 1));
        utilities
            .refresh(HELP, &ActionCatalog::new(vec![]), ["Wrong", "", ""], theme)
            .unwrap();
        utilities
            .refresh(
                COMMANDS,
                &ActionCatalog::new(vec![]),
                ["Wrong", "", ""],
                theme,
            )
            .unwrap();
        assert_eq!(utilities.origin(), RECORDS);
        assert_eq!(utilities.help.query(), "directory");
        assert!(
            utilities
                .help
                .lines(theme, 100)
                .iter()
                .any(|l| l.to_string().contains("Change directory"))
        );
        let result = send(&mut utilities, HELP, Event::Action(Action::Escape, 1)).unwrap();
        let returned = utilities.complete(result).unwrap();
        assert_eq!(returned.origin, RECORDS);
        assert_eq!(returned.intent, None);
        assert!(utilities.widget(PaneId("unknown")).is_none());
        assert!(matches!(
            utilities
                .widget(HELP)
                .unwrap()
                .event(Event::Paste("ignored".into()), Instant::now()),
            Outcome::Ignored
        ));
    }
}
