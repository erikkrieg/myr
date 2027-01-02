use super::{ConfigRuntime, ConfigView, ResolvedScreen};
use crate::{
    actions::{ActionCatalog, Availability},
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
use std::{borrow::Cow, time::Instant};

#[cfg(test)]
mod tests;

/// The application widgets on one screen. Myr selects its own pickers, Help
/// and Commands separately. A widget may borrow the current visit's state.
pub trait PaneWidgets {
    /// Intent emitted by a content widget.
    type Message;

    /// Select the widget for this pane, mapping its messages to app intent.
    /// Use [`WidgetRef::retained`] for a stable widget or [`WidgetRef::view`]
    /// for a fresh view or a different widget per item.
    fn select(&mut self, id: PaneId) -> WidgetRef<'_, Self::Message>;

    /// Also configure this registered pane when it is absent from every grid
    /// and float on this screen. Return true for widgets this selector still
    /// owns, for example a draft form shared by several screens.
    fn configure_when_omitted(&self, _id: PaneId) -> bool {
        false
    }

    /// Add app-specific titles, controls or footers before selecting the widget
    /// for drawing. Myr has already applied the configured title, border and focus.
    fn decorate<'a>(&mut self, _render: PaneRender, pane: Pane<'a>) -> Pane<'a> {
        pane
    }

    /// Decide which actions the content pane offers and which it can run.
    /// Myr asks again on input, including after restoring a command's origin.
    /// Capture only the values needed for this decision so the widget can
    /// still borrow the model during dispatch. Framework panes keep their
    /// own editing and navigation keys while showing the origin's actions.
    fn action_availability(&self) -> impl Fn(Context, Action) -> Availability + 'static {
        |_, _| Availability::Available
    }

    /// Replace a description in Help and Commands. Keep the binding and aliases.
    fn action_label(&self, _context: Context, _action: Action) -> Option<Cow<'static, str>> {
        None
    }
}

impl<W: PaneWidgets + ?Sized> PaneWidgets for &mut W {
    type Message = W::Message;

    fn select(&mut self, id: PaneId) -> WidgetRef<'_, Self::Message> {
        (**self).select(id)
    }

    fn configure_when_omitted(&self, id: PaneId) -> bool {
        (**self).configure_when_omitted(id)
    }

    fn decorate<'a>(&mut self, render: PaneRender, pane: Pane<'a>) -> Pane<'a> {
        (**self).decorate(render, pane)
    }

    fn action_availability(&self) -> impl Fn(Context, Action) -> Availability + 'static {
        (**self).action_availability()
    }

    fn action_label(&self, context: Context, action: Action) -> Option<Cow<'static, str>> {
        (**self).action_label(context, action)
    }
}

impl UtilityPanes {
    fn availability(
        &self,
        screen: &ResolvedScreen,
        focus: &Focus,
        action: Action,
        rule: Availability,
    ) -> Availability {
        let available = |id| screen.layout().focus_target(focus, id).is_some();
        if self.destination(action).is_some_and(|id| !available(id)) {
            return Availability::Unavailable;
        }
        match rule {
            Availability::RequiresPane(id) if available(id) => Availability::Available,
            Availability::RequiresPane(_) => Availability::Unavailable,
            other => other,
        }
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

impl<'a, W> PaneControls<'a, W> {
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
        let mut panes =
            self.host
                .prepare_anchored(self.screen, self.terminal, area, self.focus, anchor);
        if self.host.floating() == Some(crate::theme::THEMES)
            && let Some(size) = self.runtime.session().session_picker_size()
        {
            panes.fit_float(self.host.focus_mut(self.focus), size);
        }
        panes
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

    /// Current pane, including any floating pane.
    pub fn active(&self) -> PaneId {
        self.host.focus(self.focus).context().pane
    }

    /// Whether a pane belongs to this screen, accepts focus and is currently enabled.
    pub fn available(&self, id: PaneId) -> bool {
        self.screen.layout().focus_target(self.focus, id).is_some()
    }

    pub(crate) fn destination(&self, action: Action) -> Option<PaneId> {
        self.utilities.destination(action)
    }

    pub(crate) fn open_target(&mut self, id: PaneId) -> bool {
        let layout = self.screen.layout();
        let opened = self.host.open(id, layout, self.terminal, self.focus);
        if opened {
            self.input.reset();
        }
        opened
    }

    pub(crate) fn session_action(&mut self, action: Action) -> Result<bool, String> {
        if let Some(id) = self.destination(action)
            && !self.available(id)
        {
            return Ok(false);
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
}

impl<W: PaneWidgets> PaneControls<'_, W> {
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
        let mut pane = presentation
            .pane(settings)
            .with_shortcut(self.actions.pane_shortcut(id));
        if presentation.theme.interface_style() == crate::theme::InterfaceStyle::Folio {
            pane.section = self
                .focus
                .areas()
                .position(|(pane, _)| pane == id)
                .map(|i| i + 1);
        }
        let pane = self.widgets.decorate(render, pane);
        let widget = self.screen.select_widget(id, &mut self.widgets)?;
        pane.with_widget(widget)
            .draw(frame, presentation.area, presentation.theme);
        Ok(())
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
        let (active, mut actions) = self.effective_actions(id)?;
        let theme = self.runtime.session().theme();
        if self.is_content(id) {
            self.utilities.refresh_content(
                self.host.focus(self.focus).context(),
                &mut actions,
                self.scopes,
                theme,
            )?;
        } else if self.utilities.owns(id)
            && let Some(origin) = self.utilities.content_origin()
        {
            // Rebuild from the original pane without moving focus or replacing the query.
            let mut source = if self.available(origin.pane) {
                let widget = self
                    .screen
                    .select_widget(origin.pane, &mut self.widgets)
                    .map_err(|e| e.to_string())?;
                let bindings = self.input.active_for(origin, &widget)?;
                drop(widget);
                self.catalog(&bindings)
            } else {
                ActionCatalog::default()
            };
            self.utilities
                .refresh_content(origin, &mut source, self.scopes, theme)?;
        } else {
            self.utilities.refresh(id, &actions, self.scopes, theme)?;
        }
        Ok((active, actions))
    }

    pub(crate) fn effective_actions(
        &mut self,
        id: PaneId,
    ) -> Result<(ActiveInput, ActionCatalog), String> {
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
        let actions = self.catalog(&active);
        Ok((active, actions))
    }

    fn catalog(&self, active: &ActiveInput) -> ActionCatalog {
        let session = self.runtime.session();
        let mut actions = session.actions(active.actions(self.actions));
        let availability = self.widgets.action_availability();
        actions.entries.retain_mut(|entry| {
            let app_action = self.app_action(active.context.pane, entry.action);
            let rule = if app_action {
                availability(active.context, entry.action)
            } else {
                Availability::Available
            };
            if self
                .utilities
                .availability(self.screen, self.focus, entry.action, rule)
                != Availability::Available
            {
                return false;
            }
            if app_action
                && let Some(label) = self.widgets.action_label(active.context, entry.action)
            {
                entry.label = label;
            }
            true
        });
        actions
    }

    /// Open a fixed, omitted or floating pane, remembering the source before
    /// opening a utility. Unavailable targets leave focus unchanged.
    pub fn open(&mut self, id: PaneId) -> Result<bool, String> {
        if !self.available(id) {
            return Ok(false);
        }
        if self.utilities.owns(id) {
            self.refresh()?;
        }
        Ok(self.open_target(id))
    }

    /// Handle standard pane actions and exact configuration commands. An
    /// unreachable destination returns false. Disabled application actions
    /// are consumed. The app owns quit, other commands, parent
    /// navigation and all domain decisions.
    pub fn action(&mut self, action: Action) -> Result<bool, String> {
        if self
            .destination(action)
            .is_some_and(|id| !self.available(id))
        {
            return Ok(false);
        }
        if !self.permits(action) {
            return Ok(true);
        }
        if let Some(id) = self.destination(action)
            && !super::ConfigSession::owns_pane(id)
        {
            return self.open(id);
        }
        self.session_action(action)
    }

    fn is_content(&self, id: PaneId) -> bool {
        !self.utilities.owns(id) && !super::ConfigSession::owns_pane(id)
    }

    fn app_action(&self, pane: PaneId, action: Action) -> bool {
        self.is_content(pane)
            || self
                .actions
                .entries
                .iter()
                .any(|entry| entry.action == action)
    }

    pub(crate) fn permits(&mut self, action: Action) -> bool {
        let rule = if self.app_action(self.active(), action) {
            let context = self.context();
            self.widgets.action_availability()(context, action)
        } else {
            Availability::Available
        };
        self.utilities
            .availability(self.screen, self.focus, action, rule)
            != Availability::Unavailable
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
            let availability = self.widgets.action_availability();
            input
                .try_event(
                    event,
                    now,
                    |id| {
                        self.screen
                            .select_widget(id, &mut self.widgets)
                            .map_err(|e| e.to_string())
                    },
                    |focus, context, action| {
                        self.utilities.availability(
                            self.screen,
                            focus,
                            action,
                            availability(context, action),
                        ) != Availability::Unavailable
                    },
                )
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
        if let InputResult::Action(action, _) = result
            && !self.is_content(self.active())
            && !self.permits(action)
        {
            return Ok(Routing::Done(PaneResult::Handled));
        }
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
            let Some(intent) = self
                .runtime
                .session_mut()
                .input(self.input, self.host, self.focus)
                .restore_utility(self.utilities, message, self.screen.layout(), self.terminal)
            else {
                return Ok(Routing::Done(PaneResult::Handled));
            };
            if self
                .utilities
                .inspector
                .as_mut()
                .is_some_and(|inspector| inspector.invoke(&intent))
            {
                return Ok(Routing::Done(PaneResult::Handled));
            }
            let action = match intent {
                UtilityIntent::Action(action) | UtilityIntent::Invocation(action, _) => action,
            };
            if !self.permits(action) {
                return Ok(Routing::Done(PaneResult::Handled));
            }
            let intent = self
                .runtime
                .session_mut()
                .input(self.input, self.host, self.focus)
                .invoke_utility(intent)?;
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
