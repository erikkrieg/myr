//! Optional declarative composition over the ordinary pane, focus and router APIs.
//! Layouts contain no widget, model, request or history state.
#[cfg(feature = "layout-config")]
mod edit;
#[cfg(feature = "layout-config")]
pub use edit::{ConfigEditor, EditBuffer, EditFile, EditScope, edit_commands, edit_help};
mod grid;
mod options;
pub use options::*;
#[cfg(feature = "layout-config")]
mod parser;
#[cfg(feature = "layout-config")]
mod reload;
mod resolve;
mod settings;

pub use grid::*;
#[cfg(feature = "layout-config")]
pub use parser::{Document, Warning, load, parse, read};
#[cfg(feature = "layout-config")]
pub use reload::{ConfigWatcher, Reload, WatchOptions};
pub use resolve::*;
pub use settings::*;

pub use myr_layout::{Error, Located, Source, valid_name};
