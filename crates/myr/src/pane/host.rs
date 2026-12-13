use crate::focus::{Focus, PaneId};
use std::collections::BTreeMap;

/// Retains inactive panes and coordinates temporary access to omitted screen panes.
/// Use `PaneHost<()>` when widgets are retained in ordinary application fields.
/// The same widget can be resumed at a fixed or floating placement without reconstruction.
/// No screen routing, model loading or navigation history is involved.
pub struct PaneHost<W = ()> {
    pub retained: BTreeMap<PaneId, W>,
    return_focus: Option<PaneId>,
    pub(super) floating: Option<super::access::FloatingPane>,
}
impl<W> Default for PaneHost<W> {
    fn default() -> Self {
        Self {
            retained: BTreeMap::new(),
            return_focus: None,
            floating: None,
        }
    }
}
impl<W> PaneHost<W> {
    pub fn stash(&mut self, id: PaneId, active: &mut Option<W>) {
        if let Some(widget) = active.take() {
            self.retained.insert(id, widget);
        }
    }
    /// Resume after the host has already moved focus. Never replaces another active pane.
    pub fn resume(&mut self, id: PaneId, active: &mut Option<W>) -> bool {
        if active.is_some() {
            return false;
        }
        *active = self.retained.remove(&id);
        active.is_some()
    }
    pub fn remember_focus(&mut self, focus: &Focus) {
        self.return_focus = Some(focus.context().pane);
    }
    /// A missing fixed target means the caller is presenting this pane as a float.
    pub fn activate(&mut self, id: PaneId, active: &mut Option<W>, focus: &mut Focus) -> bool {
        if !self.resume(id, active) {
            return false;
        }
        if !focus.is_focused(id) {
            self.remember_focus(focus);
            focus.focus(id);
        }
        true
    }
    pub fn restore_focus(&mut self, id: PaneId, focus: &mut Focus) {
        let previous = self.return_focus.take();
        if focus.is_focused(id) && !previous.is_some_and(|id| focus.focus(id)) {
            focus.cycle(true);
        }
    }
}
