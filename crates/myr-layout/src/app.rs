use crate::{Error, Layer, Options, Setting, Value};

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

/// Application defaults merged with user overrides, which take precedence.
#[derive(Clone, Debug)]
pub struct AppSettings {
    /// Validated screen name, consumed at startup; reload does not navigate.
    pub start_screen: Setting<Option<String>>,
    /// Dim content behind the active floating pane; disabled by default.
    pub floating_overlay: Setting<bool>,
    /// Navigation profile for all screens. Defaults to [`NavigationKeys::ShiftHjkl`].
    pub navigation_keys: Setting<NavigationKeys>,
    /// Merged object of application-defined settings with the framework keys removed.
    pub custom: Options,
    /// Selected theme and custom definitions. The default theme is `terminal`.
    pub theme: crate::theme::ThemeSettings,
}
impl AppSettings {
    pub(crate) fn resolve(defaults: &Options, user: Option<&Options>) -> Result<Self, Error> {
        defaults.fields()?;
        let mut custom = Options::default();
        custom.overlay(defaults, Layer::Application);
        if let Some(user) = user {
            user.fields()?;
            custom.overlay(user, Layer::User);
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
        let floating_overlay = fields
            .remove("floatingOverlay")
            .map(|node| node.boolean())
            .transpose()?
            .unwrap_or_else(|| Setting::default(false));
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
            start_screen,
            floating_overlay,
            custom,
            theme,
        })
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
        fields.insert(
            "floatingOverlay".into(),
            Options {
                value: Value::Bool(self.floating_overlay.value),
                source: self.floating_overlay.source.clone(),
                layer: self.floating_overlay.layer,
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
