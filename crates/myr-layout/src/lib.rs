//! Declarative layout definitions, provenance and validation shared by hosts and tools.
mod app;
#[cfg(feature = "serde")]
mod de;
pub use app::*;
mod grid;
mod sizing;
pub use sizing::*;
mod options;
mod resolve;
mod settings;
pub use grid::*;
pub use options::*;
pub use resolve::*;
pub use settings::*;

use std::{fmt, ops::Range};

#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Source {
    pub name: String,
    pub bytes: Range<usize>,
    pub line: usize,
    pub column: usize,
}
impl Source {
    pub fn rust(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            bytes: 0..0,
            line: 1,
            column: 1,
        }
    }
}
impl fmt::Display for Source {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}:{}", self.name, self.line, self.column)
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Located<T> {
    pub value: T,
    pub source: Source,
}
impl<T> Located<T> {
    pub fn at(value: T, source: Source) -> Self {
        Self { value, source }
    }
}
impl<T> From<T> for Located<T> {
    fn from(value: T) -> Self {
        Self::at(value, Source::rust("Rust definition"))
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Error {
    pub message: String,
    pub source: Source,
    pub related: Vec<Source>,
}
impl Error {
    pub fn new(source: &Source, message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            source: source.clone(),
            related: vec![],
        }
    }
    pub fn related(mut self, source: &Source) -> Self {
        if &self.source != source {
            self.related.push(source.clone());
        }
        self
    }
}
impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.source, self.message)?;
        for source in &self.related {
            write!(f, " (related: {source})")?;
        }
        Ok(())
    }
}
impl std::error::Error for Error {}

pub fn valid_name(name: &Located<String>) -> Result<(), Error> {
    if name.value.trim().is_empty()
        || name.value.trim() != name.value
        || name.value.chars().any(char::is_control)
        || ["app", "pane", "screen", "empty"]
            .iter()
            .any(|s| name.value.eq_ignore_ascii_case(s))
    {
        return Err(Error::new(
            &name.source,
            format!("Invalid or reserved name {:?}", name.value),
        ));
    }
    Ok(())
}
