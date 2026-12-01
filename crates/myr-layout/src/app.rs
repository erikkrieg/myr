use crate::{Error, Layer, Options, Setting, Value};

#[derive(Clone, Debug)]
pub struct AppSettings {
    /// Validated screen name, consumed at startup; reload does not navigate.
    pub start_screen: Setting<Option<String>>,
    /// Dim content behind the active floating pane; disabled by default.
    pub floating_overlay: Setting<bool>,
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
        Ok(Self {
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
