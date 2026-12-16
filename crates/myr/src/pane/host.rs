use crate::focus::{Focus, PaneId};
use std::collections::BTreeMap;

/// Retains inactive panes and coordinates temporary access to omitted screen panes.
/// Use `PaneHost<()>` when widgets are retained in ordinary application fields.
/// The same widget can be resumed at a fixed or floating placement without reconstruction.
/// No screen routing, model loading or navigation history is involved.
pub struct PaneHost<W = ()> {
    /// Inactive values keyed by pane ID. `stash` inserts a value and `resume` takes it out.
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
    /// Move the active value into storage, replacing any value under `id`.
    /// An empty slot leaves storage unchanged. Focus stays with the caller.
    ///
    /// ```
    /// use myr::{focus::PaneId, pane::PaneHost};
    /// let mut panes = PaneHost::default();
    /// let id = PaneId("notes");
    /// let mut active = Some(String::from("draft"));
    /// panes.stash(id, &mut active);
    /// assert!(active.is_none());
    /// let mut busy = Some(String::from("other"));
    /// assert!(!panes.resume(id, &mut busy));
    /// assert_eq!(busy.as_deref(), Some("other"));
    /// assert!(panes.resume(id, &mut active));
    /// assert_eq!(active.as_deref(), Some("draft"));
    /// ```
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
    /// Save the current pane ID for one [`Self::restore_focus`] call.
    /// A later call replaces the previous return target.
    pub fn remember_focus(&mut self, focus: &Focus) {
        self.return_focus = Some(focus.context().pane);
    }
    /// Resume a stashed value and try to focus its ID. A successful return means
    /// the value moved. If the target is absent, the caller owns its placement.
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
    /// Consume the return target. Only move if `id` still has focus, falling
    /// back to the previous visible pane if the saved target cannot be focused.
    pub fn restore_focus(&mut self, id: PaneId, focus: &mut Focus) {
        let previous = self.return_focus.take();
        if focus.is_focused(id) && !previous.is_some_and(|id| focus.focus(id)) {
            focus.cycle(true);
        }
    }
}
