use super::AppSession;
use crate::{
    focus::PaneId,
    layout::{
        ApplicationDefinition, ConfigRuntime, Configuration, Error, ResolvedScreen, ScreenSession,
        ScreenSetup, Source,
    },
    screen::{Route, Router},
};
use std::path::PathBuf;

impl AppSession {
    /// Start a configured application without a router. Load the optional user
    /// file with [`ConfigRuntime::watched`] and use the configured `startScreen`
    /// or the only screen in the layout. Multiple screens need an explicit choice.
    ///
    /// Pass the same setup function to [`Self::reload_screen`]. Its second
    /// argument says whether the app has a configuration path, even if the
    /// file does not exist yet. The resolved focus is the initial Help and
    /// Commands return target.
    ///
    /// Pass the constructed app to [`super::run_configured`] to apply widget
    /// settings, report rejected overrides and watch for changes. In tests or
    /// a custom loop, call [`super::Reloadable::apply_initial_config`] once
    /// before drawing. Hosts without live reload can use [`Self::configure_widgets`]
    /// and [`ConfigRuntime::take_error`] directly.
    ///
    /// ```
    /// use myr::{
    ///     actions::ActionCatalog,
    ///     focus::{Kind, PaneId},
    ///     layout::{self, PaneCatalog, PaneSpec, ScreenSetup},
    ///     render::Size,
    ///     terminal::AppSession,
    /// };
    ///
    /// const NOTES: PaneId = PaneId("notes");
    /// const HELP: PaneId = PaneId("help");
    /// const COMMANDS: PaneId = PaneId("commands");
    /// let notes = PaneSpec::new(NOTES, Kind::Display, Size::new(24, 6));
    /// let panes = PaneCatalog::with_utilities(HELP, COMMANDS, [notes])?;
    /// let source = "screen home { floating: ['help', 'commands'] } [notes]";
    /// let definition = layout::parse("app.myr", source)?.application(&panes)?;
    /// let (ui, screens) = AppSession::start(definition, None, HELP, COMMANDS, |_, has_path| {
    ///     ScreenSetup::standard(ActionCatalog::configured(has_path))
    /// })?;
    /// assert_eq!(screens.screen.name(), "home");
    /// assert_eq!(ui.utilities.origin(), NOTES);
    /// # Ok::<(), myr::layout::Error>(())
    /// ```
    pub fn start(
        definition: ApplicationDefinition,
        path: Option<PathBuf>,
        help: PaneId,
        commands: PaneId,
        setup: impl FnOnce(&ResolvedScreen, bool) -> Result<ScreenSetup, String>,
    ) -> Result<(Self, ScreenSession), Error> {
        let runtime = ConfigRuntime::watched(definition, path)?;
        Self::start_with_runtime(runtime, help, commands, setup)
    }

    /// Start with a runtime you already loaded, for example to disable watching
    /// or set a custom editor. Uses the same screen and focus rules as [`Self::start`].
    /// For an app with navigation history, use [`Self::start_with_router`].
    pub fn start_with_runtime(
        runtime: ConfigRuntime,
        help: PaneId,
        commands: PaneId,
        setup: impl FnOnce(&ResolvedScreen, bool) -> Result<ScreenSetup, String>,
    ) -> Result<(Self, ScreenSession), Error> {
        let screen = initial_screen(runtime.configuration())?;
        let screens = setup(screen, runtime.path().is_some())
            .and_then(|setup| ScreenSession::standalone(screen, setup))
            .map_err(|message| Error::new(screen.layout_source(), message))?;
        Self::with_screen(runtime, help, commands, screens)
    }

    /// Start on the current visit of an app-owned [`Router`]. Choose the route
    /// before calling this method, taking `app.startScreen` into account if
    /// appropriate. The visit's state and both directions of history stay intact.
    ///
    /// `setup` receives the route, its resolved screen and whether the runtime
    /// has a configuration path. The resolved focus becomes the initial return
    /// target for Help and Commands. Use [`super::run_configured`] to apply
    /// the first visit's settings, then [`Self::navigate`] with the same router
    /// to bind widgets and restore focus across visits.
    pub fn start_with_router<R: Route, S>(
        runtime: ConfigRuntime,
        router: &Router<R, S>,
        help: PaneId,
        commands: PaneId,
        setup: impl FnOnce(&R, &ResolvedScreen, bool) -> Result<ScreenSetup, String>,
    ) -> Result<(Self, ScreenSession), Error> {
        let config = runtime.configuration();
        let screens = ScreenSession::new(router, config, |route, screen| {
            setup(route, screen, runtime.path().is_some())
        })
        .map_err(|message| {
            let name = router.current().route().screen_id().0;
            match config.screen(name) {
                Some(screen) => Error::new(screen.layout_source(), message),
                None => Error::new(&Source::rust(name), message),
            }
        })?;
        Self::with_screen(runtime, help, commands, screens)
    }

    fn with_screen(
        runtime: ConfigRuntime,
        help: PaneId,
        commands: PaneId,
        screens: ScreenSession,
    ) -> Result<(Self, ScreenSession), Error> {
        let origin = screens.focus.context().pane;
        let ui = Self::new(runtime, help, commands, origin)
            .map_err(|message| Error::new(&Source::rust("AppSession"), message))?;
        Ok((ui, screens))
    }
}

fn initial_screen(config: &Configuration) -> Result<&ResolvedScreen, Error> {
    if let Some(screen) = config.start_screen() {
        return Ok(screen);
    }
    let mut screens = config.screens();
    let source = &config.app().start_screen.source;
    match (screens.next(), screens.next()) {
        (Some(screen), None) => Ok(screen),
        (None, _) => Err(Error::new(source, "Declare a screen to start the app")),
        _ => Err(Error::new(
            source,
            "Set app.startScreen to choose the initial screen",
        )),
    }
}
