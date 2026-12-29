//! Interactive content, independent of pane geometry and application models.
use crate::{
    event::{Event as TerminalEvent, KeyEvent, KeyEventKind, MouseButton, MouseEvent},
    focus::{Context, PaneId},
    keys::{Action, Binding, Dispatch},
    layout::{Error, ResolvedWidgetSettings},
    theme::Theme,
};
use ratatui::{Frame, layout::Rect};
use std::{convert::Infallible, time::Instant};

/// One input delivered to a widget, either directly or through the keymap.
#[derive(Clone, Debug)]
pub enum Event {
    /// An action paired with its repeat count.
    Action(Action, usize),
    /// A raw key event, including keystrokes for text entry.
    Key(KeyEvent),
    /// A mouse event with zero-based terminal column and row coordinates.
    Mouse(MouseEvent),
    /// The matching release will no longer be delivered. End local gesture state.
    PointerCancelled(MouseButton),
    /// The pasted text delivered as a single owned string.
    Paste(String),
}

impl Event {
    /// Convert key presses, repeats, mouse events and paste into widget input.
    /// Key releases, focus changes and resizes have no widget equivalent.
    pub fn from_terminal(event: TerminalEvent) -> Option<Self> {
        match event {
            TerminalEvent::Key(key) if key.kind != KeyEventKind::Release => Some(Self::Key(key)),
            TerminalEvent::Mouse(mouse) => Some(Self::Mouse(mouse)),
            TerminalEvent::Paste(text) => Some(Self::Paste(text)),
            _ => None,
        }
    }

    /// Converts an action or text key into a widget event, defaulting an absent count
    /// to `1`. Returns `None` for `Dispatch::Pending` and `Dispatch::Ignored`.
    pub fn from_dispatch(dispatch: Dispatch) -> Option<Self> {
        match dispatch {
            Dispatch::Action(action, count) => Some(Self::Action(action, count.unwrap_or(1))),
            Dispatch::Text(key) => Some(Self::Key(key)),
            Dispatch::Pending | Dispatch::Ignored => None,
        }
    }
}

/// A widget's decision about a single event, independent of redraw policy.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome<M> {
    /// Decline the event so pane navigation or the host can handle it.
    Ignored,
    /// Consume the event locally, even when there is no visible change.
    Handled,
    /// Consume the event and deliver one intent to the host.
    Message(M),
}

/// Drawing bounds and presentation state passed to `Widget::render` for one frame.
#[derive(Clone, Copy)]
pub struct View {
    /// Body available for drawing and hit testing, in terminal cells.
    pub area: Rect,
    /// Full pane bounds, including any border, controls, and footer.
    pub outer: Rect,
    /// Whether the widget has input focus and should show its active cursor.
    pub focused: bool,
    /// Whether the surrounding pane draws a border.
    pub bordered: bool,
    /// Styles to use for the widget's content in this frame.
    pub theme: Theme,
}

/// A widget owns presentation behavior. Messages request application work without performing I/O.
pub trait Widget {
    /// Decoded presentation settings. Use `()` for a widget without options.
    type Settings;
    /// Host input from this widget, such as a stable row ID.
    type Message;

    /// Draw within `view.area` and refresh hit targets for this frame. Keep
    /// expensive model projection and blocking work outside the draw loop.
    fn render(&mut self, frame: &mut Frame, view: View);
    /// Plain text for yank, including selected items when applicable.
    /// `None` uses the pane's rendered interior; `Some("")` copies nothing.
    fn copy_text(&self) -> Option<String> {
        None
    }
    /// Visible regions of copied text in terminal coordinates from the last render.
    /// `None` highlights text in the pane interior; an empty list highlights nothing.
    /// Widgets with selection or their own chrome should return only copied content.
    fn copy_regions(&self) -> Option<Vec<Rect>> {
        None
    }
    /// Handle one event. Only [`Outcome::Ignored`] permits fallback.
    fn event(&mut self, _event: Event, _now: Instant) -> Outcome<Self::Message> {
        Outcome::Ignored
    }
    /// A screen-level popup currently owns this widget's input. While active, mouse
    /// events bypass underlying pane hit testing and parent widget controls.
    fn overlay_active(&self) -> bool {
        false
    }
    /// Capture an accepted press of this button until release or cancellation.
    /// False by default; the app still owns gesture meaning and document changes.
    fn captures_pointer(&self, _button: MouseButton) -> bool {
        false
    }
    /// Override for widgets whose input mode is independent of the host's focus mode.
    fn context(&self, _pane: PaneId) -> Option<Context> {
        None
    }
    /// Return shortcuts for the current state. Input and help may both query
    /// these bindings, so discovery must leave the interaction unchanged.
    fn bindings(&self, _pane: PaneId) -> Vec<Binding> {
        Vec::new()
    }
    /// Commands available from the current widget state, including commands without shortcuts.
    fn commands(&self) -> Vec<crate::commands::Command> {
        Vec::new()
    }
    /// A retained widget may hand a private editor draft to the terminal runner.
    fn take_editor_request(&mut self) -> Option<crate::editor::Request> {
        None
    }
    /// Complete the originating widget's edit, even if another pane now has focus.
    fn editor_finished(
        &mut self,
        _result: std::io::Result<std::process::ExitStatus>,
    ) -> Outcome<Self::Message> {
        Outcome::Ignored
    }
    /// Settings are validated before application; applying them must preserve interaction state.
    fn configure(&mut self, settings: &Self::Settings);
    /// Check the registered settings type without changing widget state.
    /// Adapters forward this to their selected widget.
    fn validate_settings(&self, settings: &ResolvedWidgetSettings) -> Result<(), Error>
    where
        Self::Settings: 'static,
    {
        settings.require::<Self::Settings>().map(|_| ())
    }
    /// Forward validated settings through an adapter. Ordinary widgets
    /// implement [`Self::configure`]. Call [`ResolvedWidgetSettings::configure`]
    /// to validate untrusted settings before applying them.
    #[doc(hidden)]
    fn apply_validated(&mut self, settings: &ResolvedWidgetSettings)
    where
        Self::Settings: 'static,
    {
        self.configure(
            settings
                .get()
                .expect("a selector must keep its validated settings type"),
        );
    }
}

impl<W: Widget + ?Sized> Widget for &mut W {
    type Settings = W::Settings;
    type Message = W::Message;
    fn render(&mut self, frame: &mut Frame, view: View) {
        (**self).render(frame, view);
    }
    fn event(&mut self, event: Event, now: Instant) -> Outcome<Self::Message> {
        (**self).event(event, now)
    }
    fn copy_text(&self) -> Option<String> {
        (**self).copy_text()
    }
    fn copy_regions(&self) -> Option<Vec<Rect>> {
        (**self).copy_regions()
    }
    fn overlay_active(&self) -> bool {
        (**self).overlay_active()
    }
    fn captures_pointer(&self, button: MouseButton) -> bool {
        (**self).captures_pointer(button)
    }
    fn context(&self, pane: PaneId) -> Option<Context> {
        (**self).context(pane)
    }
    fn bindings(&self, pane: PaneId) -> Vec<Binding> {
        (**self).bindings(pane)
    }
    fn commands(&self) -> Vec<crate::commands::Command> {
        (**self).commands()
    }
    fn take_editor_request(&mut self) -> Option<crate::editor::Request> {
        (**self).take_editor_request()
    }
    fn editor_finished(
        &mut self,
        result: std::io::Result<std::process::ExitStatus>,
    ) -> Outcome<Self::Message> {
        (**self).editor_finished(result)
    }
    fn configure(&mut self, settings: &Self::Settings) {
        (**self).configure(settings);
    }
    fn validate_settings(&self, settings: &ResolvedWidgetSettings) -> Result<(), Error>
    where
        Self::Settings: 'static,
    {
        (**self).validate_settings(settings)
    }
    fn apply_validated(&mut self, settings: &ResolvedWidgetSettings)
    where
        Self::Settings: 'static,
    {
        (**self).apply_validated(settings)
    }
}

/// A short-lived, type-erased view over a widget and an application message mapping.
///
/// Pass retained widgets by mutable reference, or pass a temporary widget that borrows
/// app data. [`ResolvedWidgetSettings::configure`] forwards decoded settings to
/// that widget, retaining its settings type even through nested adapters.
/// Rendering, input context, bindings and configuration all use the same selection.
pub struct WidgetRef<'a, M> {
    inner: Box<dyn Widget<Settings = (), Message = M> + 'a>,
    #[cfg(feature = "layout-config")]
    configure_on_select: bool,
}
impl<'a, M: 'a> WidgetRef<'a, M> {
    /// Maps widget messages to `M`, including messages from `editor_finished`.
    /// Pass the widget by value to transfer ownership or use `&mut widget` to borrow it.
    /// `Handled` and `Ignored` pass through without calling `map`.
    pub fn new<W, F>(widget: W, map: F) -> Self
    where
        W: Widget + 'a,
        W::Settings: 'static,
        F: FnMut(W::Message) -> M + 'a,
    {
        Self {
            inner: Box::new(Mapped { widget, map }),
            #[cfg(feature = "layout-config")]
            configure_on_select: false,
        }
    }

    /// Forwards messages unchanged when the widget already emits `M`.
    pub fn direct<W>(widget: W) -> Self
    where
        W: Widget<Message = M> + 'a,
        W::Settings: 'static,
    {
        Self::new(widget, std::convert::identity)
    }

    /// Selects a widget whose message type is [`Infallible`].
    /// It can still handle input, such as scrolling or searching a text view.
    pub fn without_messages<W>(widget: W) -> Self
    where
        W: Widget<Message = Infallible> + 'a,
        W::Settings: 'static,
    {
        Self::new(widget, |never| match never {})
    }

    /// For a temporary view built by a pane selector, apply its resolved
    /// settings every time Myr selects it for drawing, input or discovery.
    /// Keep interaction state outside the temporary view. Retained widgets
    /// already receive settings at startup and on accepted changes.
    #[cfg(feature = "layout-config")]
    pub fn configure_on_select(mut self) -> Self {
        self.configure_on_select = true;
        self
    }

    /// Compatibility alias for [`Self::configure_on_select`].
    #[cfg(feature = "layout-config")]
    pub fn configure_on_draw(self) -> Self {
        self.configure_on_select()
    }

    #[cfg(feature = "layout-config")]
    pub(crate) fn prepare(&mut self, settings: &ResolvedWidgetSettings) -> Result<(), Error> {
        if self.configure_on_select {
            settings.configure(self)?;
        }
        Ok(())
    }
}
struct Mapped<W, F> {
    widget: W,
    map: F,
}
impl<W: Widget, F: FnMut(W::Message) -> M, M> Widget for Mapped<W, F>
where
    W::Settings: 'static,
{
    type Settings = ();
    type Message = M;
    fn render(&mut self, frame: &mut Frame, view: View) {
        self.widget.render(frame, view);
    }
    fn event(&mut self, event: Event, now: Instant) -> Outcome<M> {
        self.widget.event(event, now).map(&mut self.map)
    }
    fn copy_text(&self) -> Option<String> {
        self.widget.copy_text()
    }
    fn copy_regions(&self) -> Option<Vec<Rect>> {
        self.widget.copy_regions()
    }
    fn overlay_active(&self) -> bool {
        self.widget.overlay_active()
    }
    fn captures_pointer(&self, button: MouseButton) -> bool {
        self.widget.captures_pointer(button)
    }
    fn context(&self, pane: PaneId) -> Option<Context> {
        self.widget.context(pane)
    }
    fn bindings(&self, pane: PaneId) -> Vec<Binding> {
        self.widget.bindings(pane)
    }
    fn commands(&self) -> Vec<crate::commands::Command> {
        self.widget.commands()
    }
    fn take_editor_request(&mut self) -> Option<crate::editor::Request> {
        self.widget.take_editor_request()
    }
    fn editor_finished(
        &mut self,
        result: std::io::Result<std::process::ExitStatus>,
    ) -> Outcome<Self::Message> {
        self.widget.editor_finished(result).map(&mut self.map)
    }
    fn configure(&mut self, _: &()) {}
    fn validate_settings(&self, settings: &ResolvedWidgetSettings) -> Result<(), Error> {
        self.widget.validate_settings(settings)
    }
    fn apply_validated(&mut self, settings: &ResolvedWidgetSettings) {
        self.widget.apply_validated(settings)
    }
}
impl<M> Widget for WidgetRef<'_, M> {
    type Settings = ();
    type Message = M;
    fn render(&mut self, frame: &mut Frame, view: View) {
        self.inner.render(frame, view);
    }
    fn event(&mut self, event: Event, now: Instant) -> Outcome<M> {
        self.inner.event(event, now)
    }
    fn copy_text(&self) -> Option<String> {
        self.inner.copy_text()
    }
    fn copy_regions(&self) -> Option<Vec<Rect>> {
        self.inner.copy_regions()
    }
    fn overlay_active(&self) -> bool {
        self.inner.overlay_active()
    }
    fn captures_pointer(&self, button: MouseButton) -> bool {
        self.inner.captures_pointer(button)
    }
    fn context(&self, pane: PaneId) -> Option<Context> {
        self.inner.context(pane)
    }
    fn bindings(&self, pane: PaneId) -> Vec<Binding> {
        self.inner.bindings(pane)
    }
    fn commands(&self) -> Vec<crate::commands::Command> {
        self.inner.commands()
    }
    fn take_editor_request(&mut self) -> Option<crate::editor::Request> {
        self.inner.take_editor_request()
    }
    fn editor_finished(
        &mut self,
        result: std::io::Result<std::process::ExitStatus>,
    ) -> Outcome<Self::Message> {
        self.inner.editor_finished(result)
    }
    fn configure(&mut self, _: &()) {}
    fn validate_settings(&self, settings: &ResolvedWidgetSettings) -> Result<(), Error> {
        self.inner.validate_settings(settings)
    }
    fn apply_validated(&mut self, settings: &ResolvedWidgetSettings) {
        self.inner.apply_validated(settings)
    }
}

/// Adapt custom rendering without forcing the host to introduce a persistent view object.
pub struct Draw<F>(pub F);
impl<F: FnMut(&mut Frame, View)> Widget for Draw<F> {
    type Settings = ();
    type Message = Infallible;
    fn render(&mut self, frame: &mut Frame, view: View) {
        (self.0)(frame, view);
    }
    fn configure(&mut self, _: &()) {}
}

/// Converts `Up`, `Down`, `First`, `Last`, `HalfUp`, or `HalfDown` to row motion.
/// Only `Up` and `Down` use `count`. Half-page motions use half the `visible` row
/// count rounded down, with a minimum of one row. Other actions return `None`.
pub fn motion(action: Action, count: usize, visible: usize) -> Option<crate::selection::Motion> {
    use crate::selection::Motion;
    Some(match action {
        Action::Up => Motion::Up(count),
        Action::Down => Motion::Down(count),
        Action::First => Motion::First,
        Action::Last => Motion::Last,
        Action::HalfUp => Motion::Up((visible / 2).max(1)),
        Action::HalfDown => Motion::Down((visible / 2).max(1)),
        _ => return None,
    })
}
impl<M> Outcome<M> {
    /// Converts a message while preserving [`Self::Handled`] and [`Self::Ignored`].
    pub fn map<N>(self, map: impl FnOnce(M) -> N) -> Outcome<N> {
        match self {
            Self::Message(message) => Outcome::Message(map(message)),
            Self::Handled => Outcome::Handled,
            Self::Ignored => Outcome::Ignored,
        }
    }

    /// Consumes the outcome and returns its message, or `None` for both `Handled` and `Ignored`.
    pub fn message(self) -> Option<M> {
        if let Self::Message(message) = self {
            Some(message)
        } else {
            None
        }
    }
}
