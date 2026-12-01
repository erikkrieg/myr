use super::PaneHost;
use crate::{
    Widget,
    focus::{Direction, Focus, Mode},
    keys::Action,
    widget::{Event, Outcome},
};
use std::time::Instant;

impl<W> PaneHost<W> {
    /// Route to the focused widget, then pane navigation if it declines the event.
    /// In Pane mode, bypass widget input. Decode unhandled keys through the host keymap
    /// and pass the resulting action back here. Messages remain application-owned.
    pub fn route_event<V: Widget + ?Sized>(
        &mut self,
        screen: &mut Focus,
        widget: &mut V,
        event: Event,
        now: Instant,
    ) -> Outcome<V::Message> {
        if widget.overlay_active() || self.focus(screen).context().mode != Mode::Pane {
            let outcome = widget.event(event.clone(), now);
            if !matches!(outcome, Outcome::Ignored) {
                return outcome;
            }
        }
        if let Event::Action(action, _) = event
            && self.navigate(screen, action)
        {
            return Outcome::Handled;
        }
        Outcome::Ignored
    }

    /// Handle pane navigation or a widget's request to close its floating pane.
    /// Destination activation (`FocusPane`) still goes through `open`, with layout geometry.
    /// Returns false for application actions and Escape on an idle fixed pane.
    pub fn navigate(&mut self, screen: &mut Focus, action: Action) -> bool {
        match action {
            Action::Escape | Action::Parent if self.focus(screen).context().mode != Mode::Pane => {
                return self.close(screen);
            }
            Action::Escape | Action::NormalMode => {
                self.focus_mut(screen).set_mode(Mode::Normal);
            }
            Action::PaneMode => {
                self.focus_mut(screen).set_mode(Mode::Pane);
            }
            Action::FocusNext => self.focus_mut(screen).cycle(false),
            Action::FocusPrevious => self.focus_mut(screen).cycle(true),
            Action::FocusLeft => self.focus_mut(screen).move_to(Direction::Left),
            Action::FocusRight => self.focus_mut(screen).move_to(Direction::Right),
            Action::FocusUp => self.focus_mut(screen).move_to(Direction::Up),
            Action::FocusDown => self.focus_mut(screen).move_to(Direction::Down),
            _ => return false,
        }
        true
    }
}
