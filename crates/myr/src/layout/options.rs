use super::Error;
pub use myr_layout::{Options, Value};
use std::{any::Any, fmt, sync::Arc};

pub type DecodedSettings = Arc<dyn Any + Send + Sync>;
type Decode =
    dyn Fn(&Options) -> Result<DecodedSettings, Error> + Send + Sync + std::panic::RefUnwindSafe;

/// Explicit defaults and typed validation for application or widget settings.
#[derive(Clone, Default)]
pub struct SettingsContract {
    pub defaults: Options,
    decode: Option<Arc<Decode>>,
}
impl fmt::Debug for SettingsContract {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SettingsContract")
            .field("defaults", &self.defaults)
            .finish_non_exhaustive()
    }
}
pub type WidgetSettings = SettingsContract;
pub type ResolvedWidgetSettings = ResolvedSettings;
impl SettingsContract {
    pub(super) fn is_empty_contract(&self) -> bool {
        self.decode.is_none() && self.defaults == Options::default()
    }

    /// Keep application-defined JSON5 open when no typed decoder is registered.
    pub fn open(defaults: Options) -> Self {
        Self::new(defaults, |values| Ok(values.clone()))
    }

    pub fn new<T: Any + Send + Sync>(
        defaults: Options,
        decode: impl Fn(&Options) -> Result<T, Error>
        + Send
        + Sync
        + std::panic::RefUnwindSafe
        + 'static,
    ) -> Self {
        Self {
            defaults,
            decode: Some(Arc::new(move |values| {
                decode(values).map(|v| Arc::new(v) as DecodedSettings)
            })),
        }
    }
    #[cfg(feature = "layout-config")]
    pub fn typed<T: serde::de::DeserializeOwned + Send + Sync + 'static>(
        defaults: Options,
    ) -> Self {
        Self::new(defaults, Options::decode::<T>)
    }
    #[cfg(feature = "layout-config")]
    pub fn for_widget<W: crate::Widget>(defaults: Options) -> Self
    where
        W::Settings: serde::de::DeserializeOwned + Send + Sync + 'static,
    {
        Self::typed::<W::Settings>(defaults)
    }
    pub(crate) fn resolve(&self, values: Options) -> Result<ResolvedSettings, Error> {
        let decoded: DecodedSettings = match &self.decode {
            Some(decode) => decode(&values)?,
            None => {
                values.only(&[])?;
                Arc::new(())
            }
        };
        Ok(ResolvedSettings { values, decoded })
    }
}
#[derive(Clone)]
pub struct ResolvedSettings {
    pub values: Options,
    decoded: DecodedSettings,
}

impl fmt::Debug for ResolvedSettings {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ResolvedSettings")
            .field("values", &self.values)
            .finish_non_exhaustive()
    }
}
impl ResolvedSettings {
    pub fn get<T: Any>(&self) -> Option<&T> {
        self.decoded.downcast_ref()
    }
    pub(crate) fn require<T: Any>(&self) -> Result<&T, Error> {
        self.get::<T>().ok_or_else(|| {
            self.values
                .error("Widget settings registration has a different Rust type")
        })
    }
    /// Check the selected widget's settings type without applying changes.
    /// Validate all selected widgets before configuring a candidate screen.
    pub fn validate<W: crate::Widget + ?Sized>(&self, widget: &W) -> Result<(), Error>
    where
        W::Settings: 'static,
    {
        widget.validate_settings(self)
    }
    /// Apply decoded settings to a concrete widget or a borrowed `WidgetRef`.
    /// A type mismatch returns an error without calling the widget's `configure`.
    pub fn configure<W: crate::Widget + ?Sized>(&self, widget: &mut W) -> Result<(), Error>
    where
        W::Settings: 'static,
    {
        widget.configure_resolved(self)
    }
}

impl super::ResolvedScreen {
    /// Validate a concrete retained widget and borrow its typed settings from this screen.
    /// Prepare every visit before refreshing focus or bindings, then apply the returned
    /// values with infallible [`crate::Widget::configure`] on the same widgets.
    /// For type-erased adapters use [`ResolvedSettings::validate`] instead.
    pub fn prepare_widget<W: crate::Widget + ?Sized>(
        &self,
        id: crate::focus::PaneId,
        widget: &W,
    ) -> Result<&W::Settings, Error>
    where
        W::Settings: 'static,
    {
        let pane = self.pane(id).ok_or_else(|| {
            Error::new(
                self.layout_source(),
                format!(
                    "Missing registered pane {:?} on screen {:?}",
                    id.0,
                    self.name()
                ),
            )
        })?;
        pane.widget.validate(widget)?;
        pane.widget.require::<W::Settings>()
    }
}
