use crate::{
    Background, Error, FloatingOverlay, InterfaceStyle, Layer, Options, Overrides, Setting, Value,
};

/// Keyboard profile for moving between panes and interacting with the focused widget.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NavigationKeys {
    /// In Normal mode, `h` requests the parent and `l` activates the current item.
    Hl,
    /// Use `Enter` to work inside the selected pane and `Esc` to return to pane selection.
    EscapeEnter,
    /// Move directly between panes with `Shift` plus `h`, `j`, `k` or `l` in Normal mode.
    #[default]
    ShiftHjkl,
}
impl NavigationKeys {
    /// Returns the spelling to use for `navigationKeys` in an `app` block.
    pub fn name(self) -> &'static str {
        match self {
            Self::Hl => "hl",
            Self::EscapeEnter => "escapeEnter",
            Self::ShiftHjkl => "shiftHjkl",
        }
    }
    /// Looks up `hl`, `escapeEnter` or `shiftHjkl` by exact name. Unknown names return `None`.
    pub fn named(name: &str) -> Option<Self> {
        [Self::Hl, Self::EscapeEnter, Self::ShiftHjkl]
            .into_iter()
            .find(|profile| profile.name() == name)
    }

    /// Reads the `navigationKeys` value and reports a non-string or unknown name at its source.
    pub fn from_options(node: &Options) -> Result<Self, Error> {
        Self::named(&node.string()?.value)
            .ok_or_else(|| node.error("Expected navigationKeys 'hl', 'escapeEnter' or 'shiftHjkl'"))
    }
}

/// App-wide rendering preference, independent of terminal capabilities.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GraphicsPreference {
    /// Render the text representation.
    #[default]
    Text,
    /// Prefer Kitty images when the build and terminal support them. Keep text otherwise.
    Kitty,
}

impl GraphicsPreference {
    /// Spelling used by the `graphics` app setting.
    pub fn name(self) -> &'static str {
        match self {
            Self::Text => "text",
            Self::Kitty => "kitty",
        }
    }

    /// Look up an exact configuration value.
    pub fn named(name: &str) -> Option<Self> {
        [Self::Text, Self::Kitty]
            .into_iter()
            .find(|p| p.name() == name)
    }

    /// Decode a preference at its original configuration location.
    pub fn from_options(node: &Options) -> Result<Setting<Self>, Error> {
        let name = node.string()?;
        Ok(Setting {
            value: Self::named(&name.value)
                .ok_or_else(|| node.error("Expected graphics 'text' or 'kitty'"))?,
            layer: name.layer,
            source: name.source,
        })
    }
}

/// Validate a user-supplied image path without touching the filesystem.
pub fn background_image(node: &Options) -> Result<Setting<Option<String>>, Error> {
    let value = match &node.value {
        Value::Null => None,
        Value::String(s) if !s.trim().is_empty() && !s.contains(char::is_control) => {
            Some(s.clone())
        }
        _ => return Err(node.error("Expected backgroundImage to be a local PNG path or null")),
    };
    Ok(Setting {
        value,
        source: node.source.clone(),
        layer: node.layer,
    })
}

/// Portable user preferences, applied after application defaults and before local overrides.
#[derive(Clone, Debug, Default)]
pub struct Preferences(Options);

impl Preferences {
    /// Accept appearance settings and a navigation profile in an `app` block.
    pub fn from_overrides(declarations: &Overrides) -> Result<Self, Error> {
        if let Some(pane) = declarations.panes.values().next() {
            return Err(Error::new(
                &pane.source,
                "Shared preferences cannot declare panes",
            ));
        }
        if let Some(screen) = declarations.screens.first() {
            return Err(Error::new(
                &screen.name.source,
                "Shared preferences cannot declare screens",
            ));
        }
        let Some(app) = &declarations.app else {
            return Ok(Self::default());
        };
        for (key, value) in app.value.fields()? {
            match key.as_str() {
                "theme" => {
                    if crate::theme::BuiltinTheme::named(&value.string()?.value).is_none() {
                        return Err(value.error("Shared preferences require a built-in theme"));
                    }
                }
                "style" => {
                    InterfaceStyle::from_options(value)?;
                }
                "background" => {
                    Background::from_options(value)?;
                }
                "backgroundImage" => {
                    background_image(value)?;
                }
                "navigationKeys" => {
                    NavigationKeys::from_options(value)?;
                }
                _ => return Err(value.error(format!("Unsupported shared preference {key:?}"))),
            }
        }
        Ok(Self(app.value.clone()))
    }
}

/// Application defaults merged with user overrides, which take precedence.
#[derive(Clone, Debug)]
pub struct AppSettings {
    /// Validated screen name, consumed at startup; reload does not navigate.
    pub start_screen: Setting<Option<String>>,
    /// Whether the application enables an overlay behind floats by default.
    pub floating_overlay: Setting<bool>,
    /// Explicit RGBA tint, if supplied instead of the theme's dim effect.
    pub floating_tint: Option<[u8; 4]>,
    /// Preferred graphics backend, defaulting to text.
    pub graphics: Setting<GraphicsPreference>,
    /// How to frame panes, independently of the active color palette.
    pub style: Setting<InterfaceStyle>,
    /// Fill for the space around panes.
    pub background: Setting<Background>,
    /// PNG path relative to its declaring file. An explicit `null` clears an inherited image.
    pub background_image: Setting<Option<String>>,
    /// Navigation profile for all screens. Defaults to [`NavigationKeys::ShiftHjkl`].
    pub navigation_keys: Setting<NavigationKeys>,
    /// Merged object of application-defined settings with the framework keys removed.
    pub custom: Options,
    /// Selected theme and custom definitions. The default theme is `terminal`.
    pub theme: crate::theme::ThemeSettings,
}
impl AppSettings {
    /// Merge the application settings without resolving screens or opening theme files.
    pub fn resolve(
        defaults: &Options,
        preferences: &Preferences,
        user: &Overrides,
    ) -> Result<Self, Error> {
        let mut custom = Options::default();
        let mut background = Setting::default(Background::Default);
        for (layer, options) in [
            (Layer::Application, Some(defaults)),
            (Layer::Preferences, Some(&preferences.0)),
            (Layer::User, user.app.as_ref().map(|app| &app.value)),
        ] {
            let Some(options) = options else { continue };
            options.fields()?;
            custom.overlay(options, layer);
            // A path selects its image unless the same layer requests another fill.
            if let Some(node) = options.optional("background") {
                background = Background::from_options(node)?;
                background.layer = layer;
            } else if let Some(image) = options.optional("backgroundImage") {
                let clear = matches!(image.value, Value::Null);
                if !clear || background.value == Background::Image {
                    background = Setting {
                        value: if clear {
                            Background::Default
                        } else {
                            Background::Image
                        },
                        source: image.source.clone(),
                        layer,
                    };
                }
            }
        }
        let theme = crate::theme::ThemeSettings::from_options(&custom)?;
        let Value::Object(fields) = &mut custom.value else {
            unreachable!()
        };
        fields.remove("theme");
        fields.remove("themes");
        fields.remove("background");
        let style = fields
            .remove("style")
            .as_ref()
            .map(InterfaceStyle::from_options)
            .transpose()?
            .unwrap_or_else(|| Setting::default(InterfaceStyle::default()));
        let start_screen = if let Some(node) = fields.remove("startScreen") {
            let value = match &node.value {
                Value::Null => None,
                _ => Some(node.string()?.value),
            };
            Setting {
                value,
                source: node.source,
                layer: node.layer,
            }
        } else {
            Setting::default(None)
        };
        let (floating_overlay, floating_tint) = if let Some(node) = fields.remove("floatingOverlay")
        {
            let overlay = FloatingOverlay::from_options(&node)?;
            let enabled = Setting {
                value: overlay != FloatingOverlay::Off,
                source: node.source,
                layer: node.layer,
            };
            let tint = match overlay {
                FloatingOverlay::Tint(rgba) => Some(rgba),
                _ => None,
            };
            (enabled, tint)
        } else {
            (Setting::default(false), None)
        };
        let graphics = fields
            .remove("graphics")
            .as_ref()
            .map(GraphicsPreference::from_options)
            .transpose()?
            .unwrap_or_else(|| Setting::default(GraphicsPreference::default()));
        let background_image = fields
            .remove("backgroundImage")
            .as_ref()
            .map(background_image)
            .transpose()?
            .unwrap_or_else(|| Setting::default(None));
        if background.value == Background::Image && background_image.value.is_none() {
            return Err(Error::new(
                &background.source,
                "Set backgroundImage to a local PNG path to use the image background",
            ));
        }
        let navigation_keys = fields
            .remove("navigationKeys")
            .map(|node| {
                Ok::<_, Error>(Setting {
                    value: NavigationKeys::from_options(&node)?,
                    source: node.source,
                    layer: node.layer,
                })
            })
            .transpose()?
            .unwrap_or_else(|| Setting::default(NavigationKeys::default()));
        Ok(Self {
            navigation_keys,
            graphics,
            style,
            background,
            background_image,
            start_screen,
            floating_overlay,
            floating_tint,
            custom,
            theme,
        })
    }
    /// The fallback overlay for panes without an override.
    pub fn overlay(&self) -> Setting<FloatingOverlay> {
        Setting {
            value: FloatingOverlay::new(self.floating_overlay.value, self.floating_tint),
            source: self.floating_overlay.source.clone(),
            layer: self.floating_overlay.layer,
        }
    }

    /// Returns an owned `app` object with custom values and all resolved framework settings.
    /// Unset `startScreen` and `backgroundImage` settings appear as `null`.
    /// The root retains the source and layer of the last nonempty settings object.
    /// With no supplied settings, the root keeps its framework origin.
    ///
    /// # Panics
    ///
    /// Panics unless `custom` is an object.
    pub fn options(&self) -> Options {
        let mut fields = self
            .custom
            .fields()
            .expect("Resolved application settings")
            .clone();
        for (key, setting) in [
            ("startScreen", &self.start_screen),
            ("backgroundImage", &self.background_image),
        ] {
            fields.insert(
                key.into(),
                Options {
                    value: setting.value.clone().map_or(Value::Null, Value::String),
                    source: setting.source.clone(),
                    layer: setting.layer,
                },
            );
        }
        let overlay = self.overlay();
        fields.insert(
            "floatingOverlay".into(),
            Options {
                value: overlay.value.into(),
                source: overlay.source,
                layer: overlay.layer,
            },
        );
        for (key, value, source, layer) in [
            (
                "graphics",
                self.graphics.value.name(),
                &self.graphics.source,
                self.graphics.layer,
            ),
            (
                "style",
                self.style.value.name(),
                &self.style.source,
                self.style.layer,
            ),
            (
                "background",
                self.background.value.name(),
                &self.background.source,
                self.background.layer,
            ),
            (
                "navigationKeys",
                self.navigation_keys.value.name(),
                &self.navigation_keys.source,
                self.navigation_keys.layer,
            ),
        ] {
            fields.insert(
                key.into(),
                Options {
                    value: Value::String(value.into()),
                    source: source.clone(),
                    layer,
                },
            );
        }
        fields.insert(
            "theme".into(),
            Options {
                value: Value::String(self.theme.name.value.clone()),
                source: self.theme.name.source.clone(),
                layer: self.theme.name.layer,
            },
        );
        fields.insert("themes".into(), self.theme.definitions.clone());
        Options {
            value: Value::Object(fields),
            source: self.custom.source.clone(),
            layer: self.custom.layer,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Source;

    fn app(entries: impl IntoIterator<Item = (&'static str, Options)>) -> Overrides {
        Overrides {
            app: Some(Options::object(entries).into()),
            ..Overrides::default()
        }
    }

    #[test]
    fn appearance_is_shared_and_each_layer_can_choose_its_own_background() {
        let shared = Preferences::from_overrides(&app([
            ("style", "tiles".into()),
            ("background", "gradient".into()),
        ]))
        .unwrap();
        let resolve = |user| AppSettings::resolve(&Options::default(), &shared, &user);
        let default = resolve(Overrides::default()).unwrap();
        assert_eq!(default.style.value, InterfaceStyle::Tiles);
        assert_eq!(default.background.value, Background::Gradient);
        assert_eq!(default.style.layer, Layer::Preferences);
        assert_eq!(default.background.layer, Layer::Preferences);
        assert!(default.custom.fields().unwrap().is_empty());
        let local = resolve(app([("backgroundImage", "sky.png".into())])).unwrap();
        assert_eq!(local.background.value, Background::Image);
        assert_eq!(local.background.layer, Layer::User);
        let inactive = resolve(app([
            ("style", "folio".into()),
            ("backgroundImage", "sky.png".into()),
            ("background", "default".into()),
        ]))
        .unwrap();
        assert_eq!(inactive.background.value, Background::Default);
        assert_eq!(inactive.background_image.value.as_deref(), Some("sky.png"));
        assert_eq!(
            inactive
                .options()
                .get("style")
                .unwrap()
                .string()
                .unwrap()
                .value,
            "folio"
        );
        assert_eq!(
            inactive.options().get("background").unwrap().layer,
            Layer::User
        );
        for (key, value) in [
            ("style", "tyles"),
            ("background", "sky.png"),
            ("background", "image"),
        ] {
            assert!(resolve(app([(key, value.into())])).is_err());
        }
    }

    #[test]
    fn images_are_optional_and_local_overrides_can_clear_a_shared_path() {
        let source = Source::rust("shared/preferences.myr");
        let shared = Preferences::from_overrides(&app([(
            "backgroundImage",
            Options::from("sky.png").at(source.clone()),
        )]))
        .unwrap();
        let resolve = |prefs: &Preferences, user| {
            AppSettings::resolve(&Options::default(), prefs, &user).unwrap()
        };
        let plain = resolve(&Preferences::default(), Overrides::default());
        assert_eq!(plain.background_image, Setting::default(None));
        assert_eq!(plain.style.value, InterfaceStyle::Classic);
        assert_eq!(plain.background.value, Background::Default);
        let global = resolve(&shared, Overrides::default());
        assert_eq!(global.background.value, Background::Image);
        assert_eq!(global.background_image.value.as_deref(), Some("sky.png"));
        assert_eq!(global.background_image.source, source);
        assert_eq!(global.background_image.layer, Layer::Preferences);
        assert!(global.custom.optional("backgroundImage").is_none());
        let local = resolve(&shared, app([("backgroundImage", "forest.png".into())]));
        assert_eq!(local.background_image.value.as_deref(), Some("forest.png"));
        assert_eq!(local.background_image.layer, Layer::User);
        let none = resolve(
            &shared,
            app([(
                "backgroundImage",
                Options {
                    value: Value::Null,
                    ..Options::default()
                },
            )]),
        );
        assert_eq!(none.background_image.value, None);
        assert_eq!(none.background.value, Background::Default);
        assert_eq!(
            none.options().get("backgroundImage").unwrap().value,
            Value::Null
        );
        for invalid in [true.into(), "".into(), " \t".into(), "bad\nname".into()] {
            assert!(Preferences::from_overrides(&app([("backgroundImage", invalid)])).is_err());
        }
    }

    #[test]
    fn preferences_override_application_defaults_but_keep_per_setting_origins() {
        let defaults = Options::object([("theme", "slate".into()), ("custom", true.into())]);
        let source = Source::rust("preferences.myr");
        let preferences = Preferences::from_overrides(&app([
            ("theme", Options::from("paper").at(source.clone())),
            ("navigationKeys", "hl".into()),
        ]))
        .unwrap();
        let user = app([("navigationKeys", "escapeEnter".into())]);
        let resolved = AppSettings::resolve(&defaults, &preferences, &user).unwrap();
        assert_eq!(resolved.theme.name.value, "paper");
        assert_eq!(resolved.theme.name.layer, Layer::Preferences);
        assert_eq!(resolved.theme.name.source, source);
        assert_eq!(resolved.navigation_keys.value, NavigationKeys::EscapeEnter);
        assert_eq!(resolved.navigation_keys.layer, Layer::User);
        assert_eq!(
            resolved.custom.get("custom").unwrap().layer,
            Layer::Application
        );
        assert_eq!(resolved.graphics.layer, Layer::Framework);
    }
}
