use crate::{
    Widget,
    actions::ActionCatalog,
    focus::{Context, Focus, Mode, NavigationKeys, PaneId},
    keys::{Action, Binding, Dispatch, Keymap, Keys},
    pane::PaneHost,
    widget::{Event, Outcome},
};
use crossterm::event::{KeyEventKind, MouseButton, MouseEvent, MouseEventKind};
use ratatui::layout::Position;
use std::time::Instant;

/// The binding snapshot used for both dispatch and contextual discovery.
pub struct ActiveInput {
    /// Pane, widget kind, and mode used to resolve this set of bindings.
    pub context: Context,
    map: Keymap,
    commands: Vec<crate::commands::Command>,
}
impl ActiveInput {
    /// Borrows the effective bindings after widget and host shortcuts are combined.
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

/// Result of routing one event in the active focus scope.
#[derive(Debug, PartialEq, Eq)]
pub enum InputResult<M> {
    /// No action to run. Keep input scoped to the active pane.
    Ignored,
    /// The interaction consumed the event, possibly as a key prefix.
    Handled,
    /// Deliver a widget's typed intent to the host once.
    Message(M),
    /// Handle an unconsumed action and its repeat count in the host.
    Action(Action, usize),
    /// A press targeted another pane. If focus moves, deliver it to that pane.
    Focus(PaneId, MouseEvent),
}
impl<M> InputResult<M> {
    /// Transforms only `InputResult::Message`, passing every other result through unchanged.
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum EditorOwner {
    Widget(PaneId),
    #[cfg(feature = "layout-config")]
    Configuration,
    #[cfg(feature = "layout-config")]
    Application,
}

/// Resolves widget bindings before host bindings and returns unconsumed app actions.
/// Domain work and selection of the retained widget remain with the host.
pub struct InputDispatcher {
    keymap: Keymap,
    event_serial: u64,
    activation: u64,
    keys: Keys,
    pointer: Option<PointerCapture>,
    pub(crate) editor: Option<EditorOwner>,
    clipboard: crate::clipboard::Clipboard,
    app_yanks: Vec<PaneId>,
    navigation_keys: NavigationKeys,
    requested_navigation: NavigationKeys,
    back_to_parent: bool,
}
impl Default for InputDispatcher {
    /// Start with Myr's [application controls](Keymap::application) and
    /// [Shift+H/J/K/L pane navigation](NavigationKeys::ShiftHjkl).
    fn default() -> Self {
        Self::new(Keymap::default())
    }
}
impl InputDispatcher {
    /// Retain one dispatcher across events so key prefixes, capture and editor
    /// ownership survive redraws. [`Self::set_keymap`] clears pending keys.
    /// Use [`Self::configure_navigation`] to override [`NavigationKeys::default`].
    pub fn new(keymap: Keymap) -> Self {
        Self {
            keymap,
            event_serial: 0,
            activation: 0,
            keys: Keys::default(),
            pointer: None,
            editor: None,
            clipboard: Default::default(),
            app_yanks: Vec::new(),
            navigation_keys: NavigationKeys::default(),
            requested_navigation: NavigationKeys::default(),
            back_to_parent: true,
        }
    }
    /// Set the requested controls. Changes wait for normal screen interaction;
    /// an active input, float, pointer gesture or external editor keeps its controls.
    pub fn configure_navigation(
        &mut self,
        keys: NavigationKeys,
        back_to_parent: bool,
        screen: &mut Focus,
    ) {
        self.requested_navigation = keys;
        self.back_to_parent = back_to_parent;
        if screen.navigation_keys().is_none() {
            screen.apply_navigation_keys(keys);
        }
        self.navigation_keys = screen.navigation_keys().unwrap_or(keys);
    }
    /// Apply a pending profile at an idle widget boundary. Widget state is retained.
    pub fn prepare<W, V: Widget + ?Sized>(
        &mut self,
        host: &PaneHost<W>,
        screen: &mut Focus,
        widget: &V,
    ) {
        let context = Self::context_for(host.focus(screen).context(), widget);
        if host.floating().is_none()
            && !widget.overlay_active()
            && matches!(context.mode, Mode::Normal | Mode::Pane)
            && self.pointer.is_none()
            && self.editor_owner().is_none()
        {
            screen.apply_navigation_keys(self.requested_navigation);
            if self.navigation_keys != self.requested_navigation {
                self.reset();
            }
            self.navigation_keys = self.requested_navigation;
        }
    }
    /// Status text for the effective controls, including screen versus widget scope.
    pub fn mode_label(&self, context: Context) -> &'static str {
        if context.is_text_search() {
            return if self.navigation_keys == NavigationKeys::Hl {
                "SEARCH"
            } else {
                "PANE · SEARCH"
            };
        }
        if self.navigation_keys == NavigationKeys::Hl {
            return context.mode.label();
        }
        match context.mode {
            Mode::Pane => "SCREEN · NORMAL",
            Mode::Normal => "PANE · NORMAL",
            Mode::Insert => "PANE · INSERT",
            Mode::Visual => "PANE · VISUAL",
            Mode::Filter => "PANE · FILTER",
            Mode::Command => "PANE · COMMAND",
        }
    }
    #[cfg(feature = "layout-config")]
    pub(crate) fn event_serial(&self) -> u64 {
        self.event_serial
    }
    pub(crate) fn activate(&mut self, scope: &str) {
        self.activation = self.activation.wrapping_add(1);
        self.clipboard.activate(scope);
    }

    #[cfg(feature = "layout-config")]
    pub(crate) fn activation(&self) -> u64 {
        self.activation
    }

    /// Pane snapshots and queued clipboard writes. The configured terminal runner manages this.
    pub fn clipboard(&mut self) -> &mut crate::clipboard::Clipboard {
        &mut self.clipboard
    }

    /// Route `y` and `:yank` in these panes to the host as [`Action::Yank`].
    /// This replaces the previous set. Other panes and widget overlays keep
    /// the standard copy behavior. Host actions can prepare content asynchronously.
    pub fn delegate_yank(&mut self, panes: impl IntoIterator<Item = PaneId>) {
        self.app_yanks = panes.into_iter().collect();
    }

    pub(crate) fn delegates_yank(&self, pane: PaneId) -> bool {
        self.app_yanks.contains(&pane)
    }
    /// Retain this widget while its editor is active; focus changes do not change the owner.
    pub fn editor_owner(&self) -> Option<PaneId> {
        match self.editor {
            Some(EditorOwner::Widget(id)) => Some(id),
            _ => None,
        }
    }
    /// Takes the widget's external editor request and records `pane` as its owner.
    /// Returns `None` if no request is pending or an editor is already active.
    pub fn take_editor_request<W: Widget>(
        &mut self,
        pane: PaneId,
        widget: &mut W,
    ) -> Option<crate::editor::Request> {
        if self.editor.is_some() {
            return None;
        }
        let request = widget.take_editor_request()?;
        self.editor = Some(EditorOwner::Widget(pane));
        Some(request)
    }
    /// Clears editor ownership and calls `select` with the original pane ID even if
    /// focus moved. Passes the exit status or I/O error to that widget and returns
    /// its outcome. With no owner, returns `None` without calling `select`.
    ///
    /// Only the pane ID is stored. If the same ID can occur on another visit,
    /// keep the original visit alive and have `select` return its widget.
    pub fn editor_finished<W: Widget>(
        &mut self,
        result: std::io::Result<std::process::ExitStatus>,
        select: impl FnOnce(PaneId) -> W,
    ) -> Option<Outcome<W::Message>> {
        let owner = self.editor_owner()?;
        self.editor = None;
        Some(select(owner).editor_finished(result))
    }
    /// Replaces the host keymap and clears any pending key sequence and repeat count.
    pub fn set_keymap(&mut self, keymap: Keymap) {
        self.keymap = keymap;
        self.reset();
    }
    /// Clears the key prefix and repeat count. Pointer capture and editor ownership persist.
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
    /// Returns `true` if there is no capture or if the host's focus context and
    /// floating pane still match those at the start of the gesture.
    pub fn pointer_is_valid<W>(&self, host: &PaneHost<W>, screen: &Focus) -> bool {
        self.pointer.is_none_or(|p| {
            host.focus(screen).context() == p.context && host.floating() == p.floating
        })
    }
    /// Returns the pending repeat count and key prefix as display text, or an empty
    /// string when neither is pending.
    pub fn pending_label(&self) -> String {
        self.keys.pending_label()
    }
    /// Combines shortcuts for `context`. Widget shortcuts take precedence over
    /// overlapping host sequences. `Mode::Pane` ignores widget shortcuts.
    ///
    /// Returns an error for invalid or conflicting bindings. In `Mode::Normal` and
    /// `Mode::Visual`, `y` is reserved for `Action::Yank` and cannot start a longer
    /// sequence.
    pub fn active(
        &self,
        context: Context,
        mut widget_bindings: Vec<Binding>,
    ) -> Result<ActiveInput, String> {
        let key = crate::keys::Key::char('y');
        if matches!(context.mode, Mode::Normal | Mode::Visual) {
            let mut has_yank = false;
            for binding in widget_bindings.iter().chain(self.keymap.active(context)) {
                if binding.matches(context) && binding.keys.first() == Some(&key) {
                    if binding.action != Action::Yank || binding.keys.len() != 1 {
                        return Err(
                            "Normal/Visual y is reserved for pane yank; choose another shortcut"
                                .into(),
                        );
                    }
                    has_yank = true;
                }
            }
            if !has_yank {
                widget_bindings.push(
                    Binding::new(vec![key], Action::Yank, "Copy pane / selected rows")
                        .pane(context.pane)
                        .modes(&[Mode::Normal, Mode::Visual])
                        .command_scope(crate::keys::CommandScope::Pane),
                );
            }
        }
        let map =
            self.keymap
                .with_active_bindings(context, widget_bindings, self.navigation_keys)?;
        let map = if self.navigation_keys != NavigationKeys::Hl {
            map.scoped_navigation(self.navigation_keys, context, self.back_to_parent)?
        } else {
            map
        };
        Ok(ActiveInput {
            context,
            map,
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
    /// Returns the bindings used for dispatch to `widget` given the host's current
    /// focus context. Includes widget commands outside `Mode::Pane`.
    /// Returns an error if `active` cannot combine the bindings.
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
    /// Dispatch once to the widget selected by `host.focus(screen)`.
    ///
    /// For keys, active widget bindings shadow overlapping host sequences.
    /// A pending prefix is handled. Unbound keys can still reach the widget.
    /// Use [`Self::active_for`] with the same context and widget for discovery.
    ///
    /// A message consumes the event. Handle a returned [`InputResult::Action`]
    /// with its count, without replaying the key. For [`InputResult::Focus`],
    /// apply the host's focus policy first. Only redispatch the mouse event
    /// if focus moved, with the new pane's widget.
    ///
    /// # Errors
    ///
    /// Returns a diagnostic if the active bindings cannot be composed, including
    /// a shortcut that conflicts with Normal or Visual mode's reserved `y`.
    ///
    /// # Examples
    ///
    /// ```
    /// use myr::{event::KeyCode, focus::{Focus, Kind, PaneId, Target},
    ///     interaction::{InputDispatcher, InputResult}, keys::{Action, DefaultBindings, Keymap},
    ///     pane::PaneHost, picker::Item, table::{Column, Table, TableWidget},
    ///     widget::Event};
    /// use std::time::Instant;
    ///
    /// let id = PaneId("items");
    /// let mut focus = Focus::new(vec![Target::new(id, Kind::Rows)], id)?;
    /// let mut panes = PaneHost::<()>::default();
    /// let map = Keymap::new(Keymap::defaults([DefaultBindings::Common]))?;
    /// let mut input = InputDispatcher::new(map);
    /// let column = Column::text("Item", |s: &&'static str| (*s).into()).unsortable();
    /// let table = Table::new(vec![column], vec![(3, "A"), (8, "B")], None)?;
    /// let rows = vec![Item::new(3, "A", ""), Item::new(8, "B", "")];
    /// let mut items = TableWidget::from_items(table, rows)?;
    /// let key = |c| Event::Key(KeyCode::Char(c).into());
    /// let now = Instant::now();
    /// assert_eq!(input.event(&mut panes, &mut focus, &mut items, key('j'), now)?,
    ///            InputResult::Handled);
    /// assert_eq!(items.rows().current(), Some(&8));
    /// assert_eq!(input.event(&mut panes, &mut focus, &mut items, key('?'), now)?,
    ///            InputResult::Action(Action::Help, 1));
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn event<W, V: Widget + ?Sized>(
        &mut self,
        host: &mut PaneHost<W>,
        screen: &mut Focus,
        widget: &mut V,
        event: Event,
        now: Instant,
    ) -> Result<InputResult<V::Message>, String> {
        self.event_if(host, screen, widget, event, now, |_, _, _| true)
    }

    pub(crate) fn event_if<W, V: Widget + ?Sized>(
        &mut self,
        host: &mut PaneHost<W>,
        screen: &mut Focus,
        widget: &mut V,
        event: Event,
        now: Instant,
        enabled: impl Fn(&Focus, Context, Action) -> bool,
    ) -> Result<InputResult<V::Message>, String> {
        self.event_serial = self.event_serial.wrapping_add(1);
        self.prepare(host, screen, widget);
        let focus = host.focus(screen);
        let mut host_context = focus.context();
        if self.editor_owner() == Some(host_context.pane) {
            return Ok(InputResult::Handled);
        }
        let mut context = Self::context_for(host_context, widget);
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
        if self.navigation_keys != NavigationKeys::Hl
            && matches!(
                event,
                Event::Mouse(MouseEvent {
                    kind: MouseEventKind::Down(_),
                    ..
                })
            )
            && host_context.mode == Mode::Pane
        {
            host.focus_mut(screen).set_mode(Mode::Normal);
            host_context = host.focus(screen).context();
            context = Self::context_for(host_context, widget);
        }
        let event = match event {
            Event::Key(key) => {
                if key.kind == KeyEventKind::Release {
                    return Ok(InputResult::Ignored);
                }
                let active = self.active(context, widget.bindings(context.pane))?;
                match self.keys.feed(&active.map, context, key, now) {
                    Dispatch::Action(action, _) if !enabled(screen, context, action) => {
                        return Ok(InputResult::Handled);
                    }
                    Dispatch::Action(
                        action @ (Action::FocusLeft
                        | Action::FocusDown
                        | Action::FocusUp
                        | Action::FocusRight),
                        _,
                    ) if self.navigation_keys == NavigationKeys::ShiftHjkl
                        && matches!(
                            key.code,
                            crossterm::event::KeyCode::Char('H' | 'J' | 'K' | 'L')
                        )
                        && matches!(context.mode, Mode::Normal | Mode::Pane) =>
                    {
                        if !widget.overlay_active() {
                            host.navigate(screen, action);
                        }
                        return Ok(InputResult::Handled);
                    }
                    Dispatch::Action(action, count) => Event::Action(action, count.unwrap_or(1)),
                    Dispatch::Text(key) => Event::Key(key),
                    Dispatch::Ignored => Event::Key(key),
                    Dispatch::Pending => return Ok(InputResult::Handled),
                }
            }
            Event::Action(action, _) if !enabled(screen, context, action) => {
                return Ok(InputResult::Handled);
            }
            event => event,
        };
        if self.navigation_keys != NavigationKeys::Hl && !widget.overlay_active() {
            if context.mode == Mode::Pane {
                if matches!(event, Event::Action(Action::Parent | Action::Escape, _)) {
                    return Ok(
                        if self.back_to_parent && enabled(screen, context, Action::Parent) {
                            InputResult::Action(Action::Parent, 1)
                        } else {
                            InputResult::Handled
                        },
                    );
                }
                if matches!(event, Event::Action(Action::Accept | Action::NormalMode, _)) {
                    host.focus_mut(screen).set_mode(Mode::Normal);
                    self.reset();
                    return Ok(InputResult::Handled);
                }
            } else if self.navigation_keys == NavigationKeys::EscapeEnter
                && context.mode == Mode::Normal
                && host.floating().is_none()
                && matches!(event, Event::Action(Action::Escape, _))
            {
                screen.set_mode(Mode::Pane);
                self.reset();
                return Ok(InputResult::Handled);
            }
        }
        if let Event::Action(Action::Yank, count) = event
            && matches!(context.mode, Mode::Normal | Mode::Visual)
        {
            if self.delegates_yank(context.pane) && !widget.overlay_active() {
                return Ok(InputResult::Action(Action::Yank, count));
            }
            self.clipboard
                .yank_regions(context.pane, || widget.copy_text(), widget.copy_regions());
            return Ok(InputResult::Handled);
        }
        let unhandled = match &event {
            Event::Action(Action::Escape, _)
                if self.navigation_keys == NavigationKeys::ShiftHjkl
                    && context.mode == Mode::Normal
                    && host.floating().is_none()
                    && !widget.overlay_active() =>
            {
                if self.back_to_parent && enabled(screen, context, Action::Parent) {
                    InputResult::Action(Action::Parent, 1)
                } else {
                    InputResult::Handled
                }
            }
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
        // A floating editor's host must be able to guard unsaved work before closing it.
        let outcome = if self.navigation_keys != NavigationKeys::Hl
            && host.floating().is_some()
            && context.mode == Mode::Normal
            && matches!(event, Event::Action(Action::Escape, _))
        {
            widget.event(event, now)
        } else {
            host.route_event(screen, widget, event, now)
        };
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
