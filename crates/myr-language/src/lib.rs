//! Parsing and source editing for .myr files, independent of terminal rendering.
mod parser;
pub use myr_layout::{Error, Source};
pub use parser::{Document, Recovered, Warning, parse, parse_recovering, read, read_text};
pub mod editing {
    pub use crate::parser::{insert_option, missing_comma, options_after, remove_option};
}

pub mod catalog;
pub mod diagnostics;

pub mod syntax;

mod format;
pub use format::format;

pub mod identity;
