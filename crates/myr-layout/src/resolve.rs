use super::*;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct PaneSpec {
    pub name: Located<String>,
    /// Outer pane dimensions, including its border and padding.
    pub minimum: Size,
    pub widget: Options,
    pub defaults: PanePatch,
}
#[derive(Clone, Debug)]
pub struct PaneCatalog {
    panes: BTreeMap<String, PaneSpec>,
}
impl PaneCatalog {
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
    pub fn get(&self, name: &str) -> Option<&PaneSpec> {
        self.panes.get(name)
    }
    pub fn iter(&self) -> impl Iterator<Item = &PaneSpec> {
        self.panes.values()
    }
}
#[derive(Clone, Debug, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ScreenPatch {
    pub back_to_parent: Option<Located<bool>>,
    pub title: Option<Located<String>>,
    pub panes: BTreeMap<String, PanePatch>,
    #[cfg_attr(feature = "serde", serde(default))]
    pub floating: Option<Located<Vec<Located<String>>>>,
}
#[derive(Clone, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ScreenSpec {
    pub name: Located<String>,
    pub settings: ScreenPatch,
    pub layout: LayoutSpec,
    /// Application policy; configuration cannot override it.
    pub customizable: bool,
}
impl ScreenSpec {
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
    pub fn new(name: impl Into<String>, layout: LayoutSpec) -> Self {
        Self {
            name: name.into().into(),
            settings: ScreenPatch::default(),
            layout,
            customizable: true,
        }
    }
}
#[derive(Clone, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ScreenOverride {
    pub name: Located<String>,
    pub settings: ScreenPatch,
    pub layout: Option<LayoutSpec>,
}
#[derive(Clone, Debug, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Overrides {
    pub app: Option<Located<Options>>,
    pub panes: BTreeMap<String, Located<PanePatch>>,
    pub screens: Vec<ScreenOverride>,
}
/// Application declarations over registered widget capabilities and defaults.
/// Screens here are complete definitions; settings-only inheritance belongs to user overrides.
#[derive(Clone, Debug)]
pub struct ApplicationDefinition {
    pub settings: Options,
    pub panes: PaneCatalog,
    pub screens: Vec<ScreenSpec>,
}
impl ApplicationDefinition {
    pub fn new(panes: PaneCatalog, screens: Vec<ScreenSpec>) -> Self {
        Self {
            panes,
            screens,
            settings: Options::default(),
        }
    }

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
    pub fn resolve(&self, user: &Overrides) -> Result<Configuration, Error> {
        resolve_with_settings(&self.panes, &self.screens, &self.settings, user)
    }
}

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
    pub fn name(&self) -> &str {
        &self.name
    }
    pub fn title(&self) -> &Setting<String> {
        &self.title
    }
    pub fn layout(&self) -> &Layout {
        &self.layout
    }
    pub fn layout_source(&self) -> &Source {
        &self.layout_source
    }
    pub fn back_to_parent(&self) -> &Setting<bool> {
        &self.back_to_parent
    }
    pub fn floating(&self) -> &Setting<Vec<String>> {
        &self.floating
    }
    pub fn pane(&self, name: &str) -> Option<&PaneSettings> {
        self.panes.get(name)
    }
}
#[derive(Clone, Debug)]
pub struct Configuration {
    app: AppSettings,
    screens: BTreeMap<String, ResolvedScreen>,
}
impl Configuration {
    pub fn app(&self) -> &AppSettings {
        &self.app
    }
    pub fn screen(&self, name: &str) -> Option<&ResolvedScreen> {
        self.screens.get(name)
    }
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
pub fn resolve_with_settings(
    catalog: &PaneCatalog,
    applications: &[ScreenSpec],
    defaults: &Options,
    user: &Overrides,
) -> Result<Configuration, Error> {
    let app_settings = AppSettings::resolve(defaults, user.app.as_ref().map(|a| &a.value))?;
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
        for (settings, layer) in [
            (app.map(|s| &s.settings), Layer::ApplicationScreen),
            (over.map(|s| &s.settings), Layer::UserScreen),
        ] {
            if let Some(settings) = settings {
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
                            source,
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
            let mut floating = FloatingSettings::default();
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
                    values.overlay(&patch.widget, layer);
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
