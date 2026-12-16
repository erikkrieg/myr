use super::*;
pub(super) use myr_language::editing::{
    insert_option, missing_comma, options_after, remove_option,
};
pub use myr_language::{Warning, read_text};
use std::path::Path;

/// A parsed language document with framework binding and scoped-edit operations.
#[derive(Clone, Debug)]
pub struct Document(pub myr_language::Document);
impl std::ops::Deref for Document {
    type Target = myr_language::Document;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}
impl Document {
    /// Treat this document as application defaults. Each screen must supply a layout
    /// and each top-level pane declaration must name a registered or built-in pane.
    pub fn application(&self, panes: &PaneCatalog) -> Result<ApplicationDefinition, Error> {
        ApplicationDefinition::from_declarations(panes, &self.overrides)
    }
    /// Apply this document as user overrides to the supplied panes and screens.
    /// Invalid layouts, theme loading failures, and widget decode errors reject the result.
    pub fn resolve(
        &self,
        panes: &PaneCatalog,
        screens: &[ScreenSpec],
    ) -> Result<Configuration, Error> {
        resolve(panes, screens, &self.overrides)
    }
}
/// Read an explicitly selected UTF-8 file. Missing/invalid files are errors, not empty overrides.
pub fn load(
    path: impl AsRef<Path>,
    panes: &PaneCatalog,
    screens: &[ScreenSpec],
) -> Result<(Document, Configuration), Error> {
    let document = read(path)?;
    let config = document.resolve(panes, screens)?;
    Ok((document, config))
}
/// Read and parse a UTF-8 `.myr` file of at most 1 MiB. I/O, size, encoding,
/// and syntax errors carry the source path.
pub fn read(path: impl AsRef<Path>) -> Result<Document, Error> {
    myr_language::read(path).map(Document)
}
/// Parse up to 1 MiB of `.myr` text, returning the first error on failure.
/// Use the source path as `name` for diagnostics and relative theme file paths.
pub fn parse(name: &str, text: &str) -> Result<Document, Error> {
    myr_language::parse(name, text).map(Document)
}
