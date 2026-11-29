use crate::document::source_range;
use myr_language::{
    Document, Source, grids,
    syntax::{Kind, tokens},
};
use myr_layout::{GridSpec, GroupSpec, LayoutSpec};
use serde_json::{Value, json};
use std::collections::BTreeMap;

pub struct Reference<'a> {
    pub group: &'a GroupSpec,
    pub grid: &'a GridSpec,
    pub source: &'a Source,
}
pub fn reference(document: &Document, offset: usize) -> Option<Reference<'_>> {
    for grid in document
        .overrides
        .screens
        .iter()
        .filter_map(|s| s.layout.as_ref())
        .flat_map(grids)
    {
        for group in &grid.value.groups {
            if let Some(source) = std::iter::once(&group.name)
                .chain(
                    grid.value
                        .cells
                        .iter()
                        .flatten()
                        .filter(|c| c.value == group.name.value),
                )
                .find(|n| n.source.bytes.contains(&offset))
            {
                return Some(Reference {
                    group,
                    grid: &grid.value,
                    source: &source.source,
                });
            }
        }
    }
    None
}
pub fn symbols(layout: &LayoutSpec, text: &str) -> Vec<Value> {
    std::iter::once(&layout.default).chain(layout.variants.iter().map(|(_, g)| g))
        .flat_map(|g| &g.value.groups).map(|g| {
            let mut range = g.name.source.clone();
            range.bytes.end = g.layout.variants.last().map_or(g.layout.default.source.bytes.end, |(_, v)| v.source.bytes.end);
            json!({"name":g.name.value,"detail":"grid group","kind":3,
                "range":source_range(text,&range),"selectionRange":source_range(text,&g.name.source),
                "children":symbols(&g.layout,text)})
        }).collect()
}

/// Completion uses lossless tokens so an unfinished child does not hide its siblings.
/// Braces and their arrays remain JSON5; only bare grid-level `group NAME [` declares a group.
pub fn completions(source: &str, offset: usize) -> Vec<String> {
    let tokens: Vec<_> = tokens(source).into_iter().filter(|t| !t.trivia()).collect();
    let mut stack: Vec<(bool, usize)> = vec![];
    let mut scopes: BTreeMap<usize, Vec<String>> = BTreeMap::new();
    let mut cursor = None;
    let mut captured = false;
    for (index, token) in tokens.iter().enumerate() {
        if !captured && token.bytes.start >= offset {
            cursor = stack
                .last()
                .filter(|(grid, _)| *grid)
                .map(|(_, start)| *start);
            captured = true;
        }
        let value = token.text(source);
        if token.kind == Kind::Word
            && value == "group"
            && let Some((true, owner)) = stack.last()
            && let Some(name) = tokens.get(index + 1).and_then(|n| n.name(source))
            && tokens.get(index + 2).is_some_and(|t| t.text(source) == "[")
        {
            scopes.entry(*owner).or_default().push(name);
        }
        match value {
            "[" => stack.push((
                stack.last().is_none_or(|(grid, _)| *grid),
                token.bytes.start,
            )),
            "{" => stack.push((false, token.bytes.start)),
            "]" | "}" => {
                stack.pop();
            }
            _ => (),
        }
    }
    if !captured {
        cursor = stack
            .last()
            .filter(|(grid, _)| *grid)
            .map(|(_, start)| *start);
    }
    cursor
        .and_then(|start| scopes.remove(&start))
        .unwrap_or_default()
}
