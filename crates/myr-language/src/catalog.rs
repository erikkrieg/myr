//! Explicit host metadata for tools. Constraints describe only settings the host opts to expose.
use crate::{Document, Error, Source};
use myr_layout::{
    ApplicationDefinition, Configuration, Layer, Options, PaneCatalog, PaneSpec, Preferences,
    ScreenSpec, Value,
};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeSet, io::Read, path::Path};

/// Required catalog format version. Re-export the application catalog when this changes.
pub const VERSION: u32 = 7;
const MAX_BYTES: usize = 4 * 1024 * 1024;

/// Read an explicitly selected preferences file. A missing file contributes no overrides.
pub fn read_preferences(path: impl AsRef<Path>) -> Result<Preferences, Error> {
    let path = path.as_ref();
    if matches!(path.try_exists(), Ok(false)) {
        return Ok(Preferences::default());
    }
    Preferences::from_overrides(&crate::read(path)?.overrides)
}

/// Help for `focusable`, including how disabling focus affects input and pane selection.
pub const FOCUSABLE_HELP: &str = "Whether this pane accepts focus. Defaults to true. False keeps it in the layout while excluding it from keyboard/mouse routing, the pane chooser and floating activation.";
/// A snapshot of application defaults and setting descriptions for tools that
/// check `.myr` files without running the application.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Catalog {
    /// Format version. Readers require an exact match with `catalog::VERSION`.
    pub version: u32,
    /// Nonblank application name shown in catalog diagnostics.
    pub application: String,
    /// Default `app` settings before user overrides.
    pub app: Options,
    /// Descriptions and constraints for custom `app` settings. Defaults to an empty list.
    #[serde(default)]
    pub app_settings: Vec<Setting>,
    /// Registered panes available to screen layouts and floating pane lists.
    pub panes: Vec<Pane>,
    /// Application screens with their layouts, settings, and customization policies.
    pub screens: Vec<ScreenSpec>,
}
/// A pane definition with optional editor help and constraints on widget settings.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pane {
    /// Pane name, minimum size, and defaults used when resolving screens.
    pub definition: PaneSpec,
    /// Help shown when completing the pane name. Defaults to an empty string.
    #[serde(default)]
    pub description: String,
    /// Descriptions and constraints for widget settings, checked on every resolved screen.
    #[serde(default)]
    pub settings: Vec<Setting>,
}
/// Help and optional constraints for one application or widget setting.
/// Missing members are allowed. Each parent present along the path must be an object.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Setting {
    /// Object-member path; names containing dots or slashes are literal strings.
    pub path: Vec<String>,
    /// Help shown in completions and explanations for this path.
    pub description: String,
    /// Expected JSON5 type when present. `None` leaves the type unrestricted.
    pub kind: Option<Kind>,
    /// Optional enumeration for string settings. Other settings are not implicitly closed.
    #[serde(default)]
    pub choices: Vec<String>,
}
impl Setting {
    /// Describe one typed field. The key is a single literal member name,
    /// including any dots or slashes. Use `path` directly for nested members.
    pub fn new(key: impl Into<String>, kind: Kind, description: impl Into<String>) -> Self {
        Self {
            path: vec![key.into()],
            description: description.into(),
            kind: Some(kind),
            choices: Vec::new(),
        }
    }

    /// Use the names from the same choice table passed to [`Options::choice`].
    pub fn choice<T>(
        key: impl Into<String>,
        choices: &[(&str, T)],
        description: impl Into<String>,
    ) -> Self {
        let mut setting = Self::new(key, Kind::String, description);
        setting.choices = choices.iter().map(|(name, _)| (*name).to_owned()).collect();
        setting
    }

    /// Nest this setting inside an object with the given literal key.
    #[must_use]
    pub fn under(mut self, parent: impl Into<String>) -> Self {
        self.path.insert(0, parent.into());
        self
    }

    /// Help for completions, hover and explanations, including the inclusive integer bounds.
    pub fn help(&self) -> String {
        match self.kind {
            Some(Kind::Integer { min, max }) => {
                format!("{} (integer, {min} to {max})", self.description)
            }
            _ => self.description.clone(),
        }
    }

    fn validate_kind(&self) -> Result<(), String> {
        if !self.choices.is_empty() && !matches!(self.kind, Some(Kind::String)) {
            return Err("Setting choices require kind string".into());
        }
        if let Some(Kind::Integer { min, max }) = self.kind
            && (min > max || min < i128::from(i64::MIN) || max > i128::from(u64::MAX))
        {
            return Err(format!(
                "Invalid integer range {min}..={max} for {}",
                self.path.join(".")
            ));
        }
        Ok(())
    }

    /// Check this declaration against merged options, preserving the offending value's source.
    /// A missing path is allowed. Present parents must be objects.
    pub fn validate(&self, settings: &Options) -> Result<(), Error> {
        self.validate_kind()
            .map_err(|message| settings.error(message))?;
        let mut node = settings;
        for key in &self.path {
            let Some(child) = node.fields()?.get(key) else {
                return Ok(());
            };
            node = child;
        }
        if let Some(Kind::Integer { min, max }) = self.kind {
            let value = node.decode::<i128>().map_err(|_| {
                node.error(format!(
                    "{} must be an integer between {min} and {max}",
                    self.path.join(".")
                ))
            })?;
            if !(min..=max).contains(&value) {
                return Err(node.error(format!(
                    "{} must be between {min} and {max}",
                    self.path.join(".")
                )));
            }
        } else if let Some(kind) = self.kind {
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
                return Err(node.error(format!("Expected {kind:?} for {}", self.path.join("."))));
            }
        }
        if !self.choices.is_empty()
            && !matches!(&node.value, Value::String(v) if self.choices.contains(v))
        {
            return Err(node.error(format!("Expected one of: {}", self.choices.join(", "))));
        }
        Ok(())
    }
}
/// JSON5 type a setting must have when its path is present.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub enum Kind {
    /// An explicit `null` value.
    Null,
    /// Either `true` or `false`.
    Boolean,
    /// A JSON5 number, including `Infinity` and `NaN`.
    Number,
    /// A JSON5 integer literal. Bounds cover the full signed and unsigned 64-bit
    /// domain supported by [`Options::decode`], without rounding through floats.
    Integer {
        /// Inclusive lower bound.
        min: i128,
        /// Inclusive upper bound.
        max: i128,
    },
    /// A string, optionally limited to `Setting::choices`.
    String,
    /// An array with no constraint on its elements.
    Array,
    /// An object whose members can have their own setting descriptions.
    Object,
}
/// The effective value of a pane setting on one screen and where it came from.
#[derive(Debug, Serialize)]
pub struct Explanation {
    /// Screen whose overrides apply to this lookup.
    pub screen: String,
    /// Registered pane name used for the lookup.
    pub pane: String,
    /// Literal keys relative to the pane's settings.
    pub path: Vec<String>,
    /// Effective value as JSON5 text, including quotes around strings.
    pub value: String,
    /// Layer that last supplied or updated this value.
    pub layer: Layer,
    /// Source span of the value or a label identifying a built-in or Rust default.
    pub source: Source,
    /// Help for `focusable` or the catalog description for this exact path, if available.
    pub description: Option<String>,
}
/// Effective application setting and its winning layer.
#[derive(Debug, Serialize)]
pub struct AppExplanation {
    /// Literal keys relative to the `app` object.
    pub path: Vec<String>,
    /// Effective value as JSON5 text, including quotes around strings.
    pub value: String,
    /// Layer that last supplied or updated this value.
    pub layer: Layer,
    /// Source span of the value or a label identifying a built-in or Rust default.
    pub source: Source,
    /// Framework help or an application description for the requested setting, if available.
    pub description: Option<String>,
}

/// Help for `theme`, including the built-in names available for selection.
pub const THEME_HELP: &str = "Active built-in or custom theme name. Built-ins: terminal, lavender, slate, paper, catppuccin-mocha, catppuccin-latte, dracula.";
/// Help for `themes`, covering inline palettes and relative file references.
pub const THEMES_HELP: &str = "Named custom themes: {base, colors} or {file}. Relative JSON5 file paths use the declaring config directory.";

/// Help for the app default and per-pane overlay.
pub const FLOATING_OVERLAY_HELP: &str = "Dim content behind a floating pane with true, leave it unchanged with false (default), or tint it with '#RRGGBB' (60% opacity) or '#RRGGBBAA' (00 transparent to ff opaque). Pane backgrounds keep their colors. A pane's floating.overlay overrides the app's floatingOverlay.";

/// Help for the app's interface style.
pub const STYLE_HELP: &str = "Frame panes with classic, ribbon, folio, commander, desktop or tiles. Changing style keeps the layout and color theme.";

/// Help for the background outside panes.
pub const BACKGROUND_HELP: &str = "Use the style's default, a theme gradient or a configured image. Setting backgroundImage selects image unless this file also sets background.";

/// Help for the optional shared or application-specific PNG.
pub const BACKGROUND_IMAGE_HELP: &str = "Local PNG behind panes in Kitty graphics mode. Relative paths start at the declaring file. Use null to clear a shared image.";

/// Help for the `graphics` application preference.
pub const GRAPHICS_HELP: &str = "Prefer 'text' (default) or 'kitty' for graphical widgets. Kitty falls back to text if the application build or terminal lacks support.";

/// Help for `navigationKeys`, including how each profile moves focus between panes.
pub const NAVIGATION_KEYS_HELP: &str = "Navigation keys: shiftHjkl (default) moves between panes with Shift+H/J/K/L and uses Escape to cancel or go back. hl uses h for parent and l to open. escapeEnter uses Escape to leave a widget and Enter to enter it, with hjkl moving between panes at screen level.";
/// Help for the screen setting `backToParent` and when Escape can request the parent.
pub const BACK_TO_PARENT_HELP: &str = "Allow Escape to request the logical parent in escapeEnter and shiftHjkl. Boolean, default true. Does not dismiss inputs or save/discard drafts.";
/// Help for `startScreen`, including how `null` selects the application's startup default.
pub const START_SCREEN_HELP: &str = "Initial screen name, or null for the host default. Applies at startup; live reload does not navigate.";

impl Catalog {
    /// Copies the defaults, panes, and screens from `app` into a catalog named `name`.
    /// Pane descriptions and setting lists start empty. Call `validate` after adding metadata.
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
    /// Reads and validates a JSON catalog from `path`. Returns an error on I/O
    /// failure, input over 4 MiB, a version mismatch, or invalid catalog data.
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
    /// Returns indented JSON ending in a newline. Reports serialization errors and
    /// rejects output that `read` cannot load. The 4 MiB limit includes the newline.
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
    /// Rebuilds an owned application definition from the catalog defaults.
    /// Rejects a version mismatch, invalid or duplicate pane names, and zero minimum
    /// dimensions. Use `validate` to check screens and setting constraints as well.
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
    /// Checks the application name, format, declarations, and setting metadata.
    /// Rejects empty or duplicate paths within each list, attempts to redefine
    /// framework `app` settings, and choices on non-string settings. Resolves the
    /// defaults and checks declared constraints without reading palette files.
    pub fn validate(&self) -> Result<(), Error> {
        if self.application.trim().is_empty() {
            return Err(self.error("Catalog application name must not be empty"));
        }
        for setting in &self.app_settings {
            if let Some(name) = setting.path.first()
                && matches!(
                    name.as_str(),
                    "startScreen"
                        | "theme"
                        | "themes"
                        | "floatingOverlay"
                        | "graphics"
                        | "style"
                        | "background"
                        | "backgroundImage"
                        | "navigationKeys"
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
                setting
                    .validate_kind()
                    .map_err(|message| self.error(message))?;
            }
        }
        let defaults = self.application()?.resolve(&Default::default())?;
        self.validate_settings(&defaults)
    }
    /// Applies `document` as user overrides and returns the effective configuration.
    /// Checks layouts and declared constraints on every screen. Returns an error if
    /// these checks fail or the active palette file cannot be read or validated.
    pub fn resolve(&self, document: &Document) -> Result<Configuration, Error> {
        self.resolve_with_preferences(document, &Preferences::default())
    }
    /// Apply explicit preferences between the catalog defaults and the document.
    /// Preferences stay outside the serializable catalog.
    pub fn resolve_with_preferences(
        &self,
        document: &Document,
        preferences: &Preferences,
    ) -> Result<Configuration, Error> {
        self.resolve_tracking_with_preferences(document, preferences, |_| {})
    }
    /// Report the active palette path before reading, even if the file is missing
    /// or malformed. This lets editors invalidate cached failures on repair.
    pub fn resolve_tracking(
        &self,
        document: &Document,
        observe: impl FnOnce(&Path),
    ) -> Result<Configuration, Error> {
        self.resolve_tracking_with_preferences(document, &Preferences::default(), observe)
    }
    /// Track the palette selected after applying preferences and document overrides.
    pub fn resolve_tracking_with_preferences(
        &self,
        document: &Document,
        preferences: &Preferences,
        observe: impl FnOnce(&Path),
    ) -> Result<Configuration, Error> {
        let app = self.application()?;
        let config = myr_layout::resolve_with_preferences(
            &app.panes,
            &app.screens,
            &app.settings,
            preferences,
            &document.overrides,
        )?;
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
    /// Resolves `document` and explains the effective `app` value at `path`.
    /// Pass one literal key per level, or an empty slice for all application settings.
    /// Returns an error if resolution fails, a key is missing, or a parent is not an object.
    pub fn explain_app(
        &self,
        document: &Document,
        path: &[String],
    ) -> Result<AppExplanation, Error> {
        self.explain_app_in(&self.resolve(document)?, path)
    }
    /// Explain an application setting in a configuration already resolved by this catalog.
    /// An empty path explains the merged object. Its origin is the last nonempty
    /// `app` layer, or the framework if all layers were empty.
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
        } else if keys == ["style"] {
            Some(STYLE_HELP.into())
        } else if keys == ["background"] {
            Some(BACKGROUND_HELP.into())
        } else if keys == ["backgroundImage"] {
            Some(BACKGROUND_IMAGE_HELP.into())
        } else if keys == ["graphics"] {
            Some(GRAPHICS_HELP.into())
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
                .map(Setting::help)
        };
        Ok(AppExplanation {
            path: path.to_vec(),
            value: node.to_json5(),
            layer: node.layer,
            source: node.source.clone(),
            description,
        })
    }
    /// Borrows the pane whose name matches `name` exactly, or returns `None`.
    pub fn pane(&self, name: &str) -> Option<&Pane> {
        self.panes.iter().find(|p| p.definition.name.value == name)
    }
    /// Resolves `document` and explains a setting for `pane` on `screen`.
    /// Pass one literal key per level, such as `floating` then `width`. An empty
    /// path selects the widget options. Returns an error if resolution fails,
    /// either name is unknown, or the path cannot be followed.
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
            ["floating", "overlay"] => setting_node(&settings.floating.overlay, |v| (*v).into()),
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
            } else if path == ["floating", "overlay"] {
                Some(FLOATING_OVERLAY_HELP.into())
            } else {
                self.pane(pane)
                    .and_then(|p| p.settings.iter().find(|s| s.path == path))
                    .map(Setting::help)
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
    metadata
        .iter()
        .try_for_each(|setting| setting.validate(settings))
}
