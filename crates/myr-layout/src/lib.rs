//! Declarative layout definitions, provenance and validation shared by hosts and tools.
mod app;
mod appearance;
#[cfg(feature = "serde")]
mod de;
pub mod theme;
pub use app::*;
pub use appearance::*;
mod grid;
mod options;
mod resolve;
mod settings;
pub use grid::*;
pub use options::*;
pub use resolve::*;
pub use settings::*;

use std::{fmt, ops::Range};

/// A source span for locating a declaration, value or diagnostic.
/// Its display form is `name:line:column`.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Source {
    /// File name or descriptive label for an in-memory definition.
    pub name: String,
    /// Zero-based byte range in the original UTF-8 text, with an exclusive end.
    pub bytes: Range<usize>,
    /// One-based line where the span starts.
    pub line: usize,
    /// One-based column where the span starts, counting Unicode scalar values.
    pub column: usize,
}
impl Source {
    /// Creates a source for a Rust definition with label `name`, range `0..0` and position `1:1`.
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
/// A value paired with its origin for diagnostics.
/// Converting a bare `T` with `From` gives it the source label `Rust definition`.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Located<T> {
    /// The declared value.
    pub value: T,
    /// Location to highlight when reporting a problem with this value.
    pub source: Source,
}
impl<T> Located<T> {
    /// Pairs `value` with the supplied `source`, taking ownership of both.
    pub fn at(value: T, source: Source) -> Self {
        Self { value, source }
    }
}
impl<T> From<T> for Located<T> {
    fn from(value: T) -> Self {
        Self::at(value, Source::rust("Rust definition"))
    }
}
/// A configuration error with a primary location and optional related locations.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Error {
    /// Description of the problem, displayed after the primary location.
    pub message: String,
    /// Primary span to highlight in the configuration.
    pub source: Source,
    /// Additional spans that help explain the problem, such as a conflicting declaration.
    pub related: Vec<Source>,
}
impl Error {
    /// Creates an error with a copy of `source` and no related locations.
    pub fn new(source: &Source, message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            source: source.clone(),
            related: vec![],
        }
    }
    /// Returns the error with a copy of `source` appended unless it equals the primary span.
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

/// Checks a pane or screen name and reports invalid names at their declaration.
///
/// Names must be nonempty and free of control characters and surrounding whitespace.
/// The check ignores ASCII case for the reserved names `app`, `pane`, `screen` and `empty`.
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
