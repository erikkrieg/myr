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
    pub fn application(&self, panes: &PaneCatalog) -> Result<ApplicationDefinition, Error> {
        ApplicationDefinition::from_declarations(panes, &self.overrides)
    }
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
pub fn read(path: impl AsRef<Path>) -> Result<Document, Error> {
    myr_language::read(path).map(Document)
}
pub fn parse(name: &str, text: &str) -> Result<Document, Error> {
    myr_language::parse(name, text).map(Document)
}
