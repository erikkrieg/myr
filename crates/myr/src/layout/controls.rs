use super::{ConfigRuntime, ConfigView, ResolvedScreen};
use crate::{
    actions::ActionCatalog,
    event::MouseEvent,
    focus::{Context, Focus, Mode, PaneId},
    interaction::{
        ActiveInput, InputDispatcher, InputResult, UtilityIntent, UtilityMessage, UtilityPanes,
    },
    keys::Action,
    pane::{Pane, PaneFrame, PaneHost, PaneRender},
    render::{Frame, Rect},
    widget::{Event, WidgetRef},
};
use ratatui::layout::Size;
use std::time::Instant;

#[cfg(test)]
mod tests;

/// The widgets a selector can configure together.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WidgetScope {
    /// The destination screen, including all responsive layouts and closed floats.
    #[default]
    Screen,
    /// All registered panes, including widgets retained outside the active screen.
    Catalog,
}

/// The application widgets on one screen. Myr selects its own pickers, Help
/// and Commands separately. A widget may borrow the current visit's state.
pub trait PaneWidgets {
    /// Intent emitted by a content widget.
    type Message;

    /// Select the widget for this pane, mapping its messages to app intent.
    /// For a view built here afresh, use [`WidgetRef::configure_on_select`] so
    /// discovery, input and drawing all see the same settings.
    fn select(&mut self, id: PaneId) -> WidgetRef<'_, Self::Message>;

    /// Choose which widgets receive settings at startup, reload and navigation.
    /// Return [`WidgetScope::Catalog`] if this selector owns shared widgets
    /// that must stay configured even while omitted from the layout.
    fn settings_scope(&self) -> WidgetScope {
        WidgetScope::Screen
    }

    /// Add app-specific titles, controls or footers before selecting the widget
    /// for drawing. Myr has already applied the configured title, border and focus.
    fn decorate<'a>(&mut self, _render: PaneRender, pane: Pane<'a>) -> Pane<'a> {
        pane
    }

    /// Customize discovery for the current state, for example when a list is empty.
    /// Check the action again when handling it since the state may have changed.
    fn filter_actions(&self, _context: Context, _actions: &mut ActionCatalog) {}
}

impl<W: PaneWidgets + ?Sized> PaneWidgets for &mut W {
    type Message = W::Message;

    fn select(&mut self, id: PaneId) -> WidgetRef<'_, Self::Message> {
        (**self).select(id)
    }

    fn settings_scope(&self) -> WidgetScope {
        (**self).settings_scope()
    }

    fn decorate<'a>(&mut self, render: PaneRender, pane: Pane<'a>) -> Pane<'a> {
        (**self).decorate(render, pane)
    }

    fn filter_actions(&self, context: Context, actions: &mut ActionCatalog) {
        (**self).filter_actions(context, actions);
    }
}

impl ResolvedScreen {
    pub(crate) fn select_widget<'w, W: PaneWidgets>(
        &self,
        id: PaneId,
        widgets: &'w mut W,
    ) -> Result<WidgetRef<'w, W::Message>, super::Error> {
        let settings = self.widget_settings(id)?;
        let mut widget = widgets.select(id);
        widget
            .prepare(settings)
            .map_err(|error| self.widget_error(id, error))?;
        Ok(widget)
    }
}

/// What remains for the application after [`PaneControls::event`].
#[derive(Debug, PartialEq, Eq)]
pub enum PaneResult<M> {
    /// Nothing changed.
    Ignored,
    /// Redraw, including when only focus changed.
    Handled,
    /// A typed message from the focused widget.
    Message(M),
    /// An action left for the app, with its repeat count.
    Action(Action, usize),
    /// A command with arguments, after returning to its origin.
    Invocation(Action, String),
}

enum Message<M> {
    Widget(M),
    Utility(UtilityMessage),
}

/// Short-lived input routing for a configured screen with Help and Commands.
///
/// Borrow these fields together in one app method. Use [`Self::configuration`]
/// for the terminal runner, [`Self::refresh`] before drawing, and [`Self::event`]
/// for widget input. Pass unclaimed application actions to [`Self::action`]
/// after handling any local cancellation or unsaved changes.
///
/// Set [`Focus::set_available`] on the screen for panes that depend on app state.
/// For custom focus transitions or palettes with route completion, use
/// [`super::ConfiguredInput`] directly.
pub struct PaneControls<'a, W> {
    /// Configuration, including framework pickers and the settings editor.
    pub runtime: &'a mut ConfigRuntime,
    /// Resolved screen for the current visit.
    pub screen: &'a ResolvedScreen,
    /// Screen and floating pane placement.
    pub host: &'a mut PaneHost,
    /// Focus on the underlying screen.
    pub focus: &'a mut Focus,
    /// Full terminal size in cells.
    pub terminal: Size,
    /// Retained dispatcher for this screen.
    pub input: &'a mut InputDispatcher,
    /// Command metadata for the current screen.
    pub actions: &'a ActionCatalog,
    /// Pane, screen and application scope labels in Help.
    pub scopes: [&'a str; 3],
    /// The retained Help and Commands panes.
    pub utilities: &'a mut UtilityPanes,
    /// Content widgets, typically a mutable reference or a borrowed view of a visit.
    pub widgets: W,
}

impl<'a, W: PaneWidgets> PaneControls<'a, W> {
    /// Use this same set of borrows for [`crate::terminal::Application::configuration`].
    pub fn configuration(self) -> ConfigView<'a> {
        ConfigView {
            session: self.runtime.session_mut(),
            screen: self.screen,
            host: self.host,
            focus: self.focus,
            input: self.input,
            terminal: self.terminal,
        }
    }

    /// Lay out this screen in the space left by the app header and footer.
    /// The result has no borrow on the controls. Check [`PaneFrame::error`]
    /// before drawing. The active float can still fit above a resize message.
    pub fn prepare(&mut self, area: Rect) -> PaneFrame {
        self.prepare_anchored(area, None)
    }

    /// As [`Self::prepare`], with an optional fixed pane as the float's bounds.
    pub fn prepare_anchored(&mut self, area: Rect, anchor: Option<PaneId>) -> PaneFrame {
        self.host
            .prepare_anchored(self.screen, self.terminal, area, self.focus, anchor)
    }

    pub(crate) fn draw_builtin(
        &mut self,
        frame: &mut Frame,
        render: PaneRender,
    ) -> Option<Result<(), super::Error>> {
        let Some(settings) = self.screen.pane(render.id) else {
            return Some(Ok(()));
        };
        render.draw_builtin(
            frame,
            settings,
            self.runtime.session_mut(),
            Some(self.utilities),
        )
    }

    pub(crate) fn draw_widgets(
        &mut self,
        frame: &mut Frame,
        panes: PaneFrame,
    ) -> (Context, Option<super::Error>) {
        let context = self.context();
        let mut error = None;
        panes.draw(
            frame,
            self.runtime.session().theme(),
            context.mode != Mode::Pane,
            |frame, render| {
                let result = self
                    .draw_builtin(frame, render)
                    .unwrap_or_else(|| self.draw_widget(frame, render));
                if let Err(failure) = result {
                    error.get_or_insert(failure);
                }
            },
        );
        (context, error)
    }

    /// Draw one application pane with its configured presentation and selected
    /// widget. Use this inside a custom drawing callback for ordinary panes.
    pub fn draw_widget(
        &mut self,
        frame: &mut Frame,
        render: PaneRender,
    ) -> Result<(), super::Error> {
        let PaneRender { id, presentation } = render;
        let Some(settings) = self.screen.pane(id) else {
            return Ok(());
        };
        let pane = presentation
            .pane(settings)
            .with_shortcut(self.actions.pane_shortcut(id));
        let pane = self.widgets.decorate(render, pane);
        let widget = self.screen.select_widget(id, &mut self.widgets)?;
        pane.with_widget(widget)
            .draw(frame, presentation.area, presentation.theme);
        Ok(())
    }

    /// Current pane, including any floating pane.
    pub fn active(&self) -> PaneId {
        self.host.focus(self.focus).context().pane
    }

    fn available(&self, id: PaneId) -> bool {
        self.focus.is_available(id) && self.screen.layout().is_focusable(id)
    }

    /// The mode and kind of the active widget, including utility and framework panes.
    pub fn context(&mut self) -> Context {
        let id = self.active();
        let mut input = self
            .runtime
            .session_mut()
            .input(self.input, self.host, self.focus);
        if let Some(widget) = self.utilities.widget(id) {
            input.context(|_| widget)
        } else {
            // Drawing and binding discovery report a mismatch. Until then,
            // preserve the host mode instead of consulting an unconfigured view.
            input.context_if(|id| self.screen.select_widget(id, &mut self.widgets).ok())
        }
    }

    /// Compute effective shortcuts and commands, and refresh both utilities from
    /// their source. Switching between utilities preserves the original context.
    pub fn refresh(&mut self) -> Result<ActionCatalog, String> {
        self.refresh_with_input().map(|(_, actions)| actions)
    }

    /// Also return the effective bindings used to build the catalog, for example
    /// for a status line that displays the current widget's shortcuts.
    pub fn refresh_with_input(&mut self) -> Result<(ActiveInput, ActionCatalog), String> {
        let id = self.active();
        let mut input = self
            .runtime
            .session_mut()
            .input(self.input, self.host, self.focus);
        let active = if let Some(widget) = self.utilities.widget(id) {
            input.active(|_| widget)?
        } else {
            input.try_active(|id| {
                self.screen
                    .select_widget(id, &mut self.widgets)
                    .map_err(|e| e.to_string())
            })?
        };
        let mut actions = active.actions(self.actions);
        self.widgets.filter_actions(active.context, &mut actions);
        let session = self.runtime.session();
        let mut actions = session.actions(actions);
        actions.entries.retain(|entry| {
            self.destination(entry.action)
                .is_none_or(|id| self.available(id))
        });
        self.utilities
            .refresh(id, &actions, self.scopes, session.theme())?;
        Ok((active, actions))
    }

    /// Open a fixed, omitted or floating pane, remembering the source before
    /// opening a utility. Unavailable targets leave focus unchanged.
    pub fn open(&mut self, id: PaneId) -> Result<bool, String> {
        let layout = self.screen.layout();
        if !self.available(id) {
            return Ok(false);
        }
        if self.utilities.owns(id) {
            self.refresh()?;
        }
        let opened = self.host.open(id, layout, self.terminal, self.focus);
        if opened {
            self.input.reset();
        }
        Ok(opened)
    }

    pub(crate) fn destination(&self, action: Action) -> Option<PaneId> {
        match action {
            Action::FocusPane(id) => Some(id),
            _ => self.utilities.destination(action),
        }
    }

    /// Handle standard pane actions and exact configuration commands. Returns
    /// false for other actions, including application commands named `edit…`.
    /// The app owns quit, parent navigation and all domain decisions.
    pub fn action(&mut self, action: Action) -> Result<bool, String> {
        if let Some(id) = self.destination(action) {
            if !super::ConfigSession::owns_pane(id) {
                return self.open(id);
            }
            if !self.available(id) {
                return Ok(false);
            }
        }
        if self.runtime.session_mut().action(action) || self.host.navigate(self.focus, action) {
            return Ok(true);
        }
        if let Action::Custom(name) = action {
            let pane = self.active();
            return self
                .runtime
                .edit_command(name, self.screen.name(), pane.0)
                .map_err(|error| error.to_string());
        }
        Ok(false)
    }

    fn dispatch(
        &mut self,
        event: Event,
        now: Instant,
    ) -> Result<InputResult<Message<W::Message>>, String> {
        let id = self.active();
        if !self.focus.is_available(id) {
            return Ok(InputResult::Ignored);
        }
        let mut input = self
            .runtime
            .session_mut()
            .input(self.input, self.host, self.focus);
        if let Some(widget) = self.utilities.widget(id) {
            input
                .event(event, now, |_| widget)
                .map(|result| result.map_message(Message::Utility))
        } else {
            input
                .try_event(event, now, |id| {
                    self.screen
                        .select_widget(id, &mut self.widgets)
                        .map_err(|e| e.to_string())
                })
                .map(|result| result.map_message(Message::Widget))
        }
    }

    /// Route focus, Help and Commands after the widget has first refusal.
    /// A press reaches its accepted target once. A utility restores its origin
    /// before dispatching an action. Missing origins and cancellation consume the
    /// event without invoking it. Arguments remain intact for the application.
    pub fn event(&mut self, event: Event, now: Instant) -> Result<PaneResult<W::Message>, String> {
        let result = route_event(self, event, now, Self::route, |controls, id| {
            Ok(controls.open(id)? && controls.active() == id)
        })?;
        if let PaneResult::Action(action, _) = result
            && self.destination(action).is_some()
        {
            self.action(action)?;
            return Ok(PaneResult::Handled);
        }
        Ok(result)
    }

    pub(crate) fn route(
        &mut self,
        event: Event,
        now: Instant,
    ) -> Result<Routing<W::Message>, String> {
        let mut result = self.dispatch(event, now)?;
        let mut changed = false;
        if let InputResult::Focus(id, mouse) = result {
            // A resize can invalidate the previous frame's hit areas. Only
            // explicit focus requests may open an omitted pane as a float.
            let visible = self
                .screen
                .layout()
                .select(self.terminal)
                .panes()
                .any(|p| p.id == id);
            if visible && self.available(id) {
                return Ok(Routing::Press(id, mouse));
            }
            return Ok(Routing::Done(PaneResult::Handled));
        }
        if let InputResult::Message(Message::Utility(message)) = result {
            let intent = self
                .runtime
                .session_mut()
                .input(self.input, self.host, self.focus)
                .complete_utility(self.utilities, message, self.screen.layout(), self.terminal)?;
            match intent {
                None => return Ok(Routing::Done(PaneResult::Handled)),
                Some(UtilityIntent::Invocation(action, argument)) => {
                    return Ok(Routing::Done(PaneResult::Invocation(action, argument)));
                }
                Some(UtilityIntent::Action(action)) => {
                    if self.utilities.owns(self.active()) {
                        return Ok(Routing::Done(PaneResult::Action(action, 1)));
                    }
                    changed = true;
                    result = self.dispatch(Event::Action(action, 1), now)?;
                }
            }
        }
        Ok(Routing::Done(match result {
            InputResult::Ignored if !changed => PaneResult::Ignored,
            InputResult::Action(action, count) => PaneResult::Action(action, count),
            InputResult::Message(Message::Widget(message)) => PaneResult::Message(message),
            _ => PaneResult::Handled,
        }))
    }
}

pub(crate) enum Routing<M> {
    Press(PaneId, MouseEvent),
    Done(PaneResult<M>),
}

// Release the widget borrow before asking the host to focus a pane. It may
// replace the entire screen. Never forward a press more than once.
pub(crate) fn route_event<T, M>(
    source: &mut T,
    event: Event,
    now: Instant,
    mut dispatch: impl FnMut(&mut T, Event, Instant) -> Result<Routing<M>, String>,
    open: impl FnOnce(&mut T, PaneId) -> Result<bool, String>,
) -> Result<PaneResult<M>, String> {
    match dispatch(source, event, now)? {
        Routing::Done(result) => Ok(result),
        Routing::Press(id, mouse) => {
            if open(source, id)?
                && let Routing::Done(result) = dispatch(source, Event::Mouse(mouse), now)?
                && !matches!(result, PaneResult::Ignored)
            {
                return Ok(result);
            }
            Ok(PaneResult::Handled)
        }
    }
}
