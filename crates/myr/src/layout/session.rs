mod input;
pub use input::ConfiguredInput;

use super::{ApplicationDefinition, ConfigFiles, Configuration, FloatingOverlay};
use crate::{
    actions::ActionCatalog,
    choice::ChoiceResult,
    clipboard::frame::CopyRequest,
    event::{Event, WidgetEvent},
    keys::Action,
    theme::{
        Background, InterfaceStyle, Theme, ThemePicker, ThemePickerResult, ThemeSelection,
        theme_action,
    },
};
use crate::{
    focus::{Focus, PaneId},
    interaction::{ActiveInput, InputDispatcher, InputResult},
    pane::{PANE_CHOOSER, PaneChooser, PaneHost, Presentation},
    theme::THEMES,
};
use ratatui::{Frame, layout::Size};

/// Borrows the ordinary screen host so framework panes share its layout and focus.
pub struct ConfigView<'a> {
    /// The session that manages the theme preview, pane chooser, and pending settings.
    pub session: &'a mut ConfigSession,
    /// The active screen's layout, pane settings, and parent navigation policy.
    pub screen: &'a super::ResolvedScreen,
    /// The screen's pane host, which opens the pickers and restores the previous pane.
    pub host: &'a mut PaneHost<()>,
    /// The screen's underlying focus to restore when a floating pane closes.
    pub focus: &'a mut Focus,
    /// Full terminal size in columns and rows, including any headers and footers.
    pub terminal: Size,
    /// The same dispatcher the host uses for widget input, navigation, and clipboard requests.
    pub input: &'a mut InputDispatcher,
}
impl ConfigView<'_> {
    pub(crate) fn sync(&mut self) {
        self.input.configure_navigation(
            self.session.configuration.app().navigation_keys.value,
            self.screen.back_to_parent().value,
            self.focus,
        );
        if let Some(transition) = self.session.transition.take() {
            self.transition(transition);
        }
        let current = self.host.focus(self.focus).context().pane;
        if current == PANE_CHOOSER && self.session.chooser_origin.is_none() {
            self.session.chooser_origin = self.session.last_pane.filter(|id| *id != PANE_CHOOSER);
        }
        self.session.last_pane = Some(current);
        if current == PANE_CHOOSER
            || self
                .screen
                .layout()
                .select(self.terminal)
                .panes()
                .any(|pane| pane.id == PANE_CHOOSER)
        {
            self.session
                .chooser
                .update_available(self.screen, self.terminal, |id| self.focus.is_available(id));
        }
        let focused = current == THEMES;
        if focused && !self.session.was_focused && !self.session.active() {
            if self.session.picker.is_none() {
                self.session.begin();
            } else {
                self.session.previewing = true;
                if let Some(selection) = self.session.picker.as_mut().unwrap().selection() {
                    self.session.selection = selection;
                }
            }
        } else if !focused && self.session.active() {
            self.session.selection = self.session.picker.as_ref().unwrap().original();
            if self.session.session_picker_active() {
                self.session.picker = None;
            }
            self.session.previewing = false;
        }
        if !focused && self.session.picker.is_none() {
            self.session.theme_origin = Some(current);
        }
        self.session.was_focused = focused;
    }
    fn transition(&mut self, transition: PickerTransition) {
        let layout = self.screen.layout();
        match transition {
            PickerTransition::OpenChooser => {
                let origin = self.host.focus(self.focus).context().pane;
                if self
                    .host
                    .open(PANE_CHOOSER, layout, self.terminal, self.focus)
                    && origin != PANE_CHOOSER
                {
                    self.session.chooser_origin = Some(origin);
                }
            }
            PickerTransition::CloseChooser { target, origin } => {
                self.input.reset();
                if target.is_some_and(|id| {
                    self.host
                        .open_from(id, layout, self.terminal, self.focus, origin)
                }) || origin.is_some_and(|id| {
                    self.host
                        .open_from(id, layout, self.terminal, self.focus, None)
                }) {
                    return;
                }
                self.host.close(self.focus);
                if self.host.focus(self.focus).context().pane == PANE_CHOOSER {
                    for pane in layout.select(self.terminal).panes() {
                        if pane.id != PANE_CHOOSER && self.focus.focus_visible(pane.id) {
                            break;
                        }
                    }
                }
            }
            PickerTransition::OpenThemes => {
                self.session.theme_origin = Some(self.host.focus(self.focus).context().pane);
                self.host.open(THEMES, layout, self.terminal, self.focus);
            }
            PickerTransition::CloseThemes { origin } => {
                self.host.close(self.focus);
                if let Some(id) = origin {
                    self.host
                        .open_from(id, layout, self.terminal, self.focus, None);
                }
                self.session.picker = None;
            }
        }
    }

    pub(crate) fn take_invalid_pointer(&mut self) -> Option<(PaneId, crate::event::MouseButton)> {
        let (pane, _) = self.input.captured_pointer()?;
        let layout = self.screen.layout();
        if self.input.pointer_is_valid(self.host, self.focus)
            && layout.is_focusable(pane)
            && (self.host.floating() == Some(pane)
                || layout.select(self.terminal).panes().any(|p| p.id == pane))
        {
            return None;
        }
        self.input.take_pointer_capture()
    }

    pub(crate) fn highlight_deadline(&mut self) -> Option<Instant> {
        self.input.clipboard().highlight.deadline()
    }
    pub(crate) fn copy_request(&mut self) -> Option<CopyRequest> {
        let focus = self.host.focus(self.focus);
        let context = focus.context();
        let scope = self
            .input
            .clipboard()
            .take_request(self.screen.name(), context.pane)?;
        let area = focus
            .areas()
            .find_map(|(id, area)| (id == context.pane).then_some(area));
        Some(CopyRequest::new(
            scope,
            self.input.activation(),
            context,
            area,
        ))
    }
    pub(crate) fn finish_frame(
        &mut self,
        frame: &mut Frame,
        overlay: Option<ratatui::layout::Rect>,
        copied: Option<CopyRequest>,
    ) {
        let focus = self.host.focus(self.focus);
        let regions: Vec<_> = focus
            .areas()
            .filter_map(|(id, outer)| {
                let settings = self.screen.pane(id)?;
                let area = if settings.border.value {
                    outer.inner(ratatui::layout::Margin {
                        horizontal: 2,
                        vertical: 1,
                    })
                } else {
                    outer
                };
                (!area.is_empty()).then_some((id, area))
            })
            .collect();
        let focused = focus.context().pane;
        let region = regions
            .iter()
            .copied()
            .find(|(id, _)| *id == focused)
            .map(|(id, area)| (id, area.intersection(frame.area())));
        self.session.resizing = false;
        let activation = self.input.activation();
        let clipboard = self.input.clipboard();
        clipboard.capture(self.screen.name(), regions, frame.buffer_mut());
        if let Some(copied) = copied
            && copied.activation == activation
            && copied.scope == self.screen.name()
            && copied.context == focus.context()
            && copied.allowed
        {
            if region.is_some() || copied.text.is_some() {
                clipboard.yank_regions(focused, || copied.text, copied.regions);
            } else if self.host.floating() == Some(focused)
                && self.screen.layout().is_focusable(focused)
            {
                clipboard.wait_for_area(copied.scope, focused);
            }
        }
        let yanked = clipboard.take_yanked();
        let now = Instant::now();
        if let Some((pane, regions)) = yanked
            && let Some(region) = region.filter(|(id, _)| *id == pane)
        {
            clipboard
                .highlight
                .start(self.screen.name(), region, regions, frame.buffer_mut(), now);
        }
        let theme = self.session.theme();
        if let Some(outer) = overlay.or_else(|| {
            let id = self.host.floating()?;
            focus
                .areas()
                .find(|(pane, _)| *pane == id)
                .map(|(_, area)| area)
        }) {
            let config = &self.session.configuration;
            let effect = self
                .host
                .floating()
                .and_then(|id| config.screen(self.screen.name())?.pane(id))
                .map(|pane| pane.floating.overlay.value)
                .unwrap_or_else(|| {
                    let app = config.app();
                    FloatingOverlay::new(app.floating_overlay.value, app.floating_tint)
                });
            theme.floating_overlay(frame.buffer_mut(), outer, effect);
        }
        clipboard
            .highlight
            .render(frame.buffer_mut(), self.screen.name(), region, theme, now);
    }
    pub(crate) fn event(&mut self, event: &Event) -> Option<InputResult<std::convert::Infallible>> {
        self.sync();
        match event {
            Event::Resize(..) => self.session.resizing = true,
            // Overlays and custom handlers may use their own last-frame hit regions.
            Event::Mouse(_) if self.session.resizing => return Some(InputResult::Handled),
            _ => {}
        }
        let event = WidgetEvent::from_terminal(event.clone())?;
        let result =
            self.session
                .event(self.input, self.host, self.focus, event, Instant::now())?;
        let result = match result {
            Ok(result) => result,
            Err(error) => {
                if self.host.focus(self.focus).context().pane == PANE_CHOOSER {
                    self.session.chooser.set_error(error);
                } else {
                    self.session.picker.as_mut().unwrap().set_error(error);
                }
                InputResult::Handled
            }
        };
        self.sync();
        Some(result)
    }
}

use std::{path::PathBuf, time::Instant};

enum PickerTransition {
    OpenChooser,
    CloseChooser {
        target: Option<PaneId>,
        origin: Option<PaneId>,
    },
    OpenThemes,
    CloseThemes {
        origin: Option<PaneId>,
    },
}

/// Published configuration plus framework-owned UI state. Domain settings remain host-owned.
/// Connect through `Application::configuration`; route otherwise unhandled actions here.
pub struct ConfigSession {
    definition: ApplicationDefinition,
    pub(super) files: Option<ConfigFiles>,
    configuration: Configuration,
    graphics: crate::graphics::Mode,
    selection: ThemeSelection,
    picker: Option<ThemePicker>,
    chooser: PaneChooser,
    chooser_origin: Option<PaneId>,
    transition: Option<PickerTransition>,
    last_pane: Option<PaneId>,
    update: Option<Configuration>,
    error: Option<super::Error>,
    previewing: bool,
    theme_origin: Option<PaneId>,
    was_focused: bool,
    resizing: bool,
}
impl ConfigSession {
    /// Start from a configuration already resolved against this definition.
    /// The constructor takes both by value without reading or watching `path`.
    /// Saves use the app file alone. Use [`Self::with_files`] when the supplied
    /// configuration includes shared preferences.
    /// Use [`ConfigRuntime::load`](super::ConfigRuntime::load) for file loading
    /// and startup fallback. Both APIs require `layout-config`.
    ///
    /// # Examples
    ///
    /// A single-pane host shares one dispatcher between the terminal runner
    /// and the form. The layout is embedded and the submit key ends this demo.
    ///
    /// ```
    /// use myr::{
    ///     button::Button, event::{Event, KeyCode, WidgetEvent},
    ///     focus::{Focus, Kind, Mode, PaneId}, form::{Field, Form, FormSession, FormSettings},
    ///     interaction::{InputDispatcher, InputResult}, keys::{Action, Keymap},
    ///     layout::{self, ConfigSession, ConfigView, PaneCatalog, PaneSpec, ResolvedScreen},
    ///     pane::PaneHost, render::{Frame, Surface, Size},
    ///     terminal::{self, Application}, theme::Theme,
    /// };
    /// use std::time::Instant;
    ///
    /// const EDIT: PaneId = PaneId("edit");
    /// struct Host {
    ///     session: ConfigSession, screen: ResolvedScreen, panes: PaneHost<()>,
    ///     focus: Focus, input: InputDispatcher, size: Size, form: FormSession, done: bool,
    /// }
    /// impl Application for Host {
    ///     fn configuration(&mut self) -> Option<ConfigView<'_>> {
    ///         Some(ConfigView {
    ///             session: &mut self.session, screen: &self.screen, terminal: self.size,
    ///             host: &mut self.panes, focus: &mut self.focus, input: &mut self.input,
    ///         })
    ///     }
    ///     fn theme(&self) -> Theme { self.session.theme() }
    ///     fn draw(&mut self, frame: &mut Frame) {
    ///         self.size = frame.area().as_size();
    ///         let panes = self.panes.prepare(&self.screen, self.size, frame.area(), &mut self.focus);
    ///         let entered = self.panes.focus(&self.focus).context().mode != Mode::Pane;
    ///         panes.draw(frame, self.theme(), entered, |frame, pane| {
    ///             let settings = self.screen.pane(pane.id).unwrap();
    ///             let view = pane.presentation;
    ///             if !self.session.draw_pane(frame, pane.id, settings, view) {
    ///                 view.pane(settings).with_widget(&mut self.form).draw(frame, view.area, view.theme);
    ///             }
    ///         });
    ///     }
    ///     fn input(&mut self, event: WidgetEvent) -> bool {
    ///         let form = &mut self.form;
    ///         let result = self.session.input(&mut self.input, &mut self.panes, &mut self.focus)
    ///             .event(event, Instant::now(), |_| form)
    ///             .expect("valid form bindings");
    ///         self.done = matches!(result, InputResult::Message(myr::form::SUBMIT));
    ///         !matches!(result, InputResult::Ignored)
    ///     }
    ///     fn finished(&self) -> bool { self.done }
    /// }
    ///
    /// fn main() -> Result<(), Box<dyn std::error::Error>> {
    ///     let catalog = PaneCatalog::new(vec![
    ///         PaneSpec::new(EDIT, Kind::Display, Size::new(20, 8))
    ///             .with_settings(FormSettings::layout_settings()),
    ///     ])?;
    ///     let base = layout::parse("base.myr", "screen home [edit]")?;
    ///     let definition = base.application(&catalog)?;
    ///     let config = definition.resolve(&Default::default())?;
    ///     let screen = config.screen("home").unwrap().clone();
    ///     let focus = Focus::new(screen.layout().panes(), EDIT)?;
    ///     let save = PaneId("save");
    ///     let draft = Form::new(vec![Field::new(PaneId("title"), "Title", "Notes")])?
    ///         .with_submit(Button::new(save, "save", 's')?)?;
    ///     let mut form = FormSession::new(draft, save, 's')?;
    ///     screen.pane(EDIT).unwrap().widget.configure(&mut form)?;
    ///     let mut host = Host {
    ///         session: ConfigSession::new(definition, config, None, false),
    ///         screen, focus, panes: PaneHost::default(), form, size: Size::new(40, 10),
    ///         input: InputDispatcher::new(Keymap::new(vec![])?), done: false,
    ///     };
    ///     let mut terminal = Surface::new(40, 10);
    ///     terminal.draw(|frame| terminal::draw(&mut host, frame));
    ///     terminal::dispatch(&mut host, Event::Key(KeyCode::Char('s').into()));
    ///     assert!(host.finished());
    ///     Ok(())
    /// }
    /// ```
    pub fn new(
        definition: ApplicationDefinition,
        configuration: Configuration,
        path: Option<PathBuf>,
        color: bool,
    ) -> Self {
        Self::with_files(
            definition,
            configuration,
            path.map(ConfigFiles::isolated),
            color,
        )
    }

    /// Use explicit file selections for theme and navigation saves. The supplied
    /// configuration must already be resolved against the same preferences.
    pub fn with_files(
        definition: ApplicationDefinition,
        configuration: Configuration,
        files: Option<ConfigFiles>,
        color: bool,
    ) -> Self {
        Self {
            graphics: if color {
                crate::graphics::Mode::detect().with_preference(Self::preference(&configuration))
            } else {
                crate::graphics::Mode::Unavailable
            },
            selection: ThemeSelection {
                name: configuration.app().theme_name.value.clone(),
                theme: configuration.theme(color),
            },
            definition,
            files,
            configuration,
            picker: None,
            chooser: PaneChooser::default(),
            chooser_origin: None,
            transition: None,
            last_pane: None,
            update: None,
            error: None,
            previewing: false,
            theme_origin: None,
            was_focused: false,
            resizing: false,
        }
    }
    /// Return the theme to draw now, including any live preview.
    pub fn theme(&self) -> Theme {
        self.selection.theme
    }
    fn preference(config: &Configuration) -> super::GraphicsPreference {
        let app = config.app();
        if app.graphics.layer == super::Layer::Framework && app.background_image.value.is_some() {
            super::GraphicsPreference::Kitty
        } else {
            app.graphics.value
        }
    }

    fn has_image(&self) -> bool {
        self.configuration.app().background_image.value.is_some()
    }

    #[cfg(feature = "kitty")]
    pub(crate) fn wallpaper(&self) -> Option<&crate::graphics::Wallpaper> {
        if self.theme().background_style() == Background::Image && self.graphics().is_enabled() {
            self.configuration.wallpaper.as_ref()
        } else {
            None
        }
    }

    /// Current display mode across all panes, including temporary `:graphics` changes.
    /// Declaring `app.graphics` or supplying an image opts in. When absent, monochrome,
    /// or unsupported, the runner keeps text and omits the command.
    pub fn graphics(&self) -> crate::graphics::Mode {
        if self.configuration.app().graphics.layer == super::Layer::Framework && !self.has_image() {
            crate::graphics::Mode::Unavailable
        } else {
            self.graphics
        }
    }

    /// Choose the session's display without editing settings or dispatching a command.
    /// Returns `true` if the active view changed. A session that omitted
    /// both `app.graphics` and background images or lacks image support stays in text.
    pub fn set_graphics(&mut self, preference: super::GraphicsPreference) -> bool {
        let current = self.graphics();
        let next = current.with_preference(preference);
        if next == current {
            return false;
        }
        self.graphics = next;
        true
    }

    /// Draw framework-owned content in the host's ordinary pane order.
    pub fn draw_pane(
        &mut self,
        frame: &mut Frame,
        id: PaneId,
        settings: &super::PaneSettings,
        presentation: Presentation,
    ) -> bool {
        if !Self::owns_pane(id) {
            return false;
        }
        if id == PANE_CHOOSER {
            self.chooser.draw(frame, settings, presentation);
            return true;
        }
        if self.picker.is_none() {
            self.refresh_picker();
        }
        self.picker
            .as_mut()
            .unwrap()
            .draw(frame, settings, presentation);
        true
    }
    /// Return the focused picker's input context when available, preserving pane
    /// navigation mode. For application panes, return `host` unchanged.
    pub fn context(&self, host: crate::focus::Context) -> crate::focus::Context {
        if host.pane == PANE_CHOOSER {
            return InputDispatcher::context_for(host, &self.chooser);
        }
        if host.pane == THEMES
            && let Some(picker) = &self.picker
        {
            InputDispatcher::context_for(host, picker)
        } else {
            host
        }
    }
    fn prepare_input(
        &mut self,
        input: &mut InputDispatcher,
        host: &PaneHost<()>,
        focus: &mut Focus,
    ) {
        match host.focus(focus).context().pane {
            PANE_CHOOSER => input.prepare(host, focus, &self.chooser),
            THEMES => {
                if self.picker.is_none() {
                    self.refresh_picker();
                }
                input.prepare(host, focus, self.picker.as_ref().unwrap());
            }
            _ => (),
        }
    }
    /// Discover the focused framework widget with the same host bindings used for dispatch.
    /// `None` leaves discovery to the application's retained widget.
    pub fn active_input(
        &mut self,
        input: &InputDispatcher,
        host: crate::focus::Context,
    ) -> Option<Result<ActiveInput, String>> {
        if host.pane == PANE_CHOOSER {
            return Some(input.active_for(host, &self.chooser));
        }
        if !Self::owns_pane(host.pane) {
            return None;
        }
        if self.picker.is_none() {
            self.refresh_picker();
        }
        Some(input.active_for(host, self.picker.as_ref().unwrap()))
    }
    /// Dispatch to framework content without falling through to an app widget.
    /// Use this for commands returned from a host command pane as well as direct events.
    pub fn event(
        &mut self,
        input: &mut InputDispatcher,
        host: &mut PaneHost<()>,
        focus: &mut Focus,
        event: WidgetEvent,
        now: Instant,
    ) -> Option<Result<InputResult<std::convert::Infallible>, String>> {
        if host.focus(focus).context().pane == PANE_CHOOSER {
            return Some(
                input
                    .event(host, focus, &mut self.chooser, event, now)
                    .map(|result| {
                        framework_result(result, |result| {
                            let target = match result {
                                ChoiceResult::Accept(id) => Some(id),
                                ChoiceResult::Close => None,
                                ChoiceResult::None => return,
                            };
                            self.transition = Some(PickerTransition::CloseChooser {
                                target,
                                origin: self.chooser_origin.take(),
                            });
                        })
                    }),
            );
        }
        if !Self::owns_pane(host.focus(focus).context().pane) {
            return None;
        }
        if self.picker.is_none() {
            self.begin();
        }
        Some(
            input
                .event(host, focus, self.picker.as_mut().unwrap(), event, now)
                .map(|result| framework_result(result, |result| self.result(result))),
        )
    }
    /// Borrow the published configuration. Use `theme` to draw a live preview.
    pub fn configuration(&self) -> &Configuration {
        &self.configuration
    }
    /// Whether a theme preview is in progress. Defer configuration updates while it is active.
    pub fn active(&self) -> bool {
        self.previewing
    }
    /// Include framework commands in the host's normal help/command composition.
    pub fn actions(&self, mut actions: ActionCatalog) -> ActionCatalog {
        actions.define(
            crate::actions::ActionDefinition::from(
                crate::commands::Command::new(
                    "navigationKeys",
                    "Switch controls: hl / escapeEnter / shiftHjkl",
                    Action::Custom("navigationKeys"),
                )
                .with_arguments(),
            )
            .group(crate::keys::BindingGroup::PaneNavigation),
        );
        if self.graphics().is_available() {
            actions.define(
                crate::commands::Command::new(
                    "graphics",
                    "Switch graphics for this session (text / kitty)",
                    Action::Custom("graphics"),
                )
                .with_arguments()
                .into(),
            );
        }
        actions.define(theme_action());
        for (name, help) in [
            ("style", "Preview interface styles for this session"),
            (
                "background",
                if self.has_image() {
                    "Preview backgrounds and your configured image"
                } else {
                    "Preview backgrounds · set backgroundImage in .myr for a PNG"
                },
            ),
        ] {
            actions.define(
                crate::actions::ActionDefinition::from(
                    crate::commands::Command::new(name, help, Action::Custom(name))
                        .with_arguments(),
                )
                .group(crate::keys::BindingGroup::Display),
            );
        }
        actions.define(crate::pane::panes_action());
        actions
    }
    /// Publish an already validated configuration at the host's safe reload boundary.
    pub fn publish(&mut self, configuration: Configuration) {
        let previous = self.configuration.app();
        let next = configuration.app();
        let changed_image = previous.background_image.value != next.background_image.value
            || previous.background_image.source.name != next.background_image.source.name
            || previous.background_image.layer != next.background_image.layer;
        // Keep session choices across unrelated reloads, even when a source span moves.
        if previous.graphics.value != next.graphics.value
            || previous.graphics.layer != next.graphics.layer
            || (changed_image && next.graphics.layer == super::Layer::Framework)
        {
            self.graphics = self
                .graphics
                .with_preference(Self::preference(&configuration));
        }
        let mut theme = configuration.theme(self.selection.theme.color);
        if previous.style.value == next.style.value && previous.style.layer == next.style.layer {
            theme = theme.with_interface_style(self.selection.theme.interface_style());
        }
        if !changed_image
            && previous.background.value == next.background.value
            && previous.background.layer == next.background.layer
        {
            theme = theme.with_background(self.selection.theme.background_style());
        }
        self.selection = ThemeSelection {
            name: next.theme_name.value.clone(),
            theme,
        };
        self.configuration = configuration;
        if !self.previewing {
            self.picker = None;
        }
    }
    pub(super) fn has_update(&self) -> bool {
        self.update.is_some()
    }

    /// A file save can include concurrent edits. Validate the whole candidate and call
    /// `publish` to apply it, or drop it to keep the published settings and palette.
    pub fn take_update(&mut self) -> Option<Configuration> {
        self.update.take()
    }
    /// Return `true` for the theme picker and pane chooser, whether fixed or floating.
    pub fn owns_pane(id: PaneId) -> bool {
        matches!(id, THEMES | PANE_CHOOSER)
    }
    /// Invoke argument-bearing framework commands before forwarding app commands.
    /// A returned candidate still needs host validation and publication.
    pub fn invoke(&mut self, action: Action, argument: &str) -> Result<bool, super::Error> {
        if matches!(action, Action::Custom("style" | "background")) {
            if self.active() {
                return Ok(true);
            }
            let name = argument.trim();
            if name.is_empty() {
                self.picker = Some(if action == Action::Custom("background") {
                    ThemePicker::backgrounds(
                        self.selection.clone(),
                        self.has_image().then_some(self.graphics),
                    )
                } else {
                    ThemePicker::styles(self.selection.clone())
                });
                self.previewing = true;
                self.transition = Some(PickerTransition::OpenThemes);
            } else if action == Action::Custom("background") {
                let kind = self.choose_background(name)?;
                self.selection.theme = self.selection.theme.with_background(kind);
                self.picker = None;
            } else {
                let style = InterfaceStyle::named(&name.to_ascii_lowercase()).ok_or_else(|| {
                    super::Error::new(
                        &super::Source::rust("style"),
                        "Unknown interface style. Use :style to choose one.",
                    )
                })?;
                self.selection.theme = self.selection.theme.with_interface_style(style);
                self.picker = None;
            }
            return Ok(true);
        }
        if action == Action::Custom("graphics") && self.graphics().is_available() {
            let name = argument.trim();
            if name.is_empty() {
                self.graphics.toggle();
            } else {
                let preference = super::GraphicsPreference::named(name).ok_or_else(|| {
                    super::Error::new(
                        &super::Source::rust("graphics"),
                        "Use :graphics, :graphics text or :graphics kitty",
                    )
                })?;
                self.set_graphics(preference);
            }
            return Ok(true);
        }
        if action != Action::Custom("navigationKeys") {
            return Ok(false);
        }
        use crate::focus::NavigationKeys;
        let base = self.update.as_ref().unwrap_or(&self.configuration);
        let current = base.app().navigation_keys.value;
        let keys = match argument.trim() {
            "" if current == NavigationKeys::Hl => NavigationKeys::EscapeEnter,
            "" => NavigationKeys::Hl,
            name => NavigationKeys::named(name).ok_or_else(|| {
                super::Error::new(
                    &super::Source::rust("navigationKeys"),
                    "Use :navigationKeys hl, escapeEnter or shiftHjkl",
                )
            })?,
        };
        let candidate = if let Some(files) = &self.files {
            self.definition
                .save_navigation_keys(files, keys)?
                .configuration
        } else {
            let mut config = base.clone();
            config.set_navigation_keys(keys);
            config
        };
        self.update = Some(candidate);
        Ok(true)
    }
    /// Errors from framework actions; ConfigRuntime also surfaces these through `poll`.
    pub fn take_error(&mut self) -> Option<super::Error> {
        self.error.take()
    }
    /// Handle a picker action or a framework command without arguments.
    /// `true` means the session consumed the action, even on failure. Use `take_error`
    /// to retrieve a command error.
    pub fn action(&mut self, action: Action) -> bool {
        match self.invoke(action, "") {
            Ok(true) => return true,
            Err(error) => {
                self.error = Some(error);
                return true;
            }
            Ok(false) => (),
        }
        if matches!(
            action,
            Action::Custom("panes") | Action::FocusPane(PANE_CHOOSER)
        ) {
            self.transition = Some(PickerTransition::OpenChooser);
            return true;
        }
        if !matches!(action, Action::Custom("theme") | Action::FocusPane(THEMES)) {
            return false;
        }
        if !self.active() {
            self.begin();
            self.transition = Some(PickerTransition::OpenThemes);
        }
        true
    }
    fn choose_background(&self, name: &str) -> Result<Background, super::Error> {
        let source = super::Source::rust("background");
        match Background::named(name) {
            Some(Background::Image) if !self.has_image() => Err(super::Error::new(
                &source,
                "Set backgroundImage in your .myr config to use a PNG.",
            )),
            Some(Background::Image) if !self.graphics().is_enabled() => Err(super::Error::new(
                &source,
                if self.graphics().is_available() {
                    "Use :graphics kitty before choosing an image."
                } else {
                    "A background image requires Kitty graphics."
                },
            )),
            Some(kind) => Ok(kind),
            None if name == "none" => Ok(Background::Default),
            None => Err(super::Error::new(
                &source,
                "Choose a background with :background. Set image paths in .myr with backgroundImage.",
            )),
        }
    }

    fn session_picker_active(&self) -> bool {
        self.picker
            .as_ref()
            .is_some_and(ThemePicker::is_session_picker)
    }

    pub(super) fn session_picker_size(&self) -> Option<Size> {
        self.picker
            .as_ref()
            .filter(|p| p.is_session_picker())
            .map(ThemePicker::session_size)
    }

    fn refresh_picker(&mut self) {
        self.picker = Some(
            ThemePicker::new(
                self.configuration.theme_choices(self.selection.theme.color),
                self.selection.clone(),
            )
            .expect("Selected theme belongs to validated configuration"),
        );
    }
    fn begin(&mut self) {
        self.refresh_picker();
        self.previewing = true;
    }
    #[cfg(test)]
    fn picker_event(&mut self, event: &Event) -> bool {
        if !self.active() {
            return false;
        }
        if let Some(event) = WidgetEvent::from_terminal(event.clone())
            && let Some(result) =
                crate::Widget::event(self.picker.as_mut().unwrap(), event, Instant::now()).message()
        {
            self.result(result);
        }
        true
    }
    fn result(&mut self, result: ThemePickerResult) {
        let finished = result.finished();
        self.selection = match (result, &self.files) {
            (ThemePickerResult::Accept(selection), _) if self.session_picker_active() => selection,
            (ThemePickerResult::Accept(selection), Some(files)) => {
                let picker = self.picker.as_mut().unwrap();
                match self.definition.save_theme(files, &selection.name) {
                    Ok(reload) => self.update = Some(reload.configuration),
                    Err(error) => {
                        picker.set_error(error.to_string());
                        return;
                    }
                }
                picker.original()
            }
            (ThemePickerResult::Accept(selection), None) => {
                self.configuration.set_theme(&selection);
                if let Some(pending) = &mut self.update {
                    pending.set_theme(&selection);
                }
                selection
            }
            (ThemePickerResult::Preview(selection) | ThemePickerResult::Cancel(selection), _) => {
                selection
            }
        };
        if finished {
            self.previewing = false;
            self.transition = Some(PickerTransition::CloseThemes {
                origin: self.theme_origin.take(),
            });
        }
    }
}

fn framework_result<M>(
    result: InputResult<M>,
    message: impl FnOnce(M),
) -> InputResult<std::convert::Infallible> {
    match result {
        InputResult::Message(value) => {
            message(value);
            InputResult::Handled
        }
        InputResult::Action(action, count) => InputResult::Action(action, count),
        InputResult::Focus(id, mouse) => InputResult::Focus(id, mouse),
        InputResult::Ignored | InputResult::Handled => InputResult::Handled,
    }
}

#[cfg(test)]
mod tests {
    mod composition;

    use super::*;
    use crate::{
        focus::{Kind, PaneId},
        layout::*,
        terminal::{self, Application},
    };
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    use ratatui::{Terminal, backend::TestBackend, layout::Rect};

    fn session(path: Option<PathBuf>) -> ConfigSession {
        let panes = PaneCatalog::new(vec![PaneSpec {
            name: "body".to_owned().into(),
            id: PaneId("body"),
            kind: Kind::Display,
            minimum: ratatui::layout::Size::new(1, 1),
            widget: WidgetSettings::default(),
            defaults: PanePatch::default(),
        }])
        .unwrap();
        let app = ApplicationDefinition::new(
            panes,
            vec![ScreenSpec::new(
                "home",
                LayoutSpec::new(GridSpec::rows(&[&["body"]])),
            )],
        );
        let config = app.resolve(&Overrides::default()).unwrap();
        ConfigSession::new(app, config, path, true)
    }
    #[cfg(not(feature = "kitty"))]
    #[test]
    fn text_build_accepts_the_preference_without_advertising_a_switch() {
        let mut session = session(None);
        let user = parse("user", "app { graphics: 'kitty' }").unwrap();
        session.publish(session.definition.resolve(&user.overrides).unwrap());
        assert!(!session.graphics().is_available());
        assert!(!session.set_graphics(GraphicsPreference::Kitty));
        assert!(!session.action(Action::Custom("graphics")));
    }

    #[test]
    fn graphics_is_app_wide_temporary_and_never_installs_a_key_binding() {
        use crate::graphics::Mode;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ui.myr");
        let settings = "app { graphics: 'kitty' }";
        std::fs::write(&path, settings).unwrap();
        let mut session = session(Some(path.clone()));
        // Supply a known capability independently of the test runner's terminal.
        session.graphics = Mode::Text;
        let command = Action::Custom("graphics");
        let offered = |session: &ConfigSession| {
            session
                .actions(ActionCatalog::default())
                .entries
                .into_iter()
                .any(|entry| entry.action == command)
        };
        assert!(!offered(&session));
        assert!(!session.set_graphics(GraphicsPreference::Kitty));
        assert!(!session.invoke(command, "").unwrap());
        let resolve = |s: &ConfigSession, source: &str| {
            s.definition
                .resolve(&parse("user", source).unwrap().overrides)
                .unwrap()
        };
        session.publish(resolve(&session, settings));
        assert_eq!(session.graphics(), Mode::Graphics);
        assert!(offered(&session));
        assert!(session.set_graphics(GraphicsPreference::Text));
        assert!(!session.set_graphics(GraphicsPreference::Text));
        assert!(session.set_graphics(GraphicsPreference::Kitty));
        let actions = session.actions(ActionCatalog::default());
        assert!(actions.commands().is_ok());
        assert!(!actions.bindings().iter().any(|b| b.action == command));
        assert!(session.action(command));
        assert_eq!(session.graphics(), Mode::Text);
        session.publish(resolve(&session, "app {theme:'paper', graphics:'kitty'}"));
        assert_eq!(session.graphics(), Mode::Text);
        assert!(session.invoke(command, " kitty ").unwrap());
        assert_eq!(session.graphics(), Mode::Graphics);
        assert!(session.invoke(command, "unknown").is_err());
        assert_eq!(session.graphics(), Mode::Graphics);
        assert!(session.invoke(command, "text").unwrap());
        assert_eq!(session.graphics(), Mode::Text);
        assert!(session.take_update().is_none());
        assert_eq!(
            session.configuration().app().graphics.value,
            GraphicsPreference::Kitty
        );
        assert_eq!(std::fs::read_to_string(&path).unwrap(), settings);

        assert!(session.action(command));
        session.publish(resolve(&session, "app {graphics:'text'}"));
        assert_eq!(session.graphics(), Mode::Text);
        session.graphics = Mode::Unavailable;
        session.publish(resolve(&session, settings));
        assert_eq!(session.graphics(), Mode::Unavailable);
        assert!(!offered(&session));
        assert!(!session.invoke(command, "kitty").unwrap());
    }

    fn key(code: KeyCode) -> Event {
        Event::Key(KeyEvent::new(code, KeyModifiers::NONE))
    }
    struct Host {
        session: ConfigSession,
        events: usize,
        host: PaneHost<()>,
        focus: Focus,
        screen: ResolvedScreen,
        input: InputDispatcher,
    }
    impl Host {
        fn new() -> Self {
            let session = session(None);
            let screen = session.configuration().screen("home").unwrap().clone();
            let focus = Focus::new(screen.layout().panes(), PaneId("body")).unwrap();
            Self {
                session,
                events: 0,
                host: PaneHost::default(),
                focus,
                screen,
                input: InputDispatcher::new(
                    crate::keys::Keymap::new(crate::keys::Keymap::defaults([
                        crate::keys::DefaultBindings::Common,
                        crate::keys::DefaultBindings::PaneNavigation,
                    ]))
                    .unwrap(),
                ),
            }
        }
    }
    impl Host {
        fn draw_pane(&mut self, frame: &mut Frame, id: PaneId, area: Rect) {
            self.session.draw_pane(
                frame,
                id,
                self.screen.pane(id).unwrap(),
                Presentation {
                    area,
                    screen: frame.area(),
                    focused: self.host.focus(&self.focus).is_focused(id),
                    active: self.host.focus(&self.focus).is_focused(id),
                    theme: self.session.theme(),
                },
            );
        }
    }
    impl Application for Host {
        fn configuration(&mut self) -> Option<ConfigView<'_>> {
            Some(ConfigView {
                session: &mut self.session,
                screen: &self.screen,
                host: &mut self.host,
                focus: &mut self.focus,
                terminal: Size::new(80, 24),
                input: &mut self.input,
            })
        }
        fn draw(&mut self, frame: &mut Frame) {
            let targets = self
                .host
                .arrange(
                    self.screen.layout(),
                    frame.area().as_size(),
                    frame.area(),
                    &mut self.focus,
                )
                .unwrap();
            for target in targets {
                self.draw_pane(frame, target.id, target.area);
            }
            if let Some(id) = self.host.floating() {
                let area = self.screen.pane(id).unwrap().floating.area(frame.area());
                frame.render_widget(ratatui::widgets::Clear, area);
                self.host.focus_mut(&mut self.focus).set_area(id, area);
                self.draw_pane(frame, id, area);
            }
        }
        fn event(&mut self, _: Event) -> bool {
            self.events += 1;
            true
        }
        fn action(&mut self, _: Action, _: usize) -> bool {
            self.events += 1;
            true
        }
        fn finished(&self) -> bool {
            false
        }
    }
    #[test]
    fn runtime_previews_cancels_and_retains_session_only_acceptance() {
        let mut host = Host::new();
        let original = host.session.theme();
        assert!(
            host.session
                .actions(ActionCatalog::default())
                .commands()
                .unwrap()
                .entries()
                .iter()
                .any(|c| c.name == "theme")
        );
        assert!(!host.session.action(Action::Custom("application-action")));
        host.session.action(Action::Custom("theme"));
        terminal::dispatch(&mut host, key(KeyCode::Char('/')));
        let context = host.session.context(host.host.focus(&host.focus).context());
        assert_eq!(context.mode, crate::focus::Mode::Filter);
        terminal::dispatch(&mut host, key(KeyCode::Esc));
        terminal::dispatch(&mut host, key(KeyCode::Char('G')));
        assert_eq!(host.session.selection.name, "dracula");
        let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
        terminal.draw(|f| terminal::draw(&mut host, f)).unwrap();
        assert_eq!(
            terminal.backend().buffer()[(0, 0)].bg,
            host.session.theme().base_style().bg.unwrap()
        );
        terminal::dispatch(&mut host, key(KeyCode::Esc));
        assert_eq!(host.session.theme(), original);
        assert_eq!(host.events, 0);
        host.session.action(Action::Custom("theme"));
        terminal::dispatch(&mut host, key(KeyCode::Char('G')));
        terminal::dispatch(&mut host, key(KeyCode::Enter));
        host.session.action(Action::Custom("theme"));
        assert_eq!(
            host.session.picker.as_ref().unwrap().selected(),
            Some("dracula")
        );
    }
    #[test]
    fn configured_style_and_background_reload_independently_of_session_previews() {
        let mut state = session(None);
        let apply = |state: &mut ConfigSession, settings| {
            let user = parse("ui.myr", settings).unwrap();
            state.publish(state.definition.resolve(&user.overrides).unwrap());
        };
        apply(&mut state, "app {style:'tiles', background:'gradient'}");
        assert_eq!(state.theme().interface_style(), InterfaceStyle::Tiles);
        assert_eq!(state.theme().background_style(), Background::Gradient);
        state.invoke(Action::Custom("style"), "ribbon").unwrap();
        state
            .invoke(Action::Custom("background"), "default")
            .unwrap();
        apply(
            &mut state,
            "app {theme:'paper', style:'tiles', background:'gradient'}",
        );
        assert_eq!(state.theme().interface_style(), InterfaceStyle::Ribbon);
        assert_eq!(state.theme().background_style(), Background::Default);
        apply(
            &mut state,
            "app {theme:'paper', style:'tiles', background:'default'}",
        );
        apply(
            &mut state,
            "app {theme:'paper', style:'tiles', background:'gradient'}",
        );
        assert_eq!(state.theme().interface_style(), InterfaceStyle::Ribbon);
        assert_eq!(state.theme().background_style(), Background::Gradient);
        apply(&mut state, "app {style:'desktop'}");
        assert_eq!(state.theme().interface_style(), InterfaceStyle::Desktop);
        assert_eq!(state.theme().background_style(), Background::Default);
    }

    #[test]
    fn backdrop_picker_restores_the_original_without_mutating_colors_or_files() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ui.myr");
        let mut state = session(Some(path.clone()));
        let original = state.theme();
        let background = Action::Custom("background");
        assert!(state.invoke(background, "image").is_err());
        assert!(state.action(background));
        state.picker_event(&key(KeyCode::Char('G')));
        assert_eq!(
            state.theme(),
            original.with_background(Background::Gradient)
        );
        state.picker_event(&key(KeyCode::Esc));
        assert_eq!(state.theme(), original);
        assert!(state.action(background));
        state.picker_event(&key(KeyCode::Char('j')));
        state.picker_event(&key(KeyCode::Enter));
        assert_eq!(
            state.theme(),
            original.with_background(Background::Gradient)
        );
        assert!(state.invoke(Action::Custom("style"), "desktop").unwrap());
        assert_eq!(state.theme().background_style(), Background::Gradient);
        assert!(state.invoke(background, "default").unwrap());
        assert_eq!(
            state.theme(),
            original.with_interface_style(InterfaceStyle::Desktop)
        );
        assert!(state.take_update().is_none());
        assert!(!path.exists());
    }

    #[cfg(feature = "kitty")]
    #[test]
    fn only_configured_images_are_offered_and_survive_session_previews() {
        use crate::graphics::{Mode, Wallpaper};
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("my picture.png");
        let sample = Wallpaper::sample();
        std::fs::write(&file, &sample.bytes).unwrap();
        let mut state = session(None);
        state.graphics = Mode::Text;
        let background = Action::Custom("background");
        let error = state
            .invoke(background, file.to_str().unwrap())
            .unwrap_err();
        assert!(error.message.contains("backgroundImage"));
        assert!(!state.has_image());
        let path = dir.path().join("ui.myr");
        let user = parse(
            &path.display().to_string(),
            "app { backgroundImage: 'my picture.png' }",
        )
        .unwrap();
        state.publish(state.definition.resolve(&user.overrides).unwrap());
        assert_eq!(state.wallpaper(), Some(&sample));
        assert!(state.invoke(background, file.to_str().unwrap()).is_err());
        for style in InterfaceStyle::ALL {
            state.invoke(Action::Custom("style"), style.name()).unwrap();
            assert_eq!(state.wallpaper(), Some(&sample));
            assert_eq!(state.theme().interface_style(), style);
        }
        assert!(state.action(Action::Custom("theme")));
        state.picker_event(&key(KeyCode::Char('j')));
        state.picker_event(&key(KeyCode::Enter));
        assert_eq!(state.wallpaper(), Some(&sample));
        assert_eq!(state.theme().interface_style(), InterfaceStyle::Tiles);
        state.invoke(Action::Custom("graphics"), "text").unwrap();
        assert_eq!(state.wallpaper(), None);
        let error = state.invoke(background, "image").unwrap_err();
        assert!(error.message.contains(":graphics kitty"));
        assert!(state.invoke(background, file.to_str().unwrap()).is_err());
        assert!(state.action(background));
        assert_eq!(state.picker.as_ref().unwrap().selected(), Some("image"));
        state.picker_event(&key(KeyCode::Enter));
        assert_eq!(state.graphics(), Mode::Text);
        assert_eq!(state.wallpaper(), None);
        state.invoke(Action::Custom("graphics"), "kitty").unwrap();
        assert_eq!(state.wallpaper(), Some(&sample));
        let invalid = parse(
            &path.display().to_string(),
            "app { backgroundImage: 'missing.png' }",
        )
        .unwrap();
        assert!(state.definition.resolve(&invalid.overrides).is_err());
        assert_eq!(state.wallpaper(), Some(&sample));
        state.invoke(background, "none").unwrap();
        assert_eq!(state.wallpaper(), None);
        assert!(state.action(background));
        state.picker_event(&key(KeyCode::Char('G')));
        assert_eq!(state.wallpaper(), Some(&sample));
        state.picker_event(&key(KeyCode::Enter));
        let user = parse("ui.myr", "app { backgroundImage: null }").unwrap();
        state.publish(state.definition.resolve(&user.overrides).unwrap());
        assert_eq!(state.theme().background_style(), Background::Default);
        assert!(!state.has_image());
    }

    #[test]
    fn styles_preview_and_cancel_independently_of_the_saved_palette() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ui.myr");
        let mut state = session(Some(path.clone()));
        let original = state.theme();
        let style = Action::Custom("style");
        assert!(state.action(style));
        state.picker_event(&key(KeyCode::Char('j')));
        assert_eq!(state.theme().interface_style(), InterfaceStyle::Ribbon);
        assert_eq!(state.theme().palette(), original.palette());
        state.picker_event(&key(KeyCode::Esc));
        assert_eq!(state.theme(), original);

        assert!(state.action(style));
        state.picker_event(&key(KeyCode::Char('G')));
        state.picker_event(&key(KeyCode::Enter));
        assert_eq!(state.theme().interface_style().name(), "tiles");
        assert_eq!(state.selection.name, "terminal");
        assert!(!path.exists());
        assert!(state.take_update().is_none());
        assert!(state.invoke(style, "  Folio  ").unwrap());
        assert!(state.invoke(style, "unknown").is_err());
        assert_eq!(state.theme().interface_style(), InterfaceStyle::Folio);

        assert!(state.action(Action::Custom("theme")));
        state.picker_event(&key(KeyCode::Char('G')));
        assert_eq!(state.theme().interface_style(), InterfaceStyle::Folio);
        assert_ne!(state.theme().palette(), original.palette());
        state.picker_event(&key(KeyCode::Enter));
        let update = state.take_update().unwrap();
        state.publish(update);
        assert_eq!(state.selection.name, "dracula");
        assert_eq!(state.theme().interface_style(), InterfaceStyle::Folio);
        let saved = std::fs::read_to_string(&path).unwrap();
        assert!(state.action(style));
        assert_eq!(state.picker.as_ref().unwrap().selected(), Some("folio"));
        state.picker_event(&key(KeyCode::Char('k')));
        state.picker_event(&key(KeyCode::Enter));
        assert_eq!(state.theme().interface_style(), InterfaceStyle::Ribbon);
        assert_eq!(state.selection.name, "dracula");
        assert_eq!(std::fs::read_to_string(path).unwrap(), saved);
    }

    #[test]
    fn theme_save_stages_concurrent_settings_until_publication() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ui.myr");
        let mut state = session(Some(path.clone()));
        let original = state.theme();
        state.action(Action::Custom("theme"));
        state.picker_event(&key(KeyCode::Char('G')));
        assert!(!path.exists());
        std::fs::write(&path, "// preserve\napp {interval: 42}\n").unwrap();
        state.picker_event(&key(KeyCode::Enter));
        assert!(!state.active());
        assert_eq!(state.theme(), original);
        assert_eq!(state.configuration().app().theme_name.value, "terminal");
        let custom = &state.configuration().app().custom.values;
        assert!(custom.optional("interval").is_none());
        let update = state.take_update().unwrap();
        assert_eq!(update.app().theme_name.value, "dracula");
        assert!(update.app().custom.values.optional("interval").is_some());
        state.publish(update);
        assert_eq!(state.configuration().app().theme_name.value, "dracula");
        assert_ne!(state.theme(), original);
        let saved = std::fs::read_to_string(&path).unwrap();
        assert!(saved.contains("interval: 42"));
        assert!(saved.starts_with("// preserve"));
        assert_eq!(
            state
                .definition
                .validate_file(&path)
                .unwrap()
                .configuration
                .app()
                .theme_name
                .value,
            "dracula"
        );
    }
    #[test]
    fn failed_save_keeps_picker_open_and_cancel_restores_original() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ui.myr");
        let mut state = session(Some(path.clone()));
        let original = state.theme();
        state.action(Action::Custom("theme"));
        state.picker_event(&key(KeyCode::Char('G')));
        std::fs::write(&path, "app {").unwrap();
        state.picker_event(&key(KeyCode::Enter));
        assert!(state.picker.as_ref().unwrap().error().is_some());
        assert!(state.take_update().is_none());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "app {");
        state.picker_event(&key(KeyCode::Esc));
        assert!(!state.active());
        assert_eq!(state.theme(), original);
    }
    #[test]
    fn theme_pane_uses_normal_settings_and_can_be_fixed() {
        let mut host = Host::new();
        let document = parse(
            "user.myr",
            r#"pane themes { title: 'Appearance', border: false, floating: {width: 42, height: 10} }
            screen home [body themes]"#,
        )
        .unwrap();
        let configuration = host
            .session
            .definition
            .resolve(&document.overrides)
            .unwrap();
        host.screen = configuration.screen("home").unwrap().clone();
        host.session.publish(configuration);
        host.focus
            .replace_targets(host.screen.layout().panes())
            .unwrap();
        let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
        terminal.draw(|f| terminal::draw(&mut host, f)).unwrap();
        let text: String = terminal
            .backend()
            .buffer()
            .content
            .iter()
            .map(|c| c.symbol())
            .collect();
        assert!(text.contains("Appearance"));
        host.session.action(Action::Custom("theme"));
        terminal::dispatch(&mut host, key(KeyCode::Char('G')));
        assert_eq!(host.host.floating(), None);
        assert_eq!(host.focus.context().pane, THEMES);
        terminal::dispatch(&mut host, key(KeyCode::Esc));
        assert_eq!(host.focus.context().pane, PaneId("body"));
        assert!(!host.session.active());
        assert_eq!(host.session.selection.name, "terminal");
    }
    #[test]
    fn unhandled_global_shortcuts_reach_the_host() {
        let mut host = Host::new();
        host.input.set_keymap(
            crate::keys::Keymap::new(vec![
                crate::keys::Binding::new(
                    vec![crate::keys::Key::ctrl('c')],
                    Action::Custom("quit"),
                    "Quit",
                )
                .modes(&[crate::focus::Mode::Normal, crate::focus::Mode::Filter]),
            ])
            .unwrap(),
        );
        host.session.action(Action::Custom("theme"));
        terminal::dispatch(
            &mut host,
            Event::Key(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL)),
        );
        assert_eq!(host.events, 1);
        assert!(host.session.active());
    }
    #[test]
    fn framework_discovery_and_dispatch_share_host_bindings_in_filter_and_pane_modes() {
        use crate::{
            focus::Mode,
            keys::{Binding, DefaultBindings, Key, Keymap},
        };
        let mut host = Host::new();
        host.session
            .configuration
            .set_navigation_keys(crate::focus::NavigationKeys::Hl);
        let mut bindings =
            Keymap::defaults([DefaultBindings::Common, DefaultBindings::PaneNavigation]);
        bindings.push(
            Binding::new(vec![Key::ctrl('x')], Action::Custom("host"), "Host action").modes(&[
                Mode::Normal,
                Mode::Filter,
                Mode::Pane,
            ]),
        );
        host.input.set_keymap(Keymap::new(bindings).unwrap());
        host.session.action(Action::Custom("theme"));
        terminal::dispatch(&mut host, key(KeyCode::Char('/')));
        let active = host
            .session
            .active_input(&host.input, host.host.focus(&host.focus).context())
            .unwrap()
            .unwrap();
        assert_eq!(active.context.mode, Mode::Filter);
        assert!(
            active
                .bindings()
                .any(|b| b.action == Action::Custom("host"))
        );
        assert!(active.bindings().any(|b| b.label == "Preview next theme"));
        assert!(
            active
                .bindings()
                .any(|b| b.action == Action::Custom("themePaletteDown"))
        );
        terminal::dispatch(
            &mut host,
            Event::Key(KeyEvent::new(KeyCode::Char('x'), KeyModifiers::CONTROL)),
        );
        assert_eq!(host.events, 1);
        assert_eq!(
            host.session
                .context(host.host.focus(&host.focus).context())
                .mode,
            Mode::Filter
        );
        host.host.focus_mut(&mut host.focus).set_mode(Mode::Pane);
        let active = host
            .session
            .active_input(&host.input, host.host.focus(&host.focus).context())
            .unwrap()
            .unwrap();
        assert_eq!(active.context.mode, Mode::Pane);
        assert!(
            !active
                .bindings()
                .any(|b| b.action == Action::Custom("themePaletteDown"))
        );
        terminal::dispatch(&mut host, key(KeyCode::Esc));
        assert_eq!(
            host.session
                .context(host.host.focus(&host.focus).context())
                .mode,
            Mode::Filter
        );
        terminal::dispatch(&mut host, key(KeyCode::Esc));
        terminal::dispatch(&mut host, key(KeyCode::Char('z')));
        assert_eq!(
            host.events, 1,
            "Unknown picker keys must not reach app widgets"
        );
    }
    #[test]
    fn leaving_for_help_and_returning_preserves_picker_filter() {
        let mut host = Host::new();
        host.session.action(Action::Custom("theme"));
        terminal::dispatch(&mut host, key(KeyCode::Char('/')));
        terminal::dispatch(&mut host, Event::Paste("slate".into()));
        assert_eq!(
            host.session.picker.as_ref().unwrap().selected(),
            Some("slate")
        );
        host.host.close(&mut host.focus);
        host.configuration().unwrap().sync();
        assert!(!host.session.active());
        host.host.open(
            THEMES,
            host.screen.layout(),
            Size::new(80, 24),
            &mut host.focus,
        );
        host.configuration().unwrap().sync();
        assert_eq!(
            host.session.picker.as_ref().unwrap().selected(),
            Some("slate")
        );
        assert_eq!(
            host.session
                .context(host.host.focus(&host.focus).context())
                .mode,
            crate::focus::Mode::Filter
        );
        assert_eq!(host.session.selection.name, "slate");
    }
    #[test]
    fn pane_chooser_uses_configured_fixed_placement_and_retains_filter_across_resize() {
        let mut host = Host::new();
        let document = parse(
            "user.myr",
            "pane panes {title:'switch pane',border:false} screen home [body panes]",
        )
        .unwrap();
        let configuration = host
            .session
            .definition
            .resolve(&document.overrides)
            .unwrap();
        host.screen = configuration.screen("home").unwrap().clone();
        host.focus
            .replace_targets(host.screen.layout().panes())
            .unwrap();
        host.session.publish(configuration);
        let mut terminal = Terminal::new(TestBackend::new(100, 30)).unwrap();
        terminal.draw(|f| terminal::draw(&mut host, f)).unwrap();
        let text: String = terminal
            .backend()
            .buffer()
            .content
            .iter()
            .map(|c| c.symbol())
            .collect();
        assert!(text.contains("switch pane"));
        host.session.action(Action::Custom("panes"));
        terminal::dispatch(&mut host, key(KeyCode::Char('/')));
        terminal::dispatch(&mut host, Event::Paste("body".into()));
        assert_eq!(host.host.floating(), None);
        assert_eq!(host.focus.context().pane, PANE_CHOOSER);
        {
            let mut view = host.configuration().unwrap();
            view.terminal = Size::new(60, 20);
            view.sync();
        }
        assert_eq!(
            host.session
                .context(host.host.focus(&host.focus).context())
                .mode,
            crate::focus::Mode::Filter
        );
        terminal::dispatch(&mut host, key(KeyCode::Enter));
        terminal::dispatch(&mut host, key(KeyCode::Enter));
        assert_eq!(host.focus.context().pane, PaneId("body"));
        host.session.action(Action::Custom("panes"));
        terminal::dispatch(&mut host, key(KeyCode::Char('/')));
        terminal::dispatch(&mut host, key(KeyCode::Esc));
        assert_eq!(host.focus.context().pane, PANE_CHOOSER);
        terminal::dispatch(&mut host, key(KeyCode::Esc));
        assert_eq!(host.focus.context().pane, PaneId("body"));
    }
    #[test]
    fn pane_chooser_restores_a_float_and_can_select_an_omitted_pane() {
        let mut host = Host::new();
        host.session.action(Action::Custom("theme"));
        terminal::dispatch(&mut host, key(KeyCode::Char('j')));
        let preview = host.session.theme();
        host.session.action(Action::Custom("panes"));
        terminal::dispatch(&mut host, key(KeyCode::Esc));
        assert_eq!(host.host.floating(), Some(THEMES));
        assert_eq!(host.session.theme(), preview);
        terminal::dispatch(&mut host, key(KeyCode::Esc));
        assert_eq!(host.focus.context().pane, PaneId("body"));

        let document = parse(
            "user.myr",
            "pane panes {floating:{width:42,height:12}} screen home [body themes] cols < 100 [themes]",
        )
        .unwrap();
        let configuration = host
            .session
            .definition
            .resolve(&document.overrides)
            .unwrap();
        host.screen = configuration.screen("home").unwrap().clone();
        host.focus
            .replace_targets(host.screen.layout().panes())
            .unwrap();
        host.session.publish(configuration);
        host.session.action(Action::Custom("panes"));
        let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
        terminal.draw(|f| terminal::draw(&mut host, f)).unwrap();
        assert_eq!(host.host.floating(), Some(PANE_CHOOSER));
        assert_eq!(
            host.host
                .focus(&host.focus)
                .target_at(ratatui::layout::Position::new(19, 6)),
            Some(PANE_CHOOSER)
        );
        assert_eq!(
            host.host
                .focus(&host.focus)
                .target_at(ratatui::layout::Position::new(61, 18)),
            None
        );
        terminal::dispatch(&mut host, key(KeyCode::Char('/')));
        terminal::dispatch(&mut host, Event::Paste("body".into()));
        terminal::dispatch(&mut host, key(KeyCode::Enter));
        terminal::dispatch(&mut host, key(KeyCode::Enter));
        assert_eq!(host.host.floating(), Some(PaneId("body")));
    }
    #[test]
    fn cancelling_fixed_chooser_after_origin_removed_uses_visible_fallback() {
        let mut host = Host::new();
        host.session.action(Action::Custom("panes"));
        host.configuration().unwrap().sync();
        let document = parse("user.myr", "screen home [panes themes]").unwrap();
        let config = host
            .session
            .definition
            .resolve(&document.overrides)
            .unwrap();
        host.screen = config.screen("home").unwrap().clone();
        host.focus
            .replace_targets(host.screen.layout().panes())
            .unwrap();
        host.session.publish(config);
        host.host.close(&mut host.focus);
        host.host.open(
            PANE_CHOOSER,
            host.screen.layout(),
            Size::new(80, 24),
            &mut host.focus,
        );
        let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
        terminal.draw(|f| terminal::draw(&mut host, f)).unwrap();
        terminal::dispatch(&mut host, key(KeyCode::Esc));
        assert_eq!(host.host.focus(&host.focus).context().pane, THEMES);
    }
    #[test]
    fn configured_float_restores_existing_focus() {
        let mut host = Host::new();
        let document = parse(
            "user.myr",
            "pane themes {title:'Palette', floating:{width:42,height:10}} ",
        )
        .unwrap();
        let configuration = host
            .session
            .definition
            .resolve(&document.overrides)
            .unwrap();
        host.screen = configuration.screen("home").unwrap().clone();
        host.session.publish(configuration);
        host.session.action(Action::Custom("theme"));
        let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
        terminal.draw(|f| terminal::draw(&mut host, f)).unwrap();
        assert_eq!(host.host.floating(), Some(THEMES));
        let focus = host.host.focus(&host.focus);
        assert_eq!(
            focus.target_at(ratatui::layout::Position::new(19, 7)),
            Some(THEMES)
        );
        assert_eq!(
            focus.target_at(ratatui::layout::Position::new(60, 16)),
            Some(THEMES)
        );
        assert_eq!(
            focus.target_at(ratatui::layout::Position::new(61, 17)),
            None
        );
        terminal::dispatch(&mut host, key(KeyCode::Esc));
        assert_eq!(host.host.floating(), None);
        assert_eq!(host.focus.context().pane, PaneId("body"));
    }
}
