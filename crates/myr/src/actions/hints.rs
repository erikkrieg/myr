//! Short labels for [`ActionCatalog::hint_line`](super::ActionCatalog::hint_line)
//! and [`ActionCatalog::hint_groups`](super::ActionCatalog::hint_groups).
//! The active catalog supplies the keys. These entries never install a binding.
use super::Hint;
use crate::{keys::Action, text::search};

/// Open contextual Help.
pub const HELP: Hint<'static> = (Action::Help, "help");
/// Open the command palette.
pub const COMMANDS: Hint<'static> = (Action::Commands, "commands");
/// Edit a list filter.
pub const FILTER: Hint<'static> = (Action::Filter, "filter");
/// Choose the sort order.
pub const SORT: Hint<'static> = (Action::Sort, "sort");
/// Open the navigation key selector, displaying only the bound key or command.
pub const NAVIGATION_KEYS: Hint<'static> = (Action::Custom("navigationKeys"), "");
/// Cancel a pending operation.
pub const CANCEL: Hint<'static> = (Action::Escape, "cancel");
/// Close a pane.
pub const CLOSE: Hint<'static> = (Action::Escape, "close");
/// Accept or cancel a choice.
pub const CHOOSE: &[Hint<'_>] = &[(Action::Accept, "choose"), CANCEL];
/// Start a search in either direction and move between matches.
pub const TEXT_SEARCH: &[Hint<'_>] = &[
    (search::FORWARD, "find"),
    (search::BACKWARD, "backward"),
    (search::NEXT, "next"),
    (search::PREVIOUS, "previous"),
];
