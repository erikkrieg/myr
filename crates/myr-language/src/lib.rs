//! Parsing and source editing for .myr files, independent of terminal rendering.
mod parser;
pub use myr_layout::{Error, Source};
pub use parser::{
    Document, Recovered, Warning, parse, parse_options, parse_recovering, read, read_text,
};
pub mod editing {
    pub use crate::parser::{insert_option, missing_comma, options_after, remove_option};
}

pub mod catalog;
pub mod diagnostics;
pub mod themes;

pub mod syntax;

mod format;
pub use format::format;

pub mod identity;

/// The default grid followed by its terminal-size alternatives.
pub fn grids(
    layout: &myr_layout::LayoutSpec,
) -> impl Iterator<Item = &myr_layout::Located<myr_layout::GridSpec>> {
    std::iter::once(&layout.default).chain(layout.variants.iter().map(|(_, grid)| grid))
}
