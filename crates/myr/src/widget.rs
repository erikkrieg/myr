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

#[cfg(feature = "layout-config")]
mod defaults;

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

/// A widget that can supply its own registration for a configured pane.
#[cfg(feature = "layout-config")]
pub trait PaneWidget: Widget {
    /// Describe the pane's kind, minimum size and settings contract for this widget.
    fn pane_spec(&self, id: PaneId) -> crate::layout::PaneSpec;

    /// Opt into host services when registering a retained widget.
    /// Most widgets need no preparation.
    fn prepare_pane(&mut self) {}
}

// Keep the derive and the built-in adapters on the same set of hooks.
// The target is a place, so each hook can borrow it with the right mutability.
#[doc(hidden)]
#[macro_export]
macro_rules! __myr_forward_widget {
    ($this:ident => $widget:expr $(, map = $map:expr)?) => {
        fn render(&mut $this, frame: &mut $crate::render::Frame, view: $crate::widget::View) {
            $crate::Widget::render(&mut $widget, frame, view);
        }

        fn copy_text(&$this) -> ::core::option::Option<::std::string::String> {
            $crate::Widget::copy_text(&$widget)
        }

        fn copy_regions(&$this) -> ::core::option::Option<::std::vec::Vec<$crate::render::Rect>> {
            $crate::Widget::copy_regions(&$widget)
        }

        fn event(
            &mut $this,
            event: $crate::widget::Event,
            now: ::std::time::Instant,
        ) -> $crate::widget::Outcome<Self::Message> {
            $crate::Widget::event(&mut $widget, event, now)$(.map(&mut $map))?
        }

        fn overlay_active(&$this) -> ::core::primitive::bool {
            $crate::Widget::overlay_active(&$widget)
        }

        fn captures_pointer(&$this, button: $crate::event::MouseButton) -> ::core::primitive::bool {
            $crate::Widget::captures_pointer(&$widget, button)
        }

        fn context(
            &$this,
            pane: $crate::focus::PaneId,
        ) -> ::core::option::Option<$crate::focus::Context> {
            $crate::Widget::context(&$widget, pane)
        }

        fn bindings(&$this, pane: $crate::focus::PaneId) -> ::std::vec::Vec<$crate::keys::Binding> {
            $crate::Widget::bindings(&$widget, pane)
        }

        fn commands(&$this) -> ::std::vec::Vec<$crate::commands::Command> {
            $crate::Widget::commands(&$widget)
        }

        fn take_editor_request(&mut $this) -> ::core::option::Option<$crate::editor::Request> {
            $crate::Widget::take_editor_request(&mut $widget)
        }

        fn editor_finished(
            &mut $this,
            result: ::std::io::Result<::std::process::ExitStatus>,
        ) -> $crate::widget::Outcome<Self::Message> {
            $crate::Widget::editor_finished(&mut $widget, result)$(.map(&mut $map))?
        }

        fn validate_settings(
            &$this,
            settings: &$crate::layout::ResolvedWidgetSettings,
        ) -> ::core::result::Result<(), $crate::layout::Error>
        where
            Self::Settings: 'static,
        {
            $crate::Widget::validate_settings(&$widget, settings)
        }

        fn apply_validated(&mut $this, settings: &$crate::layout::ResolvedWidgetSettings)
        where
            Self::Settings: 'static,
        {
            $crate::Widget::apply_validated(&mut $widget, settings)
        }
    };
}

impl<W: Widget + ?Sized> Widget for &mut W {
    type Settings = W::Settings;
    type Message = W::Message;

    __myr_forward_widget!(self => **self);

    fn configure(&mut self, settings: &Self::Settings) {
        (**self).configure(settings);
    }
}

/// A widget selected for one pane, with its messages mapped to the app's type.
///
/// Use [`retained`](Self::retained) for a stable widget and [`view`](Self::view)
/// when constructing a view or switching the widget behind a pane. Both
/// forward typed settings, including through nested adapters. Only
/// [`Outcome::Message`] calls the mapper, including after an editor finishes.
///
/// Pass an enum constructor to wrap a message, [`std::convert::identity`]
/// to keep it, or [`no_message`] for widgets that emit [`Infallible`].
pub struct WidgetRef<'a, M> {
    inner: Box<dyn Widget<Settings = (), Message = M> + 'a>,
    #[cfg(feature = "layout-config")]
    is_view: bool,
}

impl<'a, M: 'a> WidgetRef<'a, M> {
    /// Borrow the same widget each time the pane is selected. The configured
    /// screen applies settings when binding the widget and on accepted changes.
    ///
    /// A new value cannot be passed as a retained widget.
    ///
    /// ```compile_fail,E0308
    /// use myr::{render::Frame, widget::{Draw, View, WidgetRef}};
    /// let fresh = Draw(|_: &mut Frame, _: View| {});
    /// let _ = WidgetRef::retained(fresh, std::convert::identity);
    /// ```
    pub fn retained<W, F>(widget: &'a mut W, map: F) -> Self
    where
        W: Widget + ?Sized,
        W::Settings: 'static,
        F: FnMut(W::Message) -> M + 'a,
    {
        Self {
            inner: Box::new(Mapped { widget, map }),
            #[cfg(feature = "layout-config")]
            is_view: false,
        }
    }

    /// Select a fresh view or a different widget for the current item.
    /// The configured screen applies settings on every selection, including
    /// discovery, input and drawing. Keep lasting state in the app or visit.
    pub fn view<W, F>(widget: W, map: F) -> Self
    where
        W: Widget + 'a,
        W::Settings: 'static,
        F: FnMut(W::Message) -> M + 'a,
    {
        Self {
            inner: Box::new(Mapped { widget, map }),
            #[cfg(feature = "layout-config")]
            is_view: true,
        }
    }

    #[cfg(feature = "layout-config")]
    pub(crate) fn prepare(&mut self, settings: &ResolvedWidgetSettings) -> Result<(), Error> {
        if self.is_view {
            settings.configure(self)?;
        }
        Ok(())
    }
}

/// Map a widget with no messages into any app. Such widgets can still
/// handle input locally, for example scrolling or searching a text view.
pub fn no_message<M>(never: Infallible) -> M {
    match never {}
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

    __myr_forward_widget!(self => self.widget, map = self.map);

    fn configure(&mut self, _: &()) {}
}

impl<M> Widget for WidgetRef<'_, M> {
    type Settings = ();
    type Message = M;

    __myr_forward_widget!(self => *self.inner);

    fn configure(&mut self, _: &()) {}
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
