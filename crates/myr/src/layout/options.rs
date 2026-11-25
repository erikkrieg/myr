use super::Error;
pub use myr_layout::{Options, Value};
use std::{any::Any, fmt, sync::Arc};

pub type DecodedSettings = Arc<dyn Any + Send + Sync>;
type Decode =
    dyn Fn(&Options) -> Result<DecodedSettings, Error> + Send + Sync + std::panic::RefUnwindSafe;

/// The application chooses the widget's public settings contract independently of its implementation.
#[derive(Clone)]
pub struct WidgetSettings {
    pub defaults: Options,
    decode: Arc<Decode>,
}
impl fmt::Debug for WidgetSettings {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("WidgetSettings")
            .field("defaults", &self.defaults)
            .finish_non_exhaustive()
    }
}
impl Default for WidgetSettings {
    fn default() -> Self {
        Self::new(Options::default(), |values| {
            values.only(&[])?;
            Ok(())
        })
    }
}
impl WidgetSettings {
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
            decode: Arc::new(move |values| decode(values).map(|v| Arc::new(v) as DecodedSettings)),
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
    pub(crate) fn resolve(&self, values: Options) -> Result<ResolvedWidgetSettings, Error> {
        let decoded = (self.decode)(&values)?;
        Ok(ResolvedWidgetSettings { values, decoded })
    }
}
#[derive(Clone)]
pub struct ResolvedWidgetSettings {
    pub values: Options,
    decoded: DecodedSettings,
}
impl fmt::Debug for ResolvedWidgetSettings {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ResolvedWidgetSettings")
            .field("values", &self.values)
            .finish_non_exhaustive()
    }
}
impl ResolvedWidgetSettings {
    pub fn get<T: Any>(&self) -> Option<&T> {
        self.decoded.downcast_ref()
    }
    pub fn configure<W: crate::Widget>(&self, widget: &mut W) -> Result<(), Error>
    where
        W::Settings: 'static,
    {
        let settings = self.get::<W::Settings>().ok_or_else(|| {
            self.values
                .error("Widget settings registration has a different Rust type")
        })?;
        widget.configure(settings);
        Ok(())
    }
}
