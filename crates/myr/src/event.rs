//! Input types for terminal applications and widgets.
//!
//! Implement [`Application::input`](crate::terminal::Application::input) to
//! receive [`WidgetEvent`] values ready for an input dispatcher. For raw
//! terminal reports, including key releases, override
//! [`Application::event`](crate::terminal::Application::event) with [`Event`].
//! The terminal types have the same identity as those in [`crate::crossterm`].

pub use crate::widget::Event as WidgetEvent;
pub use crossterm::event::{
    Event, KeyCode, KeyEvent, KeyEventKind, KeyEventState, KeyModifiers, MediaKeyCode,
    ModifierKeyCode, MouseButton, MouseEvent, MouseEventKind,
};
