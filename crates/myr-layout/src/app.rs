use crate::{Error, FloatingOverlay, Layer, Options, Overrides, Setting, Value};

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

/// Portable user preferences, applied after application defaults and before local overrides.
#[derive(Clone, Debug, Default)]
pub struct Preferences(Options);

impl Preferences {
    /// Accept an optional `app` block containing only a built-in theme and navigation profile.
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
        defaults.fields()?;
        let mut custom = Options::default();
        custom.overlay(defaults, Layer::Application);
        custom.overlay(&preferences.0, Layer::Preferences);
        if let Some(app) = &user.app {
            app.value.fields()?;
            custom.overlay(&app.value, Layer::User);
        }
        let theme = crate::theme::ThemeSettings::from_options(&custom)?;
        let Value::Object(fields) = &mut custom.value else {
            unreachable!()
        };
        fields.remove("theme");
        fields.remove("themes");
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
    /// An unset `startScreen` appears as `null`.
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
        fields.insert(
            "startScreen".into(),
            Options {
                value: self
                    .start_screen
                    .value
                    .clone()
                    .map_or(Value::Null, Value::String),
                source: self.start_screen.source.clone(),
                layer: self.start_screen.layer,
            },
        );
        let overlay = self.overlay();
        fields.insert(
            "floatingOverlay".into(),
            Options {
                value: overlay.value.into(),
                source: overlay.source,
                layer: overlay.layer,
            },
        );
        fields.insert(
            "graphics".into(),
            Options {
                value: Value::String(self.graphics.value.name().into()),
                source: self.graphics.source.clone(),
                layer: self.graphics.layer,
            },
        );
        fields.insert(
            "navigationKeys".into(),
            Options {
                value: Value::String(self.navigation_keys.value.name().into()),
                source: self.navigation_keys.source.clone(),
                layer: self.navigation_keys.layer,
            },
        );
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
