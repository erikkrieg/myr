use crate::{
    actions::ActionDefinition,
    choice::ChoiceDialog,
    focus::{Focus, PaneId, Target},
    keys::{Action, BindingGroup, CommandScope},
    layout::{ArrangeError, Layout, ResolvedScreen},
    picker::{Item, Picker},
    table::{Column, Table},
    theme::{Role, Theme},
};
use ratatui::layout::{Rect, Size};

/// Temporary presentation of a retained pane. Widgets and domain state stay in the host.
/// Use the returned fixed targets and `floating()` to render each widget exactly once.
#[derive(Default)]
pub struct PaneAccess {
    floating: Option<Focus>,
}
impl PaneAccess {
    pub fn floating(&self) -> Option<PaneId> {
        self.floating.as_ref().map(|focus| focus.context().pane)
    }
    pub fn focus<'a>(&'a self, screen: &'a Focus) -> &'a Focus {
        self.floating.as_ref().unwrap_or(screen)
    }
    pub fn focus_mut<'a>(&'a mut self, screen: &'a mut Focus) -> &'a mut Focus {
        self.floating.as_mut().unwrap_or(screen)
    }
    /// Focus an in-grid pane or lend an omitted pane its own floating focus scope.
    /// Unknown IDs leave the current presentation untouched.
    pub fn open(
        &mut self,
        id: PaneId,
        layout: &Layout,
        terminal: Size,
        screen: &mut Focus,
    ) -> bool {
        let Some(pane) = layout
            .availability(terminal)
            .into_iter()
            .find(|p| p.target.id == id)
        else {
            return false;
        };
        if self.floating() == Some(id) {
            return true;
        }
        if pane.in_grid {
            if !screen.focus(id) {
                return false;
            }
            self.floating = None;
        } else {
            self.floating = Some(Focus::new(vec![pane.target], id).expect("One pane"));
        }
        true
    }
    pub fn close(&mut self, screen: &mut Focus) -> bool {
        if self.floating.take().is_none() {
            return false;
        }
        screen.ensure_visible();
        true
    }
    /// A float stays open across resizes. Its grid slot is vacant until the host closes it.
    /// Keep the screen's geometry current so closing restores a visible focus target.
    pub fn arrange(
        &self,
        layout: &Layout,
        terminal: Size,
        area: Rect,
        screen: &mut Focus,
    ) -> Result<Vec<Target>, ArrangeError> {
        screen.clear_areas();
        let mut targets = layout.select(terminal).targets(area)?;
        targets.retain(|target| Some(target.id) != self.floating());
        for target in &targets {
            screen.set_area(target.id, target.area);
        }
        screen.ensure_visible();
        Ok(targets)
    }
}

pub fn panes_action() -> ActionDefinition {
    ActionDefinition::new(
        Action::Custom("panes"),
        "Focus a pane, including panes omitted by this layout",
    )
    .scope(CommandScope::Screen)
    .group(BindingGroup::PaneNavigation)
    .command("panes")
}

/// The host handles the accepted ID with `PaneAccess::open` and supplies the retained widget.
pub fn pane_chooser(screen: &ResolvedScreen, terminal: Size, theme: Theme) -> ChoiceDialog<PaneId> {
    let entries: Vec<_> = screen
        .layout()
        .availability(terminal)
        .into_iter()
        .map(|pane| {
            let title = screen
                .pane(pane.target.id)
                .expect("Resolved pane")
                .title
                .value
                .clone();
            let status = if pane.in_grid {
                "In layout"
            } else {
                "Omitted · opens floating"
            };
            (pane.target.id, (title, status))
        })
        .collect();
    let picker = Picker::new(
        entries
            .iter()
            .map(|(id, (title, status))| {
                Item::new(*id, title, "").search_terms(format!("{} {status}", id.0))
            })
            .collect(),
    )
    .expect("Unique pane IDs");
    let table = Table::new(
        vec![
            Column::text("Pane", |entry: &(String, &'static str)| {
                theme.line(entry.0.clone(), Role::Text)
            })
            .unsortable(),
            Column::content("Placement", |entry: &(String, &'static str)| {
                theme.line(entry.1, Role::Muted)
            })
            .unsortable(),
        ],
        entries,
        None,
    )
    .expect("Unique pane IDs")
    .without_header();
    ChoiceDialog::new(PaneId("pane-chooser"), "Panes", picker, table)
}
