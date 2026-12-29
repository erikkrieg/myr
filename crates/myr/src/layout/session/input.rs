use super::ConfigSession;
use crate::{
    Widget,
    focus::{Context, Focus, PaneId},
    interaction::{
        ActiveInput, InputDispatcher, InputResult, UtilityIntent, UtilityMessage, UtilityPanes,
    },
    layout::Layout,
    pane::PaneHost,
    widget::Event,
};
use ratatui::layout::Size;
use std::time::Instant;

/// Borrowed input composition for framework panes and application widgets.
///
/// Obtain this through [`ConfigSession::input`]. The selector is called only for
/// app-owned panes, with the actual focused pane ID. It may return a borrowed
/// widget or a [`WidgetRef`](crate::widget::WidgetRef) over app-owned state.
/// Framework panes never fall through to the selector, even for ignored input.
/// Opening/closing framework panes still uses [`super::ConfigView`] through
/// [`Application::configuration`](crate::terminal::Application::configuration).
pub struct ConfiguredInput<'a> {
    session: &'a mut ConfigSession,
    dispatcher: &'a mut InputDispatcher,
    panes: &'a mut PaneHost<()>,
    focus: &'a mut Focus,
}

impl ConfigSession {
    /// Compose framework input with the host dispatcher and a lazy app selector.
    pub fn input<'a>(
        &'a mut self,
        dispatcher: &'a mut InputDispatcher,
        panes: &'a mut PaneHost<()>,
        focus: &'a mut Focus,
    ) -> ConfiguredInput<'a> {
        ConfiguredInput {
            session: self,
            dispatcher,
            panes,
            focus,
        }
    }
}

impl ConfiguredInput<'_> {
    /// Complete help or commands, restore the origin, and clear pending keys.
    /// Framework commands and default pane yank are consumed here. App intent,
    /// including delegated yank, should be dispatched through the restored widget.
    /// Cancellation or a missing origin returns `None` without invoking anything.
    pub fn complete_utility(
        &mut self,
        utilities: &mut UtilityPanes,
        message: UtilityMessage,
        layout: &Layout,
        terminal: Size,
    ) -> Result<Option<UtilityIntent>, String> {
        let Some(intent) = self.restore_utility(utilities, message, layout, terminal) else {
            return Ok(None);
        };
        self.invoke_utility(intent)
    }

    pub(crate) fn restore_utility(
        &mut self,
        utilities: &mut UtilityPanes,
        message: UtilityMessage,
        layout: &Layout,
        terminal: Size,
    ) -> Option<UtilityIntent> {
        let completed = utilities.complete(message)?;
        let intent = completed.restore(self.panes, self.focus, layout, terminal);
        self.dispatcher.reset();
        intent
    }

    pub(crate) fn invoke_utility(
        &mut self,
        intent: UtilityIntent,
    ) -> Result<Option<UtilityIntent>, String> {
        let (action, argument) = match &intent {
            UtilityIntent::Action(action) => (*action, ""),
            UtilityIntent::Invocation(action, argument) => (*action, argument.as_str()),
        };
        if action == crate::keys::Action::Yank {
            let context = self.panes.focus(self.focus).context();
            if self.dispatcher.delegates_yank(context.pane) {
                return Ok(Some(UtilityIntent::Action(action)));
            }
            self.dispatcher.clipboard().request_current(context.pane);
            return Ok(None);
        }
        if self
            .session
            .invoke(action, argument)
            .map_err(|e| e.to_string())?
            || (matches!(intent, UtilityIntent::Action(_)) && self.session.action(action))
        {
            return Ok(None);
        }
        Ok(Some(intent))
    }

    /// Return the focused widget's mode and kind, preserving host Pane mode.
    pub fn context<W: Widget>(&mut self, select: impl FnOnce(PaneId) -> W) -> Context {
        self.context_if(|id| Some(select(id)))
    }

    pub(crate) fn context_if<W: Widget>(
        &mut self,
        select: impl FnOnce(PaneId) -> Option<W>,
    ) -> Context {
        let host = self.panes.focus(self.focus).context();
        if ConfigSession::owns_pane(host.pane) {
            self.session
                .prepare_input(self.dispatcher, self.panes, self.focus);
            self.session.context(self.panes.focus(self.focus).context())
        } else {
            let Some(widget) = select(host.pane) else {
                return host;
            };
            self.dispatcher.prepare(self.panes, self.focus, &widget);
            InputDispatcher::context_for(self.panes.focus(self.focus).context(), &widget)
        }
    }

    /// Discover the same widget and host bindings used by [`Self::event`].
    /// Binding validation errors propagate to the host without trying another widget.
    pub fn active<W: Widget>(
        &mut self,
        select: impl FnOnce(PaneId) -> W,
    ) -> Result<ActiveInput, String> {
        self.try_active(|id| Ok(select(id)))
    }

    pub(crate) fn try_active<W: Widget>(
        &mut self,
        select: impl FnOnce(PaneId) -> Result<W, String>,
    ) -> Result<ActiveInput, String> {
        self.session
            .prepare_input(self.dispatcher, self.panes, self.focus);
        let host = self.panes.focus(self.focus).context();
        if let Some(active) = self.session.active_input(self.dispatcher, host) {
            return active;
        }
        let widget = select(host.pane)?;
        self.dispatcher.prepare(self.panes, self.focus, &widget);
        self.dispatcher
            .active_for(self.panes.focus(self.focus).context(), &widget)
    }

    /// Check the focused app widget for an editor request. Config editing has its own session.
    pub fn take_editor_request<W: Widget>(
        &mut self,
        select: impl FnOnce(PaneId) -> W,
    ) -> Option<crate::editor::Request> {
        let pane = self.panes.focus(self.focus).context().pane;
        if ConfigSession::owns_pane(pane) {
            return None;
        }
        self.dispatcher.take_editor_request(pane, &mut select(pane))
    }
    /// Deliver the editor result once to the app pane that requested it, even if focus
    /// has moved. Return its outcome, or `None` without calling `select` if no request is pending.
    /// The dispatcher remembers a pane ID. For a reused ID, resolve it on the
    /// visit that opened the editor.
    pub fn editor_finished<W: Widget>(
        &mut self,
        result: std::io::Result<std::process::ExitStatus>,
        select: impl FnOnce(PaneId) -> W,
    ) -> Option<crate::widget::Outcome<W::Message>> {
        self.dispatcher.editor_finished(result, select)
    }
    /// Deliver cancellation to the captured app widget before replacing its state.
    /// The terminal runner also calls `Application::pointer_cancelled` on interruption.
    pub fn cancel_pointer<W: Widget>(
        &mut self,
        now: Instant,
        select: impl FnOnce(PaneId) -> W,
    ) -> Option<crate::widget::Outcome<W::Message>> {
        let (pane, button) = self.dispatcher.take_pointer_capture()?;
        Some(select(pane).event(Event::PointerCancelled(button), now))
    }

    /// Dispatch once to the focused framework pane or the selected app widget.
    ///
    /// App messages, unconsumed actions (including counts), errors and mouse focus
    /// requests are returned unchanged. The host decides their effects and whether
    /// to redispatch a mouse event after selecting the requested pane.
    pub fn event<W: Widget>(
        &mut self,
        event: Event,
        now: Instant,
        select: impl FnOnce(PaneId) -> W,
    ) -> Result<InputResult<W::Message>, String> {
        self.try_event(event, now, |id| Ok(select(id)), |_, _, _| true)
    }

    pub(crate) fn try_event<W: Widget>(
        &mut self,
        event: Event,
        now: Instant,
        select: impl FnOnce(PaneId) -> Result<W, String>,
        enabled: impl Fn(&Focus, Context, crate::keys::Action) -> bool,
    ) -> Result<InputResult<W::Message>, String> {
        let pane = self.panes.focus(self.focus).context().pane;
        if ConfigSession::owns_pane(pane) {
            return self
                .session
                .event(self.dispatcher, self.panes, self.focus, event, now)
                .expect("Framework pane belongs to ConfigSession")
                .map(|result| result.map_message(|never| match never {}));
        }
        self.dispatcher.event_if(
            self.panes,
            self.focus,
            &mut select(pane)?,
            event,
            now,
            enabled,
        )
    }
}
