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
    commands: Vec<crate::commands::Command>,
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
        for command in &self.commands {
            catalog.define(
                crate::actions::ActionDefinition::from(command.clone())
                    .scope(crate::keys::CommandScope::Pane),
            );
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

#[derive(Clone, Copy)]
struct PointerCapture {
    context: Context,
    floating: Option<PaneId>,
    button: MouseButton,
}

/// Resolves widget bindings before host bindings and returns unconsumed app actions.
/// Domain work and selection of the retained widget remain with the host.
pub struct InputDispatcher {
    keymap: Keymap,
    keys: Keys,
    pointer: Option<PointerCapture>,
    editor_owner: Option<PaneId>,
    clipboard: crate::clipboard::Clipboard,
}
impl InputDispatcher {
    pub fn new(keymap: Keymap) -> Self {
        Self {
            keymap,
            keys: Keys::default(),
            pointer: None,
            editor_owner: None,
            clipboard: Default::default(),
        }
    }
    /// Pane snapshots and queued clipboard writes. The configured terminal runner manages this.
    pub fn clipboard(&mut self) -> &mut crate::clipboard::Clipboard {
        &mut self.clipboard
    }
    /// Retain this widget while its editor is active; focus changes do not change the owner.
    pub fn editor_owner(&self) -> Option<PaneId> {
        self.editor_owner
    }
    pub fn take_editor_request<W: Widget>(
        &mut self,
        pane: PaneId,
        widget: &mut W,
    ) -> Option<crate::editor::Request> {
        if self.editor_owner.is_some() {
            return None;
        }
        let request = widget.take_editor_request()?;
        self.editor_owner = Some(pane);
        Some(request)
    }
    pub fn editor_finished<W: Widget>(
        &mut self,
        result: std::io::Result<std::process::ExitStatus>,
        select: impl FnOnce(PaneId) -> W,
    ) -> Option<Outcome<W::Message>> {
        let owner = self.editor_owner.take()?;
        Some(select(owner).editor_finished(result))
    }
    pub fn set_keymap(&mut self, keymap: Keymap) {
        self.keymap = keymap;
        self.reset();
    }
    pub fn reset(&mut self) {
        self.keys.reset();
    }
    /// Current owner and button. Capture does not move keyboard focus.
    pub fn captured_pointer(&self) -> Option<(PaneId, MouseButton)> {
        self.pointer.map(|p| (p.context.pane, p.button))
    }
    /// Clear capture and return its owner for `Event::PointerCancelled` delivery.
    /// Call before changing routes or replacing retained widgets outside the runner.
    pub fn take_pointer_capture(&mut self) -> Option<(PaneId, MouseButton)> {
        self.pointer.take().map(|p| (p.context.pane, p.button))
    }
    pub fn pointer_is_valid<W>(&self, host: &PaneHost<W>, screen: &Focus) -> bool {
        self.pointer.is_none_or(|p| {
            host.focus(screen).context() == p.context && host.floating() == p.floating
        })
    }
    pub fn pending_label(&self) -> String {
        self.keys.pending_label()
    }
    pub fn active(
        &self,
        context: Context,
        mut widget_bindings: Vec<Binding>,
    ) -> Result<ActiveInput, String> {
        let key = crate::keys::Key::char('y');
        if matches!(context.mode, Mode::Normal | Mode::Visual)
            && !widget_bindings
                .iter()
                .chain(self.keymap.active(context))
                .any(|b| b.matches(context) && b.keys.first() == Some(&key))
        {
            widget_bindings.push(
                Binding::new(vec![key], Action::Yank, "Copy pane / selected rows")
                    .pane(context.pane)
                    .modes(&[Mode::Normal, Mode::Visual])
                    .command_scope(crate::keys::CommandScope::Pane),
            );
        }
        Ok(ActiveInput {
            context,
            map: self.keymap.with_active_bindings(context, widget_bindings)?,
            commands: Vec::new(),
        })
    }
    /// Pane navigation takes precedence over a widget-owned text input mode,
    /// unless the widget has an active screen overlay.
    pub fn context_for<V: Widget + ?Sized>(host: Context, widget: &V) -> Context {
        if host.mode == Mode::Pane && !widget.overlay_active() {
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
        let mut active = self.active(context, widget.bindings(context.pane))?;
        if context.mode != Mode::Pane {
            active.commands = widget.commands();
        }
        Ok(active)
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
        if self.editor_owner == Some(host_context.pane) {
            return Ok(InputResult::Handled);
        }
        let context = Self::context_for(host_context, widget);
        if let Event::Mouse(mouse) = &event {
            if let Some(capture) = self.pointer {
                if !self.pointer_is_valid(host, screen) {
                    return Ok(InputResult::Ignored);
                }
                match mouse.kind {
                    MouseEventKind::Drag(button) if button == capture.button => (),
                    MouseEventKind::Up(button) if button == capture.button => {
                        self.pointer = None;
                    }
                    _ => return Ok(InputResult::Ignored),
                }
            } else if !widget.overlay_active() {
                if matches!(mouse.kind, MouseEventKind::Drag(button) | MouseEventKind::Up(button) if widget.captures_pointer(button))
                {
                    return Ok(InputResult::Ignored);
                }
                let target = focus.target_at(Position::new(mouse.column, mouse.row));
                if matches!(mouse.kind, MouseEventKind::Down(_))
                    && let Some(pane) = target.filter(|pane| *pane != context.pane)
                {
                    self.reset();
                    return Ok(InputResult::Focus(pane, *mouse));
                }
                if target != Some(context.pane) {
                    return Ok(InputResult::Ignored);
                }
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
        if matches!(event, Event::Action(Action::Yank, _))
            && matches!(context.mode, Mode::Normal | Mode::Visual)
        {
            self.clipboard
                .yank_regions(context.pane, || widget.copy_text(), widget.copy_regions());
            return Ok(InputResult::Handled);
        }
        let unhandled = match &event {
            Event::Action(action, count) => InputResult::Action(*action, *count),
            _ => InputResult::Ignored,
        };
        let capture = match &event {
            Event::Mouse(mouse) if host_context.mode != Mode::Pane => match mouse.kind {
                MouseEventKind::Down(button) if widget.captures_pointer(button) => Some(button),
                _ => None,
            },
            _ => None,
        };
        let outcome = host.route_event(screen, widget, event, now);
        if !matches!(outcome, Outcome::Ignored)
            && let Some(button) = capture
        {
            self.pointer = Some(PointerCapture {
                context: host_context,
                floating: host.floating(),
                button,
            });
        }
        Ok(match outcome {
            Outcome::Ignored => unhandled,
            Outcome::Handled => InputResult::Handled,
            Outcome::Message(message) => InputResult::Message(message),
        })
    }
}
