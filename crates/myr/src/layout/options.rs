use super::Error;
pub use myr_layout::{Options, Value};
use std::{any::Any, fmt, sync::Arc};

/// A decoder's result shared across configuration clones. Use `ResolvedSettings::get`
/// to borrow the original Rust value.
pub type DecodedSettings = Arc<dyn Any + Send + Sync>;
type Decode =
    dyn Fn(&Options) -> Result<DecodedSettings, Error> + Send + Sync + std::panic::RefUnwindSafe;

/// Explicit defaults and typed validation for application or widget settings.
#[derive(Clone, Default)]
pub struct SettingsContract {
    /// Base options merged with declarations and user overrides before decoding.
    pub defaults: Options,
    decode: Option<Arc<Decode>>,
    #[cfg(feature = "layout-config")]
    pub(super) catalog_settings: Vec<super::catalog::Setting>,
}
impl fmt::Debug for SettingsContract {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SettingsContract")
            .field("defaults", &self.defaults)
            .finish_non_exhaustive()
    }
}
/// The settings contract a pane registers for its widget.
pub type WidgetSettings = SettingsContract;
/// The settings a screen supplies to a registered widget after decoding.
pub type ResolvedWidgetSettings = ResolvedSettings;
impl SettingsContract {
    pub(super) fn is_empty_contract(&self) -> bool {
        #[cfg(feature = "layout-config")]
        if !self.catalog_settings.is_empty() {
            return false;
        }
        self.decode.is_none() && self.defaults == Options::default()
    }

    /// Keep application-defined JSON5 open when no typed decoder is registered.
    pub fn open(defaults: Options) -> Self {
        Self::new(defaults, |values| Ok(values.clone()))
    }

    /// Append descriptions and constraints for language tools to this contract.
    /// [`ApplicationDefinition::tooling_catalog`](super::ApplicationDefinition::tooling_catalog)
    /// copies them without running the decoder. The runtime decoder still owns
    /// validation in the application. Catalog paths must be unique per contract.
    #[cfg(feature = "layout-config")]
    pub fn with_catalog_settings(
        mut self,
        settings: impl IntoIterator<Item = super::catalog::Setting>,
    ) -> Self {
        self.catalog_settings.extend(settings);
        self
    }

    /// Register a decoder for the merged options. Available with default features.
    /// Return [`Options::error`] on the offending value to retain its source.
    /// Resolution can run this closure for several screens or on a reload worker.
    /// Keep it free of changes to live state.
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
            #[cfg(feature = "layout-config")]
            catalog_settings: Vec::new(),
        }
    }
    #[cfg(feature = "layout-config")]
    /// Decode the merged options into an owned Serde value during resolution.
    /// Requires `layout-config`. For a widget, [`Self::for_widget`] selects its
    /// associated settings type for you.
    pub fn typed<T: serde::de::DeserializeOwned + Send + Sync + 'static>(
        defaults: Options,
    ) -> Self {
        Self::new(defaults, Options::decode::<T>)
    }
    #[cfg(feature = "layout-config")]
    /// Register defaults and a Serde decoder for `W::Settings` (`layout-config`).
    ///
    /// Use the concrete widget type, even if a [`WidgetRef`](crate::widget::WidgetRef)
    /// will later present it. This consumes the defaults and stores no widget.
    /// The settings type controls required fields and how unknown keys are handled.
    ///
    /// # Validation
    ///
    /// Registration is infallible. [`ApplicationDefinition::resolve`](super::ApplicationDefinition::resolve)
    /// merges overrides and decodes each registered pane on every screen, including
    /// omitted panes. A decode error rejects the candidate with a source location.
    /// Validate the selected widgets before applying [`ResolvedSettings::configure`].
    ///
    /// # Examples
    ///
    /// ```
    /// use myr::{Widget, focus::{Kind, PaneId}, layout::{self, Options, PaneCatalog,
    ///     PaneSpec, SettingsContract}, render::{Frame, Size}, widget::View};
    /// use std::collections::BTreeMap;
    ///
    /// struct List { compact: bool }
    /// impl Widget for List {
    ///     type Settings = BTreeMap<String, bool>;
    ///     type Message = ();
    ///     fn render(&mut self, _: &mut Frame, _: View) {}
    ///     fn configure(&mut self, settings: &Self::Settings) {
    ///         self.compact = settings["compact"];
    ///     }
    /// }
    /// let id = PaneId("list");
    /// let defaults = Options::object([("compact", false.into())]);
    /// let panes = PaneCatalog::new(vec![
    ///     PaneSpec::new(id, Kind::List, Size::new(1, 1))
    ///         .with_settings(SettingsContract::for_widget::<List>(defaults)),
    /// ])?;
    /// let app = layout::parse("base.myr", "screen home [list]")?.application(&panes)?;
    /// let document = layout::parse("compact.myr", "pane list { compact: true }")?;
    /// let config = app.resolve(&document.overrides)?;
    /// let mut list = List { compact: false };
    /// let settings = &config.screen("home").unwrap().pane(id).unwrap().widget;
    /// settings.validate(&list)?;
    /// settings.configure(&mut list)?;
    /// assert!(list.compact);
    ///
    /// let invalid = layout::parse("bad.myr", "pane list { compact: 'yes' }")?;
    /// assert_eq!(app.resolve(&invalid.overrides).unwrap_err().source.name, "bad.myr");
    /// assert!(list.compact);
    /// # Ok::<(), layout::Error>(())
    /// ```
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
/// The merged options and their decoded value for an application or widget.
#[derive(Clone)]
pub struct ResolvedSettings {
    /// Options passed to the decoder, including each value's source and layer.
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
    /// Borrow the decoded value if its concrete type is `T`, or return `None`.
    /// Use `Options` for an open contract.
    pub fn get<T: Any>(&self) -> Option<&T> {
        self.decoded.downcast_ref()
    }
    pub(crate) fn require<T: Any>(&self) -> Result<&T, Error> {
        self.get::<T>().ok_or_else(|| {
            self.values.error(format!(
                "Widget settings registration has a different Rust type, expected {}",
                std::any::type_name::<T>()
            ))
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
        self.validate(widget)?;
        widget.apply_validated(self);
        Ok(())
    }
}

impl super::ResolvedScreen {
    pub(super) fn widget_settings(
        &self,
        id: crate::focus::PaneId,
    ) -> Result<&ResolvedSettings, Error> {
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
        Ok(&pane.widget)
    }

    pub(crate) fn widget_error(&self, id: crate::focus::PaneId, mut error: Error) -> Error {
        error.message = format!(
            "Screen {:?}, pane {:?}: {}",
            self.name(),
            id.0,
            error.message
        );
        error.related(self.layout_source())
    }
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
        let settings = self.widget_settings(id)?;
        settings
            .validate(widget)
            .and_then(|()| settings.require::<W::Settings>())
            .map_err(|error| self.widget_error(id, error))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::table::TableOptions;

    #[cfg(feature = "layout-config")]
    #[test]
    fn catalog_uses_registered_names_and_descriptors_without_decoding() {
        use crate::{
            focus::{Kind, PaneId},
            layout::{self, PaneCatalog, PaneSpec, catalog},
            render::Size,
            text::TextSettings,
        };
        let describe = |name| {
            SettingsContract::new::<()>(Options::default(), |_| {
                panic!("Export must be independent of runtime decoders")
            })
            .with_catalog_settings([catalog::Setting::new(
                name,
                catalog::Kind::String,
                "Title",
            )])
        };
        let pane = |id| PaneSpec::new(PaneId(id), Kind::Display, Size::new(8, 3));
        let mut notes = pane("notes").with_settings(describe("label.with.dot"));
        notes.name = "message".to_owned().into();
        let panes = PaneCatalog::new(vec![
            notes,
            pane("text").with_settings(TextSettings::default().layout_settings()),
            pane("table").with_settings(TableOptions::default().filter_sort_settings()),
            pane("plain"),
        ])
        .unwrap();
        let app = layout::parse("app.myr", "screen main [message text table plain]")
            .unwrap()
            .application(&panes)
            .unwrap()
            .with_app_settings(describe("banner"));
        let catalog = app.tooling_catalog("Example").unwrap();
        assert_eq!(catalog.app_settings[0].path, ["banner"]);
        let fields = |name| {
            catalog
                .pane(name)
                .unwrap()
                .settings
                .iter()
                .map(|setting| setting.path[0].as_str())
                .collect::<Vec<_>>()
        };
        assert_eq!(fields("message"), ["label.with.dot"]);
        assert_eq!(fields("text"), ["wrap"]);
        assert_eq!(fields("table"), ["filtering", "sorting"]);
        assert!(fields("plain").is_empty());
        catalog.to_json().unwrap();
    }

    #[test]
    fn table_settings_expose_only_filtering_and_sorting() {
        let base = TableOptions {
            sorting: false,
            multi_select: false,
            activate: true,
            ..Default::default()
        };
        let contract = base.filter_sort_settings();
        let defaults = contract.resolve(contract.defaults.clone()).unwrap();
        assert_eq!(defaults.get::<TableOptions>(), Some(&base));
        let settings = contract
            .resolve(Options::object([
                ("filtering", false.into()),
                ("sorting", true.into()),
            ]))
            .unwrap();
        assert_eq!(
            settings.get::<TableOptions>(),
            Some(&TableOptions {
                filtering: false,
                sorting: true,
                ..base
            })
        );
        for (field, value, reason) in [
            (
                "activate",
                false.into(),
                "Unsupported widget setting \"activate\"",
            ),
            ("sorting", "yes".into(), "Expected true or false"),
        ] {
            let mut options = contract.defaults.clone();
            options.overlay(
                &Options::object([(field, value)]),
                crate::layout::Layer::User,
            );
            assert!(
                contract
                    .resolve(options)
                    .unwrap_err()
                    .to_string()
                    .contains(reason)
            );
        }
    }
}
