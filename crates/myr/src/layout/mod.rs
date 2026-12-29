//! Optional declarative composition over the ordinary pane, focus and router APIs.
//! Layouts contain no widget, model, request or history state.
//!
//! Pure Rust definitions and `.myr` documents use the same shared model. Parsing
//! does not validate an application's widget contracts; call
//! [`ApplicationDefinition::resolve`] before publishing configuration. That call
//! returns a source-located [`Error`] for invalid grids, unknown panes or settings
//! rejected by a registered widget decoder. It does not mutate existing state.
//!
//! ```
//! use myr::layout::{GridSpec, LayoutSpec, ScreenSpec};
//! let screen = ScreenSpec::new("home", LayoutSpec::new(GridSpec::rows(&[
//!     &["records", "details"],
//! ])));
//! assert_eq!(screen.name.value, "home");
//! ```
#[cfg(feature = "layout-config")]
pub(crate) mod controls;
#[cfg(feature = "layout-config")]
pub use controls::{PaneControls, PaneResult, PaneWidgets, WidgetScope};
#[cfg(feature = "layout-config")]
mod edit;
#[cfg(feature = "layout-config")]
pub use edit::{
    ConfigEditor, EditBuffer, EditFile, EditScope, edit_actions, edit_commands, edit_help,
};
mod grid;
mod options;
pub use options::*;
#[cfg(feature = "layout-config")]
mod parser;
#[cfg(feature = "layout-config")]
mod reload;
mod resolve;
#[cfg(feature = "layout-config")]
mod runtime;
#[cfg(feature = "layout-config")]
mod startup;
#[cfg(feature = "layout-config")]
pub use startup::ConfigArgs;
mod screen_session;
#[cfg(feature = "layout-config")]
mod session;
mod settings;
#[cfg(feature = "layout-config")]
pub use runtime::ConfigRuntime;
pub use screen_session::{RoutedSession, ScreenNavigation, ScreenSession, ScreenSetup};
#[cfg(feature = "layout-config")]
pub use session::{ConfigSession, ConfigView, ConfiguredInput};

pub use grid::*;
#[cfg(feature = "layout-config")]
pub use parser::{Document, Warning, load, parse, read};
#[cfg(feature = "layout-config")]
pub use reload::{ConfigWatcher, Reload, WatchOptions};
pub use resolve::*;
pub use settings::*;

pub use myr_layout::{Error, GraphicsPreference, Located, Source, valid_name};

#[cfg(feature = "layout-config")]
pub use myr_language::catalog;
