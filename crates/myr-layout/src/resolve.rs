use super::*;
use std::collections::{BTreeMap, BTreeSet};

/// A pane the application makes available to screens by name.
#[derive(Clone, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct PaneSpec {
    /// Case-sensitive name used in grids, floating lists, and pane overrides.
    pub name: Located<String>,
    /// Outer pane dimensions, including its border and padding.
    pub minimum: Size,
    /// Base widget options, applied before `defaults.widget`. Any JSON5 value is valid.
    /// During resolution an empty widget object in a pane patch means no widget override.
    pub widget: Options,
    /// Application defaults shared by all screens that use this pane.
    pub defaults: PanePatch,
}

/// The registered panes that layouts and settings can reference.
#[derive(Clone, Debug)]
pub struct PaneCatalog {
    panes: BTreeMap<String, PaneSpec>,
}
impl PaneCatalog {
    /// Takes ownership of the panes and indexes them by name. Errors point to the
    /// pane name if it is invalid or repeated, or if either minimum dimension is zero.
    pub fn new(panes: Vec<PaneSpec>) -> Result<Self, Error> {
        let mut result = Self {
            panes: BTreeMap::new(),
        };
        for pane in panes {
            valid_name(&pane.name)?;
            if result.panes.contains_key(&pane.name.value) {
                return Err(Error::new(
                    &pane.name.source,
                    "Duplicate pane name or identity",
                ));
            }
            if pane.minimum.width == 0 || pane.minimum.height == 0 {
                return Err(Error::new(
                    &pane.name.source,
                    "Pane minimum dimensions must be positive",
                ));
            }
            result.panes.insert(pane.name.value.clone(), pane);
        }
        Ok(result)
    }
    /// Looks up a pane by exact name, returning `None` for an unregistered name.
    pub fn get(&self, name: &str) -> Option<&PaneSpec> {
        self.panes.get(name)
    }
    /// Borrows all pane definitions in ascending name order.
    pub fn iter(&self) -> impl Iterator<Item = &PaneSpec> {
        self.panes.values()
    }
}
/// Screen settings that can be overridden independently of the layout.
#[derive(Clone, Debug, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ScreenPatch {
    /// Whether Escape may request the parent screen in `escapeEnter` and `shiftHjkl`.
    pub back_to_parent: Option<Located<bool>>,
    /// Display title for this screen. Control characters are invalid.
    pub title: Option<Located<String>>,
    /// Settings for this screen keyed by registered pane name.
    pub panes: BTreeMap<String, PanePatch>,
    /// Replaces the floating list. Use `None` to inherit or an empty list to clear.
    /// Each name carries its own location for reporting conflicts.
    #[cfg_attr(feature = "serde", serde(default))]
    pub floating: Option<Located<Vec<Located<String>>>>,
}
/// An application screen with a complete layout and a policy for user overrides.
#[derive(Clone, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ScreenSpec {
    /// Case-sensitive name used by screen overrides and `startScreen`.
    pub name: Located<String>,
    /// Screen defaults, including any changes to shared pane settings.
    pub settings: ScreenPatch,
    /// Default grid and ordered alternatives for different terminal sizes.
    pub layout: LayoutSpec,
    /// Application policy; configuration cannot override it.
    pub customizable: bool,
}
impl ScreenSpec {
    /// Replaces the floating list with a copy of `panes` and returns the screen.
    /// Resolution rejects unknown names, duplicates, and panes used in any of
    /// this screen's grids.
    pub fn with_floating(mut self, panes: &[&str]) -> Self {
        self.settings.floating = Some(
            panes
                .iter()
                .map(|name| (*name).to_owned().into())
                .collect::<Vec<_>>()
                .into(),
        );
        self
    }
    /// Creates a customizable screen with the given layout and no explicit settings.
    pub fn new(name: impl Into<String>, layout: LayoutSpec) -> Self {
        Self {
            name: name.into().into(),
            settings: ScreenPatch::default(),
            layout,
            customizable: true,
        }
    }
}
/// A screen declaration with an optional replacement layout.
#[derive(Clone, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ScreenOverride {
    /// Exact name of the screen to customize or add.
    pub name: Located<String>,
    /// Settings to apply even when the layout is inherited.
    pub settings: ScreenPatch,
    /// Replaces the default grid and all variants. `None` inherits an existing
    /// application layout and is invalid for a new screen.
    pub layout: Option<LayoutSpec>,
}
/// App, pane, and screen declarations from a single configuration layer.
#[derive(Clone, Debug, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Overrides {
    /// App-wide options, including framework settings and application-defined values.
    pub app: Option<Located<Options>>,
    /// Shared pane settings keyed by registered name. User patches apply only
    /// on customizable screens.
    pub panes: BTreeMap<String, Located<PanePatch>>,
    /// Screen declarations with unique names within this layer.
    pub screens: Vec<ScreenOverride>,
}
/// Application declarations over registered widget capabilities and defaults.
/// Screens here are complete definitions; settings-only inheritance belongs to user overrides.
#[derive(Clone, Debug)]
pub struct ApplicationDefinition {
    /// App-wide defaults for framework and application-defined options.
    pub settings: Options,
    /// Registered panes and their defaults, including panes omitted from every grid.
    pub panes: PaneCatalog,
    /// Application screens that users can supplement with their own definitions.
    pub screens: Vec<ScreenSpec>,
}
impl ApplicationDefinition {
    /// Stores the catalog and screens with empty app options. Resolution validates
    /// the screens.
    pub fn new(panes: PaneCatalog, screens: Vec<ScreenSpec>) -> Self {
        Self {
            panes,
            screens,
            settings: Options::default(),
        }
    }

    /// Applies pane defaults to a copy of `catalog` and creates a customizable
    /// screen for each declaration.
    ///
    /// Returns an error for an unknown top-level pane name or a screen without a
    /// layout. Resolution checks the grids and screen settings.
    pub fn from_declarations(
        catalog: &PaneCatalog,
        declarations: &Overrides,
    ) -> Result<Self, Error> {
        let mut panes = catalog.clone();
        for (name, patch) in &declarations.panes {
            let pane = panes
                .panes
                .get_mut(name)
                .ok_or_else(|| Error::new(&patch.source, format!("Unknown pane {name:?}")))?;
            pane.defaults.overlay(&patch.value);
        }
        let screens = declarations
            .screens
            .iter()
            .map(|screen| {
                let layout = screen.layout.clone().ok_or_else(|| {
                    Error::new(&screen.name.source, "Application screens require a layout")
                })?;
                Ok(ScreenSpec {
                    name: screen.name.clone(),
                    settings: screen.settings.clone(),
                    layout,
                    customizable: true,
                })
            })
            .collect::<Result<Vec<_>, Error>>()?;
        Ok(Self {
            panes,
            screens,
            settings: declarations
                .app
                .as_ref()
                .map(|a| a.value.clone())
                .unwrap_or_default(),
        })
    }
    /// Merges `user` with this definition and returns the complete configuration
    /// or the first error with its source location. Pass `Overrides::default()`
    /// to resolve the application defaults alone.
    pub fn resolve(&self, user: &Overrides) -> Result<Configuration, Error> {
        resolve_with_settings(&self.panes, &self.screens, &self.settings, user)
    }
}

/// A validated screen layout with effective settings for every registered pane.
#[derive(Clone, Debug)]
pub struct ResolvedScreen {
    name: String,
    title: Setting<String>,
    layout: Layout,
    layout_source: Source,
    floating: Setting<Vec<String>>,
    back_to_parent: Setting<bool>,
    panes: BTreeMap<String, PaneSettings>,
}
impl ResolvedScreen {
    /// Returns the name used to look up this screen, even if its title changes.
    pub fn name(&self) -> &str {
        &self.name
    }
    /// Returns the display title and its origin. The title defaults to the screen name.
    pub fn title(&self) -> &Setting<String> {
        &self.title
    }
    /// Borrows the effective default grid and its ordered terminal-size variants.
    pub fn layout(&self) -> &Layout {
        &self.layout
    }
    /// Returns the source of the effective default grid, including when inherited.
    pub fn layout_source(&self) -> &Source {
        &self.layout_source
    }
    /// Returns whether Escape may request the parent in `escapeEnter` and `shiftHjkl`.
    /// The default is `true`.
    pub fn back_to_parent(&self) -> &Setting<bool> {
        &self.back_to_parent
    }
    /// Returns floating pane names in declaration order, or an empty list by default.
    /// The setting retains the source of the whole list. Individual name locations
    /// are available on `ScreenPatch::floating` before resolution.
    pub fn floating(&self) -> &Setting<Vec<String>> {
        &self.floating
    }
    /// Looks up settings even for panes absent from this screen. Returns `None`
    /// if the exact name is missing from the catalog.
    pub fn pane(&self, name: &str) -> Option<&PaneSettings> {
        self.panes.get(name)
    }
}
/// App settings and screens resolved together before widget-specific decoding.
#[derive(Clone, Debug)]
pub struct Configuration {
    app: AppSettings,
    screens: BTreeMap<String, ResolvedScreen>,
}
impl Configuration {
    /// Borrows the effective framework settings and custom app options.
    pub fn app(&self) -> &AppSettings {
        &self.app
    }
    /// Finds an application or user-defined screen by exact name, or returns `None`.
    pub fn screen(&self, name: &str) -> Option<&ResolvedScreen> {
        self.screens.get(name)
    }
    /// Borrows all resolved screens in ascending name order.
    pub fn screens(&self) -> impl Iterator<Item = &ResolvedScreen> {
        self.screens.values()
    }
}

/// Resolve complete effective screens before publishing a new configuration.
/// This is the single precedence policy: app pane < app screen < user pane < user screen.
pub fn resolve(
    catalog: &PaneCatalog,
    applications: &[ScreenSpec],
    user: &Overrides,
) -> Result<Configuration, Error> {
    resolve_with_settings(catalog, applications, &Options::default(), user)
}
/// Resolves application and user screens against `catalog` with app-wide `defaults`.
/// User app options merge recursively into default objects. Arrays, scalars, and
/// explicit `null` replace earlier values.
///
/// A non-customizable screen ignores user pane defaults and rejects direct
/// screen overrides. The resolver checks `startScreen` against the final screen
/// set and reports the source of any invalid reference, grid, or framework setting.
pub fn resolve_with_settings(
    catalog: &PaneCatalog,
    applications: &[ScreenSpec],
    defaults: &Options,
    user: &Overrides,
) -> Result<Configuration, Error> {
    resolve_with_preferences(
        catalog,
        applications,
        defaults,
        &Preferences::default(),
        user,
    )
}

/// Resolve with shared app preferences between the application defaults and user file.
/// Pane and screen declarations come only from the application and the user file.
pub fn resolve_with_preferences(
    catalog: &PaneCatalog,
    applications: &[ScreenSpec],
    defaults: &Options,
    preferences: &Preferences,
    user: &Overrides,
) -> Result<Configuration, Error> {
    let app_settings = AppSettings::resolve(defaults, preferences, user)?;
    for (name, patch) in &user.panes {
        if catalog.get(name).is_none() {
            return Err(Error::new(&patch.source, format!("Unknown pane {name:?}")));
        }
    }
    let mut apps = BTreeMap::new();
    for app in applications {
        valid_name(&app.name)?;
        if apps.insert(app.name.value.as_str(), app).is_some() {
            return Err(Error::new(&app.name.source, "Duplicate application screen"));
        }
    }
    let mut overrides = BTreeMap::new();
    for screen in &user.screens {
        valid_name(&screen.name)?;
        if overrides
            .insert(screen.name.value.as_str(), screen)
            .is_some()
        {
            return Err(Error::new(&screen.name.source, "Duplicate user screen"));
        }
        if apps
            .get(screen.name.value.as_str())
            .is_some_and(|s| !s.customizable)
        {
            return Err(Error::new(
                &screen.name.source,
                "Application does not allow overrides of this screen",
            ));
        }
    }
    let names: BTreeSet<_> = apps.keys().chain(overrides.keys()).copied().collect();
    let mut screens = BTreeMap::new();
    for name in names {
        let app = apps.get(name).copied();
        let over = overrides.get(name).copied();
        let source = over
            .map(|s| &s.name.source)
            .or_else(|| app.map(|s| &s.name.source))
            .unwrap();
        let spec = over
            .and_then(|s| s.layout.as_ref())
            .or_else(|| app.map(|s| &s.layout))
            .ok_or_else(|| Error::new(source, "New screens require a layout"))?;
        let layout = Layout::validate(spec, catalog)?;
        let mut floating = Setting::default(vec![]);
        for (settings, layer) in [
            (app.map(|s| &s.settings), Layer::ApplicationScreen),
            (over.map(|s| &s.settings), Layer::UserScreen),
        ] {
            if let Some(names) = settings.and_then(|s| s.floating.as_ref()) {
                floating = Setting {
                    value: names.value.clone(),
                    source: names.source.clone(),
                    layer,
                };
            }
        }
        let names = validate_floating(&floating.value, spec, catalog)?;
        let floating = Setting {
            value: names,
            source: floating.source,
            layer: floating.layer,
        };
        let mut back_to_parent = Setting::default(true);
        let mut title = Setting {
            value: name.to_string(),
            layer: Layer::Framework,
            source: source.clone(),
        };
        for (screen, layer) in [
            (
                app.map(|s| (&s.settings, &s.name.source)),
                Layer::ApplicationScreen,
            ),
            (
                over.map(|s| (&s.settings, &s.name.source)),
                Layer::UserScreen,
            ),
        ] {
            if let Some((settings, screen_source)) = screen {
                back_to_parent.apply(&settings.back_to_parent, layer);
                if let Some(value) = &settings.title {
                    if value.value.chars().any(char::is_control) {
                        return Err(Error::new(
                            &value.source,
                            "Title contains a control character",
                        ));
                    }
                    title = Setting {
                        value: value.value.clone(),
                        source: value.source.clone(),
                        layer,
                    };
                }
                for pane in settings.panes.keys() {
                    if catalog.get(pane).is_none() {
                        return Err(Error::new(
                            screen_source,
                            format!("Unknown pane override {pane:?}"),
                        ));
                    }
                }
            }
        }
        let mut panes = BTreeMap::new();
        // Validate settings for hidden panes too: a later responsive variant may expose them.
        for pane in catalog.panes.values() {
            let mut title = Setting::default(pane.name.value.clone());
            let mut border = Setting::default(true);
            let mut focusable = Setting::default(true);
            let mut floating = FloatingSettings {
                overlay: app_settings.overlay(),
                ..FloatingSettings::default()
            };
            let mut values = pane.widget.clone();
            values.set_layer(Layer::ApplicationPane);
            let patches = [
                (Some(&pane.defaults), Layer::ApplicationPane),
                (
                    app.and_then(|a| a.settings.panes.get(&pane.name.value)),
                    Layer::ApplicationScreen,
                ),
                (
                    user.panes
                        .get(&pane.name.value)
                        .filter(|_| app.is_none_or(|a| a.customizable))
                        .map(|p| &p.value),
                    Layer::UserPane,
                ),
                (
                    over.and_then(|s| s.settings.panes.get(&pane.name.value)),
                    Layer::UserScreen,
                ),
            ];
            for (patch, layer) in patches {
                if let Some(patch) = patch {
                    title.apply(&patch.title, layer);
                    border.apply(&patch.border, layer);
                    focusable.apply(&patch.focusable, layer);
                    floating.apply(&patch.floating, layer)?;
                    patch.apply_widget(&mut values, layer);
                }
            }
            if title.value.chars().any(char::is_control) {
                return Err(Error::new(
                    &title.source,
                    "Pane title contains a control character",
                ));
            }
            let settings = PaneSettings {
                title,
                border,
                focusable,
                floating,
                widget: values,
            };
            panes.insert(pane.name.value.clone(), settings);
        }
        screens.insert(
            name.to_string(),
            ResolvedScreen {
                name: name.to_string(),
                title,
                layout,
                layout_source: spec.default.source.clone(),
                floating,
                back_to_parent,
                panes,
            },
        );
    }
    if let Some(name) = &app_settings.start_screen.value
        && !screens.contains_key(name)
    {
        return Err(Error::new(
            &app_settings.start_screen.source,
            format!("Unknown start screen {name:?}"),
        ));
    }
    Ok(Configuration {
        screens,
        app: app_settings,
    })
}

fn validate_floating(
    names: &[Located<String>],
    layout: &LayoutSpec,
    catalog: &PaneCatalog,
) -> Result<Vec<String>, Error> {
    let mut seen = BTreeMap::new();
    for name in names {
        if catalog.get(&name.value).is_none() {
            return Err(Error::new(
                &name.source,
                format!("Unknown floating pane {:?}", name.value),
            ));
        }
        if let Some(previous) = seen.insert(&name.value, &name.source) {
            let mut error = Error::new(
                &name.source,
                format!("Duplicate floating pane {:?}", name.value),
            );
            error.related.push(previous.clone());
            return Err(error);
        }
        for grid in
            std::iter::once(&layout.default).chain(layout.variants.iter().map(|(_, grid)| grid))
        {
            if let Some(cell) = grid
                .value
                .cells
                .iter()
                .flatten()
                .find(|cell| cell.value == name.value)
            {
                let mut error = Error::new(
                    &name.source,
                    format!(
                        "Pane {:?} cannot be both grid and floating on the same screen",
                        name.value
                    ),
                );
                error.related.push(cell.source.clone());
                return Err(error);
            }
        }
    }
    Ok(names.iter().map(|name| name.value.clone()).collect())
}
