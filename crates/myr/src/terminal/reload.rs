use super::{AppSession, Application, ConfiguredApplication};
use crate::focus::PaneId;
use crate::interaction::UtilityPanes;
use crate::layout::{
    self, ConfigSession, Configuration, PaneSettings, PaneWidgets, ResolvedScreen, ScreenSession,
    ScreenSetup, WidgetScope,
};
use std::{io, time::Instant};

/// The destination's widget settings, available before history changes.
/// Use [`Self::configure`] with the same selector as for drawing and input.
pub struct VisitWidgets<'a> {
    utilities: &'a mut UtilityPanes,
    screen: &'a ResolvedScreen,
}

impl<'a> VisitWidgets<'a> {
    pub(super) fn new(utilities: &'a mut UtilityPanes, screen: &'a ResolvedScreen) -> Self {
        Self { utilities, screen }
    }

    /// Validate the selector's [scope](PaneWidgets::settings_scope) before
    /// applying any settings. Myr supplies its own utility widgets.
    /// Return the same widget type for both passes.
    pub fn configure(self, widgets: impl PaneWidgets) -> Result<(), layout::Error> {
        let Self { utilities, screen } = self;
        match widgets.settings_scope() {
            WidgetScope::Screen => {
                configure_widgets(utilities, screen, screen.screen_settings(), widgets)
            }
            WidgetScope::Catalog => {
                configure_widgets(utilities, screen, screen.registered_settings(), widgets)
            }
        }
    }
}

fn configure_widgets<'a>(
    utilities: &mut UtilityPanes,
    screen: &'a ResolvedScreen,
    settings: impl Iterator<Item = (PaneId, &'a PaneSettings)> + Clone,
    mut widgets: impl PaneWidgets,
) -> Result<(), layout::Error> {
    let panes = settings.filter(|(id, _)| !ConfigSession::owns_pane(*id));
    for (id, pane) in panes.clone() {
        if let Some(widget) = utilities.widget(id) {
            pane.widget.validate(&widget)
        } else {
            pane.widget.validate(&widgets.select(id))
        }
        .map_err(|error| screen.widget_error(id, error))?;
    }
    for (id, pane) in panes {
        if let Some(mut widget) = utilities.widget(id) {
            pane.widget.configure(&mut widget)
        } else {
            pane.widget.configure(&mut widgets.select(id))
        }
        .map_err(|error| screen.widget_error(id, error))?;
    }
    Ok(())
}

impl AppSession {
    /// Validate the settings of every registered pane before applying any.
    /// This explicitly configures the entire catalog. For automatic startup,
    /// navigation and reload, choose [`PaneWidgets::settings_scope`] instead.
    /// Use the same selector as for input. A selector must return a consistent
    /// widget type across both passes. Myr supplies its own utility panes.
    pub fn configure_widgets(
        &mut self,
        screen: &ResolvedScreen,
        widgets: impl PaneWidgets,
    ) -> Result<(), layout::Error> {
        configure_widgets(
            &mut self.utilities,
            screen,
            screen.registered_settings(),
            widgets,
        )
    }

    /// Switch a standalone session to a named screen in the active configuration.
    /// Uses fresh focus, opens a preferred pane even if it floats, and keeps
    /// input policies such as delegated yank. No history entry is created.
    ///
    /// A missing screen, setup or widget error, active pointer capture, outstanding
    /// editor request or routed session leaves the current screen and float intact.
    /// Use [`Self::navigate`] for a session with history.
    pub fn switch_screen(
        &mut self,
        state: &mut ScreenSession,
        name: &str,
        setup: impl FnOnce(&ResolvedScreen, bool) -> Result<ScreenSetup, String>,
        widgets: impl PaneWidgets,
    ) -> Result<(), String> {
        let screen = self
            .runtime
            .configuration()
            .screen(name)
            .ok_or_else(|| format!("Missing configured screen: {name}"))?;
        state.switch_screen(
            screen,
            || setup(screen, self.runtime.path().is_some()),
            || VisitWidgets::new(&mut self.utilities, screen).configure(widgets),
        )?;
        let initial = state.focus.context().pane;
        self.host = Default::default();
        self.host
            .open(initial, screen.layout(), self.size(), &mut state.focus);
        self.utilities.reset_origin(initial);
        Ok(())
    }

    /// Rebuild a screen whose widgets are shared across visits. Check focus, key bindings
    /// and widget settings before changing the live screen. The second setup
    /// argument indicates whether a configuration path is available.
    /// For per-visit widgets use [`crate::layout::RoutedSession::refresh_visits`] instead.
    pub fn reload_screen<V>(
        &mut self,
        state: &mut ScreenSession<V>,
        candidate: &Configuration,
        setup: impl FnOnce(&ResolvedScreen, bool) -> Result<ScreenSetup, String>,
        widgets: impl PaneWidgets,
    ) -> Result<(), String> {
        let has_path = self.runtime.path().is_some();
        state.refresh_screen(
            candidate,
            |screen| setup(screen, has_path),
            |screen| VisitWidgets::new(&mut self.utilities, screen).configure(widgets),
        )
    }
}

/// Initialize the current screen before entering the terminal, then run with
/// automatic configuration polling. Implement [`Reloadable::reconfigure`] for
/// the app's validation and leave [`ConfiguredApplication::on_tick`] for app work.
///
/// This calls [`Reloadable::apply_initial_config`] once. A widget mismatch
/// returns before raw mode. Invalid user overrides are reported through
/// [`Reloadable::config_result`] with the embedded defaults still active.
/// For a manually initialized app that polls its own configuration, use [`super::run`].
pub fn run_configured(app: &mut impl Reloadable) -> io::Result<()> {
    app.apply_initial_config().map_err(io::Error::other)?;
    super::run_with_tick(app, tick_configured)
}

/// Run one tick as [`run_configured`] would, useful for a custom loop or test.
/// Poll for changes first. Always run the app's tick and redraw if either requests it.
pub fn tick_configured(app: &mut impl Reloadable, now: Instant) -> bool {
    let changed = app.poll_config();
    app.tick(now) | changed
}

/// Use [`run_configured`] for live configuration, or call [`Self::apply_initial_config`]
/// once and [`Self::poll_config`] on each tick in a custom host. Errors are
/// reported immediately. Valid updates wait for text input and theme preview.
///
/// The app stages any domain changes in [`Self::reconfigure`]. Myr owns
/// polling, pointer cancellation and publication. Keep the same widget
/// owners through publication so active gestures can finish.
pub trait Reloadable: ConfiguredApplication {
    /// Call once after constructing the app and before its first draw. Uses the
    /// same widget selector as input and rendering, including closed floats.
    /// A widget mismatch returns an error before any widget is configured.
    ///
    /// Deliver any pending startup diagnostic to [`Self::config_result`].
    /// [`AppSession::start`] already installed the initial screen and bindings,
    /// so this does not run [`Self::reconfigure`].
    fn apply_initial_config(&mut self) -> Result<(), layout::Error> {
        let error = {
            let controls = self.controls();
            VisitWidgets::new(controls.utilities, controls.screen).configure(controls.widgets)?;
            controls.runtime.take_error()
        };
        if let Some(error) = error {
            self.config_result(Err(error));
        }
        Ok(())
    }

    /// Check application constraints before committing changes. On failure
    /// leave active settings and retained views untouched. Use
    /// [`AppSession::reload_screen`] or [`crate::layout::RoutedSession::refresh_visits`]
    /// as the last fallible step. Do not publish the candidate yourself.
    fn reconfigure(&mut self, candidate: &Configuration) -> Result<(), String>;

    /// Apply an already resolved candidate immediately. Useful for explicit
    /// reloads outside the watcher. Only successful changes end a drag.
    fn apply_config(&mut self, candidate: Configuration) -> Result<(), String> {
        self.reconfigure(&candidate)?;
        let captured = self.controls().input.take_pointer_capture();
        if let Some((pane, button)) = captured {
            self.pointer_cancelled(pane, button);
        }
        self.controls().runtime.publish(candidate);
        Ok(())
    }

    /// Handle one watcher result. Override to retain source locations in
    /// app diagnostics. Pass a successful candidate to [`Self::apply_config`].
    fn config_result(&mut self, result: Result<Configuration, layout::Error>) {
        let error = result
            .map_err(|error| error.to_string())
            .and_then(|candidate| self.apply_config(candidate))
            .err();
        self.set_error(error);
    }

    /// Return false to defer valid updates during an app-specific interaction,
    /// such as reviewing an export. Text entry and theme preview already defer
    /// changes. Diagnostics are still delivered while updates wait.
    fn ready_for_config(&self) -> bool {
        true
    }

    /// Poll once, including while editing. Returns true when the UI should
    /// redraw after an update or diagnostic.
    fn poll_config(&mut self) -> bool {
        let ready = self.ready_for_config();
        let result = {
            let mut controls = self.controls();
            let ready = ready && !controls.context().mode.is_text();
            controls.runtime.poll(ready)
        };
        if let Some(result) = result {
            self.config_result(result);
            true
        } else {
            false
        }
    }
}
