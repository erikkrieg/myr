use crate::{
    Widget,
    actions::ActionCatalog,
    focus::{Context, Focus, Mode, PaneId},
    keys::{Action, Binding, Dispatch, Keymap, Keys},
    pane::PaneHost,
    widget::{Event, Outcome},
};
use crossterm::event::{KeyEventKind, MouseButton, MouseEvent, MouseEventKind};
use ratatui::layout::Position;
use std::time::Instant;

/// The binding snapshot used for both dispatch and contextual discovery.
pub struct ActiveInput {
    pub context: Context,
    map: Keymap,
}
impl ActiveInput {
    pub fn bindings(&self) -> impl Iterator<Item = &Binding> {
        self.map.active(self.context)
    }
    /// Attach app metadata without restoring shortcuts shadowed by the active widget.
    /// The app supplies domain-available actions; shortcut scopes select their context.
    /// Commands without shortcuts remain available in every supplied context.
    pub fn actions(&self, application: &ActionCatalog) -> ActionCatalog {
        let mut catalog = ActionCatalog::default();
        for binding in self.bindings() {
            catalog.define(binding.clone().into());
        }
        for definition in &application.entries {
            if !definition.shortcuts.is_empty()
                && !definition
                    .bindings()
                    .iter()
                    .any(|b| b.matches(self.context))
            {
                continue;
            }
            let existing = catalog
                .entries
                .iter()
                .find(|e| e.action == definition.action);
            if existing.is_none() && definition.command.is_none() {
                continue;
            }
            let mut metadata = definition.clone();
            metadata.shortcuts.clear();
            if metadata.command.is_none() {
                metadata.command = existing.and_then(|e| e.command.clone());
            }
            catalog.define(metadata);
        }
        catalog
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum InputResult<M> {
    Ignored,
    Handled,
    Message(M),
    Action(Action, usize),
    /// Select this pane's retained widget, then dispatch the mouse event again.
    Focus(PaneId, MouseEvent),
}
impl<M> InputResult<M> {
    pub fn map_message<N>(self, map: impl FnOnce(M) -> N) -> InputResult<N> {
        match self {
            Self::Ignored => InputResult::Ignored,
            Self::Handled => InputResult::Handled,
            Self::Message(message) => InputResult::Message(map(message)),
            Self::Action(action, count) => InputResult::Action(action, count),
            Self::Focus(pane, mouse) => InputResult::Focus(pane, mouse),
        }
    }
}

/// Resolves widget bindings before host bindings and returns unconsumed app actions.
/// Domain work and selection of the retained widget remain with the host.
pub struct InputDispatcher {
    keymap: Keymap,
    keys: Keys,
}
impl InputDispatcher {
    pub fn new(keymap: Keymap) -> Self {
        Self {
            keymap,
            keys: Keys::default(),
        }
    }
    pub fn set_keymap(&mut self, keymap: Keymap) {
        self.keymap = keymap;
        self.reset();
    }
    pub fn reset(&mut self) {
        self.keys.reset();
    }
    pub fn pending_label(&self) -> String {
        self.keys.pending_label()
    }
    pub fn active(
        &self,
        context: Context,
        widget_bindings: Vec<Binding>,
    ) -> Result<ActiveInput, String> {
        Ok(ActiveInput {
            context,
            map: self.keymap.with_active_bindings(context, widget_bindings)?,
        })
    }
    /// Pane navigation takes precedence over a widget-owned text input mode.
    pub fn context_for<V: Widget + ?Sized>(host: Context, widget: &V) -> Context {
        if host.mode == Mode::Pane {
            host
        } else {
            widget.context(host.pane).unwrap_or(host)
        }
    }
    pub fn active_for<V: Widget + ?Sized>(
        &self,
        host: Context,
        widget: &V,
    ) -> Result<ActiveInput, String> {
        let context = Self::context_for(host, widget);
        self.active(context, widget.bindings(context.pane))
    }
    pub fn event<W, V: Widget + ?Sized>(
        &mut self,
        host: &mut PaneHost<W>,
        screen: &mut Focus,
        widget: &mut V,
        event: Event,
        now: Instant,
    ) -> Result<InputResult<V::Message>, String> {
        let focus = host.focus(screen);
        let host_context = focus.context();
        let context = Self::context_for(host_context, widget);
        if let Event::Mouse(mouse) = &event {
            let target = focus.target_at(Position::new(mouse.column, mouse.row));
            if mouse.kind == MouseEventKind::Down(MouseButton::Left)
                && let Some(pane) = target.filter(|pane| *pane != context.pane)
            {
                self.reset();
                return Ok(InputResult::Focus(pane, *mouse));
            }
            if target != Some(context.pane) {
                return Ok(InputResult::Ignored);
            }
        }
        let event = if let Event::Key(key) = event {
            if key.kind == KeyEventKind::Release {
                return Ok(InputResult::Ignored);
            }
            let active = self.active(context, widget.bindings(context.pane))?;
            match self.keys.feed(&active.map, context, key, now) {
                Dispatch::Action(action, count) => Event::Action(action, count.unwrap_or(1)),
                Dispatch::Text(key) => Event::Key(key),
                Dispatch::Ignored => Event::Key(key),
                Dispatch::Pending => return Ok(InputResult::Handled),
            }
        } else {
            event
        };
        let unhandled = match &event {
            Event::Action(action, count) => InputResult::Action(*action, *count),
            _ => InputResult::Ignored,
        };
        Ok(match host.route_event(screen, widget, event, now) {
            Outcome::Ignored => unhandled,
            Outcome::Handled => InputResult::Handled,
            Outcome::Message(message) => InputResult::Message(message),
        })
    }
}
