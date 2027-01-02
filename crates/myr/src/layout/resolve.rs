use super::*;
use crate::focus::{Kind, PaneId};
use ratatui::layout::Size;
use std::collections::BTreeMap;

#[cfg(feature = "layout-config")]
mod files;
#[cfg(feature = "layout-config")]
pub use files::ConfigFiles;

/// A pane registration linking a layout name to a runtime ID and widget settings.
#[derive(Clone, Debug)]
pub struct PaneSpec {
    /// Case-sensitive name used in declarations, with its source for diagnostics.
    pub name: Located<String>,
    /// Unique identity used to track this pane across layout changes.
    pub id: PaneId,
    /// The pane's interaction kind, which determines the focus modes it supports.
    pub kind: Kind,
    /// Outer pane dimensions, including its border and padding.
    pub minimum: Size,
    /// Default widget options and the decoder for their merged values.
    pub widget: WidgetSettings,
    /// Pane-wide application defaults applied before screen settings and user overrides.
    pub defaults: PanePatch,
}

fn framework_panes() -> [PaneSpec; 2] {
    [
        crate::theme::ThemePicker::spec(),
        crate::pane::PaneChooser::spec(),
    ]
    .map(|mut pane| {
        pane.name.source = Source::rust(format!("Myr framework pane {:?}", pane.name.value));
        pane
    })
}

impl PaneSpec {
    /// Use the ID as the case-sensitive layout name. The minimum includes
    /// borders and padding. The pane starts with no presentation overrides
    /// and accepts no widget settings until you call [`Self::with_settings`].
    ///
    /// For a different layout name or custom pane defaults, set [`Self::name`]
    /// or [`Self::defaults`] before building the catalog.
    pub fn new(id: PaneId, kind: Kind, minimum: Size) -> Self {
        Self {
            name: id.0.to_owned().into(),
            id,
            kind,
            minimum,
            widget: WidgetSettings::default(),
            defaults: PanePatch::default(),
        }
    }

    /// Register the widget's defaults and decoder without changing the pane's
    /// interaction kind. The application retains the widget itself.
    #[must_use]
    pub fn with_settings(mut self, settings: WidgetSettings) -> Self {
        self.widget = settings;
        self
    }

    fn reuses_framework_pane(&self, pane: &Self) -> bool {
        self.name.value == pane.name.value
            && self.id == pane.id
            && self.kind == pane.kind
            && self.minimum == pane.minimum
            && self.widget.is_empty_contract()
    }

    fn collision(&self, other: &Self) -> Error {
        Error::new(
            &self.name.source,
            format!(
                "Duplicate pane name or identity: {:?} ({:?}) conflicts with {:?} ({:?})",
                self.name.value, self.id, other.name.value, other.id
            ),
        )
        .related(&other.name.source)
    }
}

/// The panes available to layout declarations, each with a unique name and ID.
#[derive(Clone, Debug)]
pub struct PaneCatalog {
    panes: BTreeMap<String, PaneSpec>,
    screen_checks: Vec<ScreenCheck>,
}
type ScreenCheck = fn(&ResolvedScreen) -> Result<(), Error>;

impl PaneCatalog {
    /// Validate each screen against the widgets the host can supply. Checks
    /// run at resolution time, including on inactive screens and on reload.
    /// They receive no live state and are separate from portable tooling data.
    #[must_use]
    pub fn check_screens(mut self, check: fn(&ResolvedScreen) -> Result<(), Error>) -> Self {
        self.screen_checks.push(check);
        self
    }

    /// Register the app's panes together with Help and Commands, named after
    /// their IDs. All registrations pass through [`Self::new`] together.
    /// The screen layout still decides which panes are fixed or floating.
    ///
    /// ```
    /// use myr::{
    ///     focus::{Kind, PaneId}, layout::{PaneCatalog, PaneSpec}, render::Size,
    ///     text::TextSettings,
    /// };
    ///
    /// let notes = PaneId("notes");
    /// let catalog = PaneCatalog::with_utilities(
    ///     PaneId("help"), PaneId("commands"),
    ///     [PaneSpec::new(notes, Kind::Display, Size::new(24, 6))
    ///         .with_settings(TextSettings::default().layout_settings())],
    /// )?;
    /// assert_eq!(catalog.get("notes").unwrap().id, notes);
    /// assert!(catalog.get("help").is_some());
    /// # Ok::<(), myr::layout::Error>(())
    /// ```
    pub fn with_utilities(
        help: PaneId,
        commands: PaneId,
        panes: impl IntoIterator<Item = PaneSpec>,
    ) -> Result<Self, Error> {
        let utilities = crate::interaction::UtilityPanes::specs(help, commands);
        Self::new(panes.into_iter().chain(utilities).collect())
    }

    /// Reserve framework names and IDs here so both application constructors can
    /// add missing built-ins without introducing a second owner of either identity.
    pub fn new(panes: Vec<PaneSpec>) -> Result<Self, Error> {
        let mut result = Self {
            panes: BTreeMap::new(),
            screen_checks: Vec::new(),
        };
        let framework = framework_panes();
        let mut ids = BTreeMap::<PaneId, String>::new();
        for pane in panes {
            valid_name(&pane.name)?;
            if let Some(other) = framework
                .iter()
                .find(|other| pane.id == other.id || pane.name.value == other.name.value)
                && !pane.reuses_framework_pane(other)
            {
                return Err(pane.collision(other));
            }
            if let Some(other) = result
                .get(&pane.name.value)
                .or_else(|| ids.get(&pane.id).and_then(|name| result.get(name)))
            {
                return Err(pane.collision(other));
            }
            if pane.minimum.width == 0 || pane.minimum.height == 0 {
                return Err(Error::new(
                    &pane.name.source,
                    "Pane minimum dimensions must be positive",
                ));
            }
            ids.insert(pane.id, pane.name.value.clone());
            result.panes.insert(pane.name.value.clone(), pane);
        }
        Ok(result)
    }
    /// Look up a registered pane by its exact configuration name.
    pub fn get(&self, name: &str) -> Option<&PaneSpec> {
        self.panes.get(name)
    }
    /// Visit all registered panes in ascending name order.
    pub fn iter(&self) -> impl Iterator<Item = &PaneSpec> {
        self.panes.values()
    }
    /// Look up a registered pane by its runtime identity.
    pub fn by_id(&self, id: PaneId) -> Option<&PaneSpec> {
        self.panes.values().find(|pane| pane.id == id)
    }
}
pub use myr_layout::{Overrides, Preferences, ScreenOverride, ScreenPatch, ScreenSpec};
/// Application declarations over registered widget capabilities and defaults.
/// Screens here are complete definitions; settings-only inheritance belongs to user overrides.
#[derive(Clone, Debug)]
pub struct ApplicationDefinition {
    /// Defaults for the `app` block and a decoder for application-defined keys.
    pub settings: SettingsContract,
    /// Pane registrations shared by all screens, including the built-in pickers.
    pub panes: PaneCatalog,
    /// Base layouts, settings, and customization policy for each application screen.
    pub screens: Vec<ScreenSpec>,
}
impl ApplicationDefinition {
    /// Take ownership of the panes and screens, adding any missing built-in pickers.
    /// Custom app settings accept arbitrary keys by default. `resolve` validates the screens.
    pub fn new(mut panes: PaneCatalog, screens: Vec<ScreenSpec>) -> Self {
        panes.include_framework();
        Self {
            panes,
            screens,
            settings: SettingsContract::open(Options::default()),
        }
    }
    /// Contract defaults precede embedded application declarations.
    pub fn with_app_settings(mut self, mut contract: SettingsContract) -> Self {
        contract
            .defaults
            .overlay(&self.settings.defaults, Layer::Application);
        self.settings = contract;
        self
    }

    /// Build application defaults from declarations and a copy of the pane catalog.
    /// Unknown top-level pane overrides and screens without layouts are errors.
    /// Call `resolve` to validate pane references and decode settings.
    pub fn from_declarations(
        catalog: &PaneCatalog,
        declarations: &Overrides,
    ) -> Result<Self, Error> {
        let mut panes = catalog.clone();
        panes.include_framework();
        let model =
            myr_layout::ApplicationDefinition::from_declarations(&panes.model()?, declarations)?;
        for pane in panes.panes.values_mut() {
            pane.defaults = model.panes.get(&pane.name.value).unwrap().defaults.clone();
        }
        let screens = model.screens;
        Ok(Self {
            panes,
            screens,
            settings: SettingsContract::open(model.settings),
        })
    }
    /// Export defaults and registered [catalog settings](SettingsContract::with_catalog_settings)
    /// for language tools. This never invokes app or widget decoders or host I/O.
    #[cfg(feature = "layout-config")]
    pub fn tooling_catalog(
        &self,
        name: impl Into<String>,
    ) -> Result<myr_language::catalog::Catalog, Error> {
        let mut catalog = myr_language::catalog::Catalog::new(
            name,
            &myr_layout::ApplicationDefinition {
                settings: self.settings.defaults.clone(),
                panes: self.panes.model()?,
                screens: self.screens.clone(),
            },
        );
        catalog
            .app_settings
            .clone_from(&self.settings.catalog_settings);
        for pane in &mut catalog.panes {
            let source = self
                .panes
                .get(&pane.definition.name.value)
                .expect("Catalog built from these pane registrations");
            pane.settings.clone_from(&source.widget.catalog_settings);
        }
        Ok(catalog)
    }
    /// Merge user overrides, load the selected theme, and decode app and widget settings.
    /// An error on any screen, even for a hidden pane, rejects the whole configuration.
    pub fn resolve(&self, user: &Overrides) -> Result<Configuration, Error> {
        self.resolve_with_preferences(&Preferences::default(), user)
    }
    /// Apply shared preferences before the app's user overrides. Neither layer is persisted.
    pub fn resolve_with_preferences(
        &self,
        preferences: &Preferences,
        user: &Overrides,
    ) -> Result<Configuration, Error> {
        resolve_with_settings(
            &self.panes,
            &self.screens,
            &self.settings,
            preferences,
            user,
        )
    }
}

/// A validated screen layout and the settings for every registered pane on that screen.
#[derive(Clone, Debug)]
pub struct ResolvedScreen {
    name: String,
    title: Setting<String>,
    back_to_parent: Setting<bool>,
    layout: Layout,
    layout_source: Source,
    floating_source: Option<Source>,
    panes: BTreeMap<PaneId, PaneSettings>,
}
impl ResolvedScreen {
    /// The case-sensitive name used to match a route to this screen.
    pub fn name(&self) -> &str {
        &self.name
    }
    /// The display title and its source. The title defaults to the screen name.
    pub fn title(&self) -> &Setting<String> {
        &self.title
    }
    /// Whether `Escape` can request the logical parent in `escapeEnter` and `shiftHjkl`.
    /// Defaults to `true` and leaves the `hl` profile's `h` binding unchanged.
    pub fn back_to_parent(&self) -> &Setting<bool> {
        &self.back_to_parent
    }
    /// Borrow the grids and floating pane targets for this screen.
    pub fn layout(&self) -> &Layout {
        &self.layout
    }
    /// Location of the effective default grid, useful for reporting layout errors.
    pub fn layout_source(&self) -> &Source {
        &self.layout_source
    }
    /// Reject a screen missing a focusable destination, such as a save prompt.
    /// Members of other grid variants remain reachable as floats. This check
    /// is independent of temporary availability set by the host.
    pub fn require_focus(&self, ids: impl IntoIterator<Item = PaneId>) -> Result<(), Error> {
        for id in ids {
            if !self.layout.is_focusable(id) {
                let source = match (self.layout.target(id), self.pane(id)) {
                    (Some(_), Some(settings)) => &settings.focusable.source,
                    _ => self.floating_source.as_ref().unwrap_or(&self.layout_source),
                };
                return Err(Error::new(
                    source,
                    format!(
                        "Screen {:?} needs a focusable {:?} pane in a grid or floating list",
                        self.name, id.0
                    ),
                ));
            }
        }
        Ok(())
    }
    /// Reject placements for widgets this screen cannot supply. Include
    /// application utilities such as Help and Commands in the allowed IDs.
    /// Myr's built-in pickers remain available. Omitted widgets retain settings.
    pub fn allow_only(&self, ids: &[PaneId]) -> Result<(), Error> {
        for target in self.layout.members() {
            if !ids.contains(&target.id)
                && !matches!(target.id, crate::theme::THEMES | crate::pane::PANE_CHOOSER)
            {
                let source = self
                    .floating_source
                    .as_ref()
                    .filter(|_| self.layout.floating().any(|pane| pane.id == target.id))
                    .unwrap_or(&self.layout_source);
                return Err(Error::new(
                    source,
                    format!(
                        "Screen {:?} does not support pane {:?}",
                        self.name, target.id.0
                    ),
                ));
            }
        }
        Ok(())
    }
    /// Settings for every pane in the catalog, even if only another screen uses it.
    pub fn registered_settings(&self) -> impl Iterator<Item = (PaneId, &PaneSettings)> + Clone {
        self.panes.iter().map(|(id, settings)| (*id, settings))
    }

    /// Settings for this screen's grids, responsive variants and closed floats.
    /// For the fixed panes visible at one size use `screen.layout().select(size).panes()`.
    pub fn screen_settings(&self) -> impl Iterator<Item = (PaneId, &PaneSettings)> + Clone {
        self.layout
            .members()
            .map(|target| (target.id, &self.panes[&target.id]))
    }

    /// Alias for [`Self::registered_settings`]. Includes panes outside this screen.
    pub fn panes(&self) -> impl Iterator<Item = (PaneId, &PaneSettings)> {
        self.registered_settings()
    }
    /// Borrow settings by pane ID, including for panes absent from the layout.
    /// Returns `None` for an unregistered ID.
    pub fn pane(&self, id: PaneId) -> Option<&PaneSettings> {
        self.panes.get(&id)
    }
}
/// Application-wide settings after merging defaults and user overrides.
#[derive(Clone, Debug)]
pub struct AppSettings {
    /// Resolved colors for the selected theme, including any palette loaded from a file.
    pub theme: Setting<crate::theme::Palette>,
    /// Name of the selected built-in or custom theme. Defaults to `terminal`.
    pub theme_name: Setting<String>,
    /// Validated screen name for the first visit. `None` leaves the choice to the host.
    pub start_screen: Setting<Option<String>>,
    /// Whether the application enables an overlay behind floats by default.
    pub floating_overlay: Setting<bool>,
    /// Explicit RGBA tint, if supplied instead of the theme's dim effect.
    pub floating_tint: Option<[u8; 4]>,
    /// Requested rendering backend. The terminal may require a text fallback.
    pub graphics: Setting<myr_layout::GraphicsPreference>,
    /// How panes and the surrounding screen are framed.
    pub style: Setting<crate::theme::InterfaceStyle>,
    /// Fill for the space around panes.
    pub background: Setting<crate::theme::Background>,
    /// The optional background path and the file that declared it.
    pub background_image: Setting<Option<String>>,
    /// Keyboard navigation profile, defaulting to `shiftHjkl`.
    pub navigation_keys: Setting<myr_layout::NavigationKeys>,
    /// Application-defined options and their decoded value, with Myr's reserved keys removed.
    pub custom: ResolvedSettings,
}
/// A complete set of resolved application settings and screens ready for the host to apply.
#[derive(Clone, Debug)]
pub struct Configuration {
    pub(super) theme_definitions: Options,
    #[cfg(all(feature = "kitty", feature = "layout-config"))]
    pub(super) wallpaper: Option<crate::graphics::Wallpaper>,
    app: AppSettings,
    screens: BTreeMap<String, ResolvedScreen>,
}
impl Configuration {
    #[cfg(feature = "layout-config")]
    pub(super) fn set_theme(&mut self, selection: &crate::theme::ThemeSelection) {
        self.app.theme_name = Setting::default(selection.name.clone());
        self.app.theme = Setting::default(selection.theme.palette());
    }
    #[cfg(feature = "layout-config")]
    pub(crate) fn set_navigation_keys(&mut self, keys: myr_layout::NavigationKeys) {
        self.app.navigation_keys = Setting::default(keys);
    }
    /// Borrow settings shared by all screens in this configuration.
    pub fn app(&self) -> &AppSettings {
        &self.app
    }
    /// Build a theme from the selected palette. Pass `false` for monochrome rendering.
    pub fn theme(&self, color: bool) -> crate::theme::Theme {
        crate::theme::Theme::from_palette(self.app.theme.value, color)
            .with_interface_style(self.app.style.value)
            .with_background(self.app.background.value)
    }
    /// Load choices when opening the picker. An invalid custom file stays visible as an error entry.
    pub fn theme_choices(&self, color: bool) -> Vec<crate::theme::ThemeChoice> {
        use crate::theme::{Theme, ThemeChoice};
        let mut choices = ThemeChoice::builtins(color);
        for (name, definition) in self
            .theme_definitions
            .fields()
            .expect("Validated theme definitions")
        {
            let source = myr_layout::theme::ThemeSource::from_options(definition);
            let description = if definition.optional("file").is_some() {
                "Custom · JSON5 file"
            } else {
                "Custom palette"
            };
            choices.push(ThemeChoice {
                name: name.clone(),
                description: description.into(),
                theme: source
                    .and_then(|source| crate::theme::load_source(&source))
                    .map(|palette| Theme::from_palette(palette, color)),
            });
        }
        choices
    }
    /// Select only when creating the first visit; reloading must not navigate.
    pub fn start_screen(&self) -> Option<&ResolvedScreen> {
        self.app
            .start_screen
            .value
            .as_deref()
            .and_then(|name| self.screen(name))
    }

    /// Look up a screen by its exact name, returning `None` if it was never declared.
    pub fn screen(&self, name: &str) -> Option<&ResolvedScreen> {
        self.screens.get(name)
    }
    /// Visit all resolved screens in ascending name order.
    pub fn screens(&self) -> impl Iterator<Item = &ResolvedScreen> {
        self.screens.values()
    }
}

impl PaneCatalog {
    fn include_framework(&mut self) {
        for pane in framework_panes() {
            self.panes.entry(pane.name.value.clone()).or_insert(pane);
        }
    }
    /// Copy pane names, minimum sizes, and defaults into a catalog for layout tools.
    /// Returns an error if the shared model rejects a name or minimum size.
    pub fn model(&self) -> Result<myr_layout::PaneCatalog, Error> {
        myr_layout::PaneCatalog::new(
            self.iter()
                .map(|pane| myr_layout::PaneSpec {
                    name: pane.name.clone(),
                    minimum: myr_layout::Size::new(pane.minimum.width, pane.minimum.height),
                    widget: pane.widget.defaults.clone(),
                    defaults: pane.defaults.clone(),
                })
                .collect(),
        )
    }
}

/// Apply `user` overrides to the supplied screens using exactly the panes in `catalog`.
/// Custom app settings accept arbitrary keys. Invalid layouts, theme loading failures,
/// and widget decode errors reject the configuration. Use `ApplicationDefinition::resolve`
/// to include app defaults and a custom decoder.
pub fn resolve(
    catalog: &PaneCatalog,
    applications: &[ScreenSpec],
    user: &Overrides,
) -> Result<Configuration, Error> {
    resolve_with_settings(
        catalog,
        applications,
        &SettingsContract::open(Options::default()),
        &Preferences::default(),
        user,
    )
}
fn resolve_with_settings(
    catalog: &PaneCatalog,
    applications: &[ScreenSpec],
    contract: &SettingsContract,
    preferences: &Preferences,
    user: &Overrides,
) -> Result<Configuration, Error> {
    let model = myr_layout::resolve_with_preferences(
        &catalog.model()?,
        applications,
        &contract.defaults,
        preferences,
        user,
    )?;
    let palette = crate::theme::load_source(&model.app().theme.source)?;
    let app = AppSettings {
        theme: Setting {
            value: palette,
            source: model.app().theme.name.source.clone(),
            layer: model.app().theme.name.layer,
        },
        theme_name: model.app().theme.name.clone(),
        start_screen: model.app().start_screen.clone(),
        floating_overlay: model.app().floating_overlay.clone(),
        floating_tint: model.app().floating_tint,
        navigation_keys: model.app().navigation_keys.clone(),
        graphics: model.app().graphics.clone(),
        style: model.app().style.clone(),
        background: model.app().background.clone(),
        background_image: model.app().background_image.clone(),
        custom: contract.resolve(model.app().custom.clone())?,
    };
    let mut screens = BTreeMap::new();
    for screen in model.screens() {
        let mut panes = BTreeMap::new();
        for pane in catalog.iter() {
            let values = screen.pane(&pane.name.value).unwrap();
            panes.insert(
                pane.id,
                PaneSettings {
                    title: values.title.clone(),
                    border: values.border.clone(),
                    focusable: values.focusable.clone(),
                    floating: FloatingSettings(values.floating.clone()),
                    widget: pane.widget.resolve(values.widget.clone())?,
                },
            );
        }
        let resolved = ResolvedScreen {
            name: screen.name().to_owned(),
            title: screen.title().clone(),
            back_to_parent: screen.back_to_parent().clone(),
            layout: Layout::bind(screen.layout(), &screen.floating().value, catalog, &panes),
            layout_source: screen.layout_source().clone(),
            floating_source: (screen.floating().layer == Layer::UserScreen)
                .then(|| screen.floating().source.clone()),
            panes,
        };
        for check in &catalog.screen_checks {
            check(&resolved)?;
        }
        screens.insert(screen.name().to_owned(), resolved);
    }
    Ok(Configuration {
        #[cfg(all(feature = "kitty", feature = "layout-config"))]
        wallpaper: crate::graphics::Wallpaper::setting(&app.background_image)
            .as_ref()
            .map(crate::graphics::Wallpaper::load)
            .transpose()?,
        screens,
        app,
        theme_definitions: model.app().theme.definitions.clone(),
    })
}
