use super::{AppSession, ConfiguredApplication};
use crate::focus::PaneId;
use crate::interaction::UtilityPanes;
use crate::layout::{
    self, ConfigSession, Configuration, PaneSettings, PaneWidgets, ResolvedScreen, ScreenSession,
    ScreenSetup,
};
use crate::{Widget, event::WidgetEvent, interaction::InputDispatcher};
use std::time::Instant;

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

    /// Validate the screen and [retained widgets](PaneWidgets::configure_when_omitted) before
    /// applying any settings. Myr supplies its own utility widgets.
    /// Return the same widget type for both passes.
    pub fn configure(self, widgets: impl PaneWidgets) -> Result<(), layout::Error> {
        self.bind(widgets, None, None).map(drop)
    }

    fn bind<W: PaneWidgets>(
        self,
        widgets: W,
        active_float: Option<PaneId>,
        gesture: Option<(&ResolvedScreen, &mut InputDispatcher)>,
    ) -> Result<Option<W::Message>, layout::Error> {
        let Self { utilities, screen } = self;
        let mut settings: Vec<_> = screen.screen_settings().collect();
        for (id, pane) in screen.registered_settings() {
            if screen.layout().target(id).is_none()
                && !ConfigSession::owns_pane(id)
                && ((active_float == Some(id) && screen.layout().retains_float(id))
                    || (!utilities.owns(id) && widgets.configure_when_omitted(id)))
            {
                settings.push((id, pane));
            }
        }
        configure_widgets(
            utilities,
            screen,
            settings.iter().copied(),
            widgets,
            gesture,
        )
    }
}

fn configure_widgets<'a, W: PaneWidgets>(
    utilities: &mut UtilityPanes,
    screen: &'a ResolvedScreen,
    settings: impl Iterator<Item = (PaneId, &'a PaneSettings)> + Clone,
    mut widgets: W,
    gesture: Option<(&ResolvedScreen, &mut InputDispatcher)>,
) -> Result<Option<W::Message>, layout::Error> {
    let panes = settings.filter(|(id, _)| !ConfigSession::owns_pane(*id));
    for (id, pane) in panes.clone() {
        if let Some(widget) = utilities.widget(id) {
            pane.widget.validate(&widget)
        } else {
            pane.widget.validate(&widgets.select(id))
        }
        .map_err(|error| screen.widget_error(id, error))?;
    }

    // Cancel against the old settings. Deliver any resulting intent only
    // after the application can observe a coherent screen and configuration.
    let mut message = None;
    if let Some((old, input)) = gesture
        && let Some((pane, button)) = input.captured_pointer()
    {
        if !utilities.owns(pane) && !ConfigSession::owns_pane(pane) {
            let mut widget = old.select_widget(pane, &mut widgets)?;
            message = widget
                .event(WidgetEvent::PointerCancelled(button), Instant::now())
                .message();
        }
        input.take_pointer_capture();
    }

    for (id, pane) in panes {
        if let Some(mut widget) = utilities.widget(id) {
            widget.apply_validated(&pane.widget);
        } else {
            widgets.select(id).apply_validated(&pane.widget);
        }
    }
    Ok(message)
}

impl AppSession {
    /// Validate the settings of every registered pane before applying any.
    /// This explicitly configures the entire catalog. For automatic startup,
    /// navigation and reload, use [`PaneWidgets::configure_when_omitted`] instead.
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
            None,
        )
        .map(drop)
    }

    /// Switch a standalone session to a named screen using the setup registered
    /// at startup. Pass `None` to use its initial focus or `Some(pane)` to override it.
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
        preferred: Option<PaneId>,
        widgets: impl PaneWidgets,
    ) -> Result<(), String> {
        self.switch_using(
            state,
            name,
            |state, screen, has_path| {
                let make = state.rebuild.as_ref().ok_or(
                    "Use AppSession::start for managed screen setup or call switch_screen_with",
                )?;
                let mut setup = make(&(), screen, has_path)?;
                if let Some(id) = preferred {
                    setup.initial_focus = Some(id);
                }
                Ok(setup)
            },
            widgets,
        )
    }

    /// Supply one-off setup for a manually constructed standalone session.
    /// This does not change the setup registered for configuration reloads.
    pub fn switch_screen_with(
        &mut self,
        state: &mut ScreenSession,
        name: &str,
        setup: impl FnOnce(&ResolvedScreen, bool) -> Result<ScreenSetup, String>,
        widgets: impl PaneWidgets,
    ) -> Result<(), String> {
        self.switch_using(state, name, |_, screen, path| setup(screen, path), widgets)
    }

    fn switch_using(
        &mut self,
        state: &mut ScreenSession,
        name: &str,
        setup: impl FnOnce(&ScreenSession, &ResolvedScreen, bool) -> Result<ScreenSetup, String>,
        widgets: impl PaneWidgets,
    ) -> Result<(), String> {
        let screen = self
            .runtime
            .configuration()
            .screen(name)
            .ok_or_else(|| format!("Missing configured screen: {name}"))?;
        let previous = self.active_pane(state);
        let source = state.focus.origin(previous);
        state.switch_screen(
            screen,
            |state| setup(state, screen, self.runtime.path().is_some()),
            || VisitWidgets::new(&mut self.utilities, screen).configure(widgets),
        )?;
        let initial = state.focus.context().pane;
        self.host.close(&mut state.focus);
        let from = if previous == initial {
            source
        } else {
            Some(previous)
        };
        self.host.open_from(
            initial,
            screen.layout(),
            self.size(),
            &mut state.focus,
            from,
        );
        self.utilities.reset_origin(initial);
        Ok(())
    }
}

pub(super) fn initialize(app: &mut impl ConfiguredApplication) -> std::io::Result<()> {
    if !app.session().initialized {
        let controls = app.controls();
        VisitWidgets::new(controls.utilities, controls.screen)
            .configure(controls.widgets)
            .map_err(std::io::Error::other)?;
    }
    let (ui, _) = app.state();
    ui.initialized = true;
    if let Some(error) = ui.runtime.take_error() {
        app.on_config_error(error);
    }
    Ok(())
}

pub(super) fn apply<A: ConfiguredApplication>(
    app: &mut A,
    candidate: Configuration,
) -> Result<(), layout::Error> {
    let update = app.prepare_config(&candidate)?;
    let (ui, state) = app.state();
    let name = state.screen().name();
    let screen = candidate.screen(name).ok_or_else(|| {
        layout::Error::new(
            state.screen().layout_source(),
            format!("Missing configured screen: {name}"),
        )
    })?;
    let prepared = state
        .prepare_reload(screen, ui.runtime.path().is_some())
        .map_err(|message| layout::Error::new(screen.layout_source(), message))?;
    let message = {
        let controls = app.controls();
        VisitWidgets::new(controls.utilities, screen).bind(
            controls.widgets,
            controls.host.floating(),
            Some((controls.screen, controls.input)),
        )?
    };

    let (ui, state) = app.state();
    state.install_reload(screen, prepared);
    ui.runtime.publish(candidate);
    ui.initialized = true;
    update(app);
    app.on_config_applied();
    if let Some(message) = message {
        app.message(message);
    }
    Ok(())
}

pub(super) fn poll(app: &mut impl ConfiguredApplication) -> bool {
    let changes = app.state().0.runtime.collect_changes();
    let result = match changes {
        Err(error) => Err(error),
        Ok(true) if app.ready_for_config() => {
            let mut controls = app.controls();
            if controls.context().mode.is_text() {
                return false;
            }
            let Some(candidate) = controls.runtime.take_pending() else {
                return false;
            };
            drop(controls);
            apply(app, candidate)
        }
        _ => return false,
    };
    if let Err(error) = result {
        app.on_config_error(error);
    }
    true
}
