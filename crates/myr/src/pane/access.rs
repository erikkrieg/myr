use super::PaneHost;
use crate::{
    actions::ActionDefinition,
    choice::ChoiceDialog,
    focus::{Focus, PaneId, Target},
    keys::{Action, BindingGroup, CommandScope},
    layout::{ArrangeError, Layout, ResolvedScreen},
    picker::{Item, Picker},
    table::{Column, Table, Width},
    theme::{Role, Theme},
};
use ratatui::layout::{Rect, Size};

pub(super) struct FloatingPane {
    focus: Focus,
    follows_layout: bool,
}

impl<W> PaneHost<W> {
    /// Returns the focused ID in the floating scope, or `None` if no float is open.
    pub fn floating(&self) -> Option<PaneId> {
        self.floating.as_ref().map(|pane| pane.focus.context().pane)
    }
    /// Borrows the floating pane's focus if open, or `screen` otherwise.
    pub fn focus<'a>(&'a self, screen: &'a Focus) -> &'a Focus {
        self.floating.as_ref().map_or(screen, |pane| &pane.focus)
    }
    /// Returns mutable access to the floating pane's focus if open, or to `screen`
    /// otherwise. Changes to a floating pane's focus leave `screen` intact.
    pub fn focus_mut<'a>(&'a mut self, screen: &'a mut Focus) -> &'a mut Focus {
        self.floating
            .as_mut()
            .map_or(screen, |pane| &mut pane.focus)
    }
    /// Focus an in-grid pane or give an omitted/configured float its own focus scope.
    /// Unknown and unavailable IDs leave the current presentation untouched.
    pub fn open(
        &mut self,
        id: PaneId,
        layout: &Layout,
        terminal: Size,
        screen: &mut Focus,
    ) -> bool {
        let from = self.focus(screen).context().pane;
        self.open_from(id, layout, terminal, screen, Some(from))
    }
    #[cfg(feature = "layout-config")]
    pub(crate) fn has_modal(&self) -> bool {
        self.floating
            .as_ref()
            .is_some_and(|pane| !pane.follows_layout)
    }
    pub(crate) fn open_from(
        &mut self,
        id: PaneId,
        layout: &Layout,
        terminal: Size,
        screen: &mut Focus,
        from: Option<PaneId>,
    ) -> bool {
        let Some(target) = layout.focus_target(screen, id) else {
            return false;
        };
        if self.floating() == Some(id) {
            return true;
        }
        if layout.select(terminal).panes().any(|pane| pane.id == id) {
            if !screen.focus_from(id, from) {
                return false;
            }
            self.floating = None;
        } else {
            self.floating = Some(FloatingPane {
                focus: Focus::new(vec![target], id).expect("One focusable pane"),
                follows_layout: true,
            });
            screen.remember_origin(id, from);
        }
        true
    }
    /// Enter an application-owned modal whose placement is independent of the screen grid.
    /// Use a distinct target ID and call `close` when the application dismisses the modal.
    pub fn open_floating(&mut self, target: Target) -> bool {
        if !target.focusable {
            return false;
        }
        if self.floating() != Some(target.id) {
            self.floating = Some(FloatingPane {
                focus: Focus::new(vec![target], target.id).expect("One focusable pane"),
                follows_layout: false,
            });
        }
        true
    }
    /// Dismisses the floating pane and restores screen focus, falling back to the
    /// first visible target if needed. Returns `false` if no float was open.
    pub fn close(&mut self, screen: &mut Focus) -> bool {
        if self.floating.take().is_none() {
            return false;
        }
        screen.ensure_visible();
        true
    }
    /// Removing a placement leaves the current float open until dismissal.
    /// Making a layout float passive, unavailable or unregistered closes it.
    /// Application modals stay open until closed.
    /// If it becomes a grid member, that slot stays vacant to avoid a second rendering.
    /// Keep the screen's geometry current so closing restores a visible focus target.
    pub fn arrange(
        &mut self,
        layout: &Layout,
        terminal: Size,
        area: Rect,
        screen: &mut Focus,
    ) -> Result<Vec<Target>, ArrangeError> {
        if self.floating.as_ref().is_some_and(|pane| {
            let id = pane.focus.context().pane;
            pane.follows_layout && (!layout.retains_float(id) || !screen.is_available(id))
        }) {
            self.close(screen);
        }
        screen.clear_areas();
        let mut targets = layout.select(terminal).targets(area)?;
        targets
            .retain(|target| Some(target.id) != self.floating() && screen.is_available(target.id));
        for target in &targets {
            screen.set_area(target.id, target.area);
        }
        screen.ensure_visible();
        Ok(targets)
    }
}

/// Defines the screen command `:panes` for opening the pane chooser.
pub fn panes_action() -> ActionDefinition {
    ActionDefinition::new(
        Action::Custom("panes"),
        "Focus a pane or open an omitted or floating pane",
    )
    .scope(CommandScope::Screen)
    .group(BindingGroup::PaneNavigation)
    .command("panes")
}

/// The host handles the accepted ID with `PaneHost::open` and supplies the retained widget.
pub fn pane_chooser(
    screen: &ResolvedScreen,
    terminal: Size,
    _theme: Theme,
) -> ChoiceDialog<PaneId> {
    choices(&pane_entries(screen, terminal))
}
pub(super) type PaneEntry = (PaneId, (String, &'static str));
pub(super) fn pane_entries(screen: &ResolvedScreen, terminal: Size) -> Vec<PaneEntry> {
    screen
        .layout()
        .availability(terminal)
        .into_iter()
        .filter(|pane| pane.target.id != super::PANE_CHOOSER && pane.target.focusable)
        .map(|pane| {
            let title = screen
                .pane(pane.target.id)
                .expect("Resolved pane")
                .title
                .value
                .clone();
            let status = if pane.in_grid {
                "In layout"
            } else if screen
                .layout()
                .floating()
                .any(|target| target.id == pane.target.id)
            {
                "Floating"
            } else {
                "Omitted · opens floating"
            };
            (pane.target.id, (title, status))
        })
        .collect()
}
pub(super) fn choices(entries: &[PaneEntry]) -> ChoiceDialog<PaneId> {
    let picker = Picker::new(
        entries
            .iter()
            .map(|(id, (title, status))| {
                Item::new(*id, title, "").search_terms(format!("{} {status}", id.0))
            })
            .collect(),
    )
    .expect("Unique pane IDs");
    // A centered chooser on a 20-column terminal has 12 cells including the gap when scrolling.
    let table = Table::new(
        vec![
            Column::text("Pane", |entry: &(String, &'static str)| {
                entry.0.clone().into()
            })
            .role(Role::Text)
            .unsortable()
            .width(Width::Flexible { min: 6 }),
            Column::text("Placement", |entry: &(String, &'static str)| entry.1.into())
                .role(Role::Muted)
                .unsortable()
                .width(Width::Flexible { min: 4 }),
        ],
        entries.to_vec(),
        None,
    )
    .expect("Unique pane IDs")
    .without_header()
    .fit_viewport_columns();
    ChoiceDialog::new(super::PANE_CHOOSER, "Panes", picker, table)
}
