use super::*;
use crate::focus::{Kind, PaneId};
use ratatui::layout::Size;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug)]
pub struct PaneSpec {
    pub name: Located<String>,
    pub id: PaneId,
    pub kind: Kind,
    /// Outer pane dimensions, including its border and padding.
    pub minimum: Size,
    pub widget: WidgetSettings,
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
        let mut ids = BTreeSet::new();
        for pane in panes {
            valid_name(&pane.name)?;
            if !ids.insert(pane.id) || result.panes.contains_key(&pane.name.value) {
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
    pub fn by_id(&self, id: PaneId) -> Option<&PaneSpec> {
        self.panes.values().find(|pane| pane.id == id)
    }
}
pub use myr_layout::{Overrides, ScreenOverride, ScreenPatch, ScreenSpec};
/// Application declarations over registered widget capabilities and defaults.
/// Screens here are complete definitions; settings-only inheritance belongs to user overrides.
#[derive(Clone, Debug)]
pub struct ApplicationDefinition {
    pub panes: PaneCatalog,
    pub screens: Vec<ScreenSpec>,
}
impl ApplicationDefinition {
    pub fn from_declarations(
        catalog: &PaneCatalog,
        declarations: &Overrides,
    ) -> Result<Self, Error> {
        let model =
            myr_layout::ApplicationDefinition::from_declarations(&catalog.model()?, declarations)?;
        let mut panes = catalog.clone();
        for pane in panes.panes.values_mut() {
            pane.defaults = model.panes.get(&pane.name.value).unwrap().defaults.clone();
        }
        let screens = model.screens;
        Ok(Self { panes, screens })
    }
    /// Export data-only defaults for language tools. This never invokes widget decoders or host I/O.
    #[cfg(feature = "layout-config")]
    pub fn tooling_catalog(
        &self,
        name: impl Into<String>,
    ) -> Result<myr_language::catalog::Catalog, Error> {
        Ok(myr_language::catalog::Catalog::new(
            name,
            &myr_layout::ApplicationDefinition {
                panes: self.panes.model()?,
                screens: self.screens.clone(),
            },
        ))
    }
    pub fn resolve(&self, user: &Overrides) -> Result<Configuration, Error> {
        resolve(&self.panes, &self.screens, user)
    }
}

#[derive(Clone, Debug)]
pub struct ResolvedScreen {
    name: String,
    title: Setting<String>,
    layout: Layout,
    layout_source: Source,
    panes: BTreeMap<PaneId, PaneSettings>,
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
    pub fn pane(&self, id: PaneId) -> Option<&PaneSettings> {
        self.panes.get(&id)
    }
}
#[derive(Clone, Debug)]
pub struct Configuration {
    screens: BTreeMap<String, ResolvedScreen>,
}
impl Configuration {
    pub fn screen(&self, name: &str) -> Option<&ResolvedScreen> {
        self.screens.get(name)
    }
    pub fn screens(&self) -> impl Iterator<Item = &ResolvedScreen> {
        self.screens.values()
    }
}

impl PaneCatalog {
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

pub fn resolve(
    catalog: &PaneCatalog,
    applications: &[ScreenSpec],
    user: &Overrides,
) -> Result<Configuration, Error> {
    let model = myr_layout::resolve(&catalog.model()?, applications, user)?;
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
                    floating: FloatingSettings(values.floating.clone()),
                    widget: pane.widget.resolve(values.widget.clone())?,
                },
            );
        }
        screens.insert(
            screen.name().to_owned(),
            ResolvedScreen {
                name: screen.name().to_owned(),
                title: screen.title().clone(),
                layout: Layout::bind(screen.layout(), catalog),
                layout_source: screen.layout_source().clone(),
                panes,
            },
        );
    }
    Ok(Configuration { screens })
}
