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

/// Source grids in depth-first order, including local responsive alternatives.
pub fn grids(layout: &myr_layout::LayoutSpec) -> Vec<&myr_layout::Located<myr_layout::GridSpec>> {
    fn visit<'a>(
        layout: &'a myr_layout::LayoutSpec,
        result: &mut Vec<&'a myr_layout::Located<myr_layout::GridSpec>>,
    ) {
        for grid in std::iter::once(&layout.default).chain(layout.variants.iter().map(|(_, g)| g)) {
            result.push(grid);
            for group in &grid.value.groups {
                visit(&group.layout, result);
            }
        }
    }
    let mut result = vec![];
    visit(layout, &mut result);
    result
}
