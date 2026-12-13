use crate::{Error, Layer, Options, Setting, Value};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NavigationKeys {
    #[default]
    Hl,
    EscapeEnter,
    ShiftHjkl,
}
impl NavigationKeys {
    pub fn name(self) -> &'static str {
        match self {
            Self::Hl => "hl",
            Self::EscapeEnter => "escapeEnter",
            Self::ShiftHjkl => "shiftHjkl",
        }
    }
    pub fn named(name: &str) -> Option<Self> {
        [Self::Hl, Self::EscapeEnter, Self::ShiftHjkl]
            .into_iter()
            .find(|profile| profile.name() == name)
    }

    pub fn from_options(node: &Options) -> Result<Self, Error> {
        Self::named(&node.string()?.value)
            .ok_or_else(|| node.error("Expected navigationKeys 'hl', 'escapeEnter' or 'shiftHjkl'"))
    }
}

#[derive(Clone, Debug)]
pub struct AppSettings {
    /// Validated screen name, consumed at startup; reload does not navigate.
    pub start_screen: Setting<Option<String>>,
    /// Dim content behind the active floating pane; disabled by default.
    pub floating_overlay: Setting<bool>,
    pub navigation_keys: Setting<NavigationKeys>,
    pub custom: Options,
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
            .unwrap_or_else(|| Setting::default(NavigationKeys::Hl));
        Ok(Self {
            navigation_keys,
            start_screen,
            floating_overlay,
            custom,
            theme,
        })
    }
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
        Options::object(fields)
    }
}
