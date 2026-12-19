use super::{AppSession, Application, ConfiguredApplication};
use crate::layout::{
    self, ConfigSession, Configuration, PaneWidgets, ResolvedScreen, ScreenSession, ScreenSetup,
};

impl AppSession {
    /// Validate the settings of every registered pane before applying any.
    /// This includes closed floats and panes omitted from the active grid.
    /// Use the same selector as for input. A selector must return a consistent
    /// widget type across both passes. Myr supplies its own utility panes.
    pub fn configure_widgets(
        &mut self,
        screen: &ResolvedScreen,
        mut widgets: impl PaneWidgets,
    ) -> Result<(), layout::Error> {
        let panes = || {
            screen
                .panes()
                .filter(|(id, _)| !ConfigSession::owns_pane(*id))
        };
        for (id, pane) in panes() {
            if let Some(widget) = self.utilities.widget(id) {
                pane.widget.validate(&widget)?;
            } else {
                pane.widget.validate(&widgets.select(id))?;
            }
        }
        for (id, pane) in panes() {
            if let Some(mut widget) = self.utilities.widget(id) {
                pane.widget.configure(&mut widget)?;
            } else {
                pane.widget.configure(&mut widgets.select(id))?;
            }
        }
        Ok(())
    }

    /// Rebuild the active screen without a router. Check focus, key bindings
    /// and widget settings before changing the live screen. The second setup
    /// argument indicates whether a configuration path is available.
    /// For routed apps use [`ScreenSession::refresh_visits`] instead.
    pub fn reload_screen(
        &mut self,
        state: &mut ScreenSession,
        candidate: &Configuration,
        setup: impl FnOnce(&ResolvedScreen, bool) -> Result<ScreenSetup, String>,
        widgets: impl PaneWidgets,
    ) -> Result<(), String> {
        let has_path = self.runtime.path().is_some();
        state.refresh_screen(
            candidate,
            |screen| setup(screen, has_path),
            |screen| self.configure_widgets(screen, widgets),
        )
    }
}

/// Opt into live configuration by calling [`Self::poll_config`] from
/// [`ConfiguredApplication::on_tick`]. Errors are reported immediately.
/// Valid updates wait until the user leaves text input and theme preview.
///
/// The app stages any domain changes in [`Self::reconfigure`]. Myr owns
/// polling, pointer cancellation and publication. Keep the same widget
/// owners through publication so active gestures can finish.
pub trait Reloadable: ConfiguredApplication {
    /// Check application constraints before committing changes. On failure
    /// leave active settings and retained views untouched. Use
    /// [`AppSession::reload_screen`] or [`ScreenSession::refresh_visits`]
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

    /// Poll once, including while editing. Returns true when the UI should
    /// redraw after an update or diagnostic.
    fn poll_config(&mut self) -> bool {
        let result = {
            let mut controls = self.controls();
            let ready = !controls.context().mode.is_text();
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
