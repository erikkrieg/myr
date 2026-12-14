//! Explicit host metadata for tools. Constraints describe only settings the host opts to expose.
use crate::{Document, Error, Source};
use myr_layout::{
    ApplicationDefinition, Configuration, Layer, Options, PaneCatalog, PaneSpec, ScreenSpec, Value,
};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeSet, io::Read, path::Path};

pub const VERSION: u32 = 6;
const MAX_BYTES: usize = 4 * 1024 * 1024;
pub const FOCUSABLE_HELP: &str = "Whether this pane accepts focus. Defaults to true. False keeps it in the layout while excluding it from keyboard/mouse routing, the pane chooser and floating activation.";
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Catalog {
    pub version: u32,
    pub application: String,
    pub app: Options,
    #[serde(default)]
    pub app_settings: Vec<Setting>,
    pub panes: Vec<Pane>,
    pub screens: Vec<ScreenSpec>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pane {
    pub definition: PaneSpec,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub settings: Vec<Setting>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Setting {
    /// Object-member path; names containing dots or slashes are literal strings.
    pub path: Vec<String>,
    pub description: String,
    pub kind: Option<Kind>,
    /// Optional enumeration for string settings. Other settings are not implicitly closed.
    #[serde(default)]
    pub choices: Vec<String>,
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    Null,
    Boolean,
    Number,
    String,
    Array,
    Object,
}
#[derive(Debug, Serialize)]
pub struct Explanation {
    pub screen: String,
    pub pane: String,
    pub path: Vec<String>,
    pub value: String,
    pub layer: Layer,
    pub source: Source,
    pub description: Option<String>,
}
/// Effective application setting and its winning layer.
#[derive(Debug, Serialize)]
pub struct AppExplanation {
    pub path: Vec<String>,
    pub value: String,
    pub layer: Layer,
    pub source: Source,
    pub description: Option<String>,
}

pub const THEME_HELP: &str = "Active built-in or custom theme name. Built-ins: terminal, lavender, slate, paper, catppuccin-mocha, catppuccin-latte, dracula.";
pub const THEMES_HELP: &str = "Named custom themes: {base, colors} or {file}. Relative JSON5 file paths use the declaring config directory.";

pub const FLOATING_OVERLAY_HELP: &str = "Dim content behind the active floating pane. Boolean, default false. Applies live to application and framework panes; closing the float restores the background.";

pub const NAVIGATION_KEYS_HELP: &str = "Navigation keys: hl preserves parent/open controls; escapeEnter uses Escape to leave a widget and Enter to enter it, with hjkl moving between panes at screen level. shiftHjkl moves between panes with Shift+H/J/K/L and uses Escape to cancel or go back. Default hl.";
pub const BACK_TO_PARENT_HELP: &str = "Allow Escape to request the logical parent in escapeEnter and shiftHjkl. Boolean, default true. Does not dismiss inputs or save/discard drafts.";
pub const START_SCREEN_HELP: &str = "Initial screen name, or null for the host default. Applies at startup; live reload does not navigate.";

impl Catalog {
    pub fn new(name: impl Into<String>, app: &ApplicationDefinition) -> Self {
        Self {
            version: VERSION,
            application: name.into(),
            app: app.settings.clone(),
            app_settings: vec![],
            screens: app.screens.clone(),
            panes: app
                .panes
                .iter()
                .map(|p| Pane {
                    definition: p.clone(),
                    description: String::new(),
                    settings: vec![],
                })
                .collect(),
        }
    }
    pub fn read(path: impl AsRef<Path>) -> Result<Self, Error> {
        let path = path.as_ref();
        let source = Source::rust(path.display().to_string());
        let mut bytes = Vec::new();
        std::fs::File::open(path)
            .and_then(|f| f.take(MAX_BYTES as u64 + 1).read_to_end(&mut bytes))
            .map_err(|e| Error::new(&source, e.to_string()))?;
        Self::decode(&source, &bytes)
    }
    fn decode(source: &Source, bytes: &[u8]) -> Result<Self, Error> {
        if bytes.len() > MAX_BYTES {
            return Err(Error::new(source, "Catalog exceeds 4 MiB"));
        }
        #[derive(Deserialize)]
        struct Header {
            version: u32,
        }
        let header: Header =
            serde_json::from_slice(bytes).map_err(|e| Error::new(source, e.to_string()))?;
        if header.version != VERSION {
            return Err(Error::new(
                source,
                format!(
                    "Unsupported catalog version {}; expected {VERSION}. Re-export the application catalog.",
                    header.version
                ),
            ));
        }
        let result: Self =
            serde_json::from_slice(bytes).map_err(|e| Error::new(source, e.to_string()))?;
        result.validate()?;
        Ok(result)
    }
    pub fn to_json(&self) -> Result<String, Error> {
        let mut json = serde_json::to_string_pretty(self).map_err(|e| self.error(e.to_string()))?;
        json.push('\n');
        // Check the exact export, including the newline and the reader's nesting limit.
        Self::decode(&Source::rust(&self.application), json.as_bytes())?;
        Ok(json)
    }
    fn error(&self, text: impl Into<String>) -> Error {
        Error::new(&Source::rust(&self.application), text)
    }
    pub fn application(&self) -> Result<ApplicationDefinition, Error> {
        if self.version != VERSION {
            return Err(self.error(format!(
                "Unsupported catalog version {}; expected {VERSION}. Re-export the application catalog.", self.version
            )));
        }
        Ok(ApplicationDefinition {
            settings: self.app.clone(),
            panes: PaneCatalog::new(self.panes.iter().map(|p| p.definition.clone()).collect())?,
            screens: self.screens.clone(),
        })
    }
    pub fn validate(&self) -> Result<(), Error> {
        if self.application.trim().is_empty() {
            return Err(self.error("Catalog application name must not be empty"));
        }
        for setting in &self.app_settings {
            if let Some(name) = setting.path.first()
                && matches!(
                    name.as_str(),
                    "startScreen" | "theme" | "themes" | "floatingOverlay" | "navigationKeys"
                )
            {
                return Err(self.error(format!(
                    "{name} is a framework setting; application metadata cannot redefine it"
                )));
            }
        }
        for settings in
            std::iter::once(&self.app_settings).chain(self.panes.iter().map(|p| &p.settings))
        {
            let mut paths = BTreeSet::new();
            for setting in settings {
                if setting.path.is_empty() || !paths.insert(&setting.path) {
                    return Err(self.error("Empty or duplicate setting path"));
                }
                if !setting.choices.is_empty() && !matches!(setting.kind, Some(Kind::String)) {
                    return Err(self.error("Setting choices require kind string"));
                }
            }
        }
        let defaults = self.application()?.resolve(&Default::default())?;
        self.validate_settings(&defaults)
    }
    pub fn resolve(&self, document: &Document) -> Result<Configuration, Error> {
        self.resolve_tracking(document, |_| {})
    }
    /// Report the active palette path before reading, even if the file is missing
    /// or malformed. This lets editors invalidate cached failures on repair.
    pub fn resolve_tracking(
        &self,
        document: &Document,
        observe: impl FnOnce(&Path),
    ) -> Result<Configuration, Error> {
        let config = self.application()?.resolve(&document.overrides)?;
        self.validate_settings(&config)?;
        let theme = &config.app().theme.source;
        if let myr_layout::theme::ThemeSource::File(file) = theme {
            observe(&crate::themes::path(file)?);
        }
        crate::themes::load(theme)?;
        Ok(config)
    }
    fn validate_settings(&self, config: &Configuration) -> Result<(), Error> {
        validate_values(&config.app().custom, &self.app_settings)?;
        for screen in config.screens() {
            for pane in &self.panes {
                validate_values(
                    &screen.pane(&pane.definition.name.value).unwrap().widget,
                    &pane.settings,
                )?;
            }
        }
        Ok(())
    }
    pub fn explain_app(
        &self,
        document: &Document,
        path: &[String],
    ) -> Result<AppExplanation, Error> {
        self.explain_app_in(&self.resolve(document)?, path)
    }
    /// Explain an application setting in a configuration already resolved by this catalog.
    pub fn explain_app_in(
        &self,
        config: &Configuration,
        path: &[String],
    ) -> Result<AppExplanation, Error> {
        let options = config.app().options();
        let keys: Vec<_> = path.iter().map(String::as_str).collect();
        let node = options.path(&keys)?;
        let description = if keys == ["startScreen"] {
            Some(START_SCREEN_HELP.into())
        } else if keys == ["navigationKeys"] {
            Some(NAVIGATION_KEYS_HELP.into())
        } else if keys == ["floatingOverlay"] {
            Some(FLOATING_OVERLAY_HELP.into())
        } else if keys == ["theme"] {
            Some(THEME_HELP.into())
        } else if keys.first() == Some(&"themes") {
            Some(THEMES_HELP.into())
        } else {
            self.app_settings
                .iter()
                .find(|s| s.path == path)
                .map(|s| s.description.clone())
        };
        Ok(AppExplanation {
            path: path.to_vec(),
            value: node.to_json5(),
            layer: node.layer,
            source: node.source.clone(),
            description,
        })
    }
    pub fn pane(&self, name: &str) -> Option<&Pane> {
        self.panes.iter().find(|p| p.definition.name.value == name)
    }
    pub fn explain(
        &self,
        document: &Document,
        screen: &str,
        pane: &str,
        path: &[String],
    ) -> Result<Explanation, Error> {
        self.explain_in(&self.resolve(document)?, screen, pane, path)
    }
    /// Explain a pane setting in a configuration already resolved by this catalog.
    pub fn explain_in(
        &self,
        config: &Configuration,
        screen: &str,
        pane: &str,
        path: &[String],
    ) -> Result<Explanation, Error> {
        let settings = config
            .screen(screen)
            .and_then(|s| s.pane(pane))
            .ok_or_else(|| self.error("Unknown screen or pane"))?;
        let node = match path
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>()
            .as_slice()
        {
            ["title"] => Options {
                value: Value::String(settings.title.value.clone()),
                source: settings.title.source.clone(),
                layer: settings.title.layer,
            },
            ["border"] => Options {
                value: Value::Bool(settings.border.value),
                source: settings.border.source.clone(),
                layer: settings.border.layer,
            },
            ["focusable"] => setting_node(&settings.focusable, |v| Value::Bool(*v)),
            ["floating", "width"] => {
                setting_node(&settings.floating.width, |v| Value::Number(v.to_string()))
            }
            ["floating", "height"] => {
                setting_node(&settings.floating.height, |v| Value::Number(v.to_string()))
            }
            ["floating", "position"] => setting_node(&settings.floating.position, |v| {
                Value::String(
                    match v {
                        myr_layout::FloatingPosition::Center => "center",
                        myr_layout::FloatingPosition::Bottom => "bottom",
                        myr_layout::FloatingPosition::Fill => "fill",
                    }
                    .into(),
                )
            }),
            keys => settings.widget.path(keys)?.clone(),
        };
        Ok(Explanation {
            screen: screen.into(),
            pane: pane.into(),
            path: path.to_vec(),
            value: node.to_json5(),
            source: node.source,
            layer: node.layer,
            description: if path == ["focusable"] {
                Some(FOCUSABLE_HELP.into())
            } else {
                self.pane(pane)
                    .and_then(|p| p.settings.iter().find(|s| s.path == path))
                    .map(|s| s.description.clone())
            },
        })
    }
}

fn setting_node<T>(setting: &myr_layout::Setting<T>, value: impl FnOnce(&T) -> Value) -> Options {
    Options {
        value: value(&setting.value),
        source: setting.source.clone(),
        layer: setting.layer,
    }
}

fn validate_values(settings: &Options, metadata: &[Setting]) -> Result<(), Error> {
    for setting in metadata {
        let path: Vec<_> = setting.path.iter().map(String::as_str).collect();
        let mut node = settings;
        let mut missing = false;
        for key in &path {
            let fields = node.fields()?;
            if let Some(child) = fields.get(*key) {
                node = child;
            } else {
                missing = true;
                break;
            }
        }
        if missing {
            continue;
        }
        if let Some(kind) = setting.kind {
            let valid = matches!(
                (kind, &node.value),
                (Kind::Null, Value::Null)
                    | (Kind::Boolean, Value::Bool(_))
                    | (Kind::Number, Value::Number(_))
                    | (Kind::String, Value::String(_))
                    | (Kind::Array, Value::Array(_))
                    | (Kind::Object, Value::Object(_))
            );
            if !valid {
                return Err(node.error(format!("Expected {kind:?} for {}", setting.path.join("."))));
            }
        }
        if !setting.choices.is_empty()
            && !matches!(&node.value, Value::String(v) if setting.choices.contains(v))
        {
            return Err(node.error(format!("Expected one of: {}", setting.choices.join(", "))));
        }
    }
    Ok(())
}
