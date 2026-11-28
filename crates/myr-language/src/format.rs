//! Whitespace-only formatting. Comments, literals and declaration order stay intact.
use crate::{
    Document,
    editing::options_after,
    parse,
    syntax::{Kind, tokens},
};
use myr_layout::{Error, GridSpec, Located};
use unicode_width::UnicodeWidthStr;

/// Format a complete document; invalid source returns an error and no replacement text.
pub fn format(name: &str, text: &str) -> Result<String, Error> {
    let document = parse(name, text)?;
    let mut edits = vec![];
    if let Some(app) = &document.overrides.app {
        edits.push((
            app.value.source.bytes.clone(),
            object(&text[app.value.source.bytes.clone()]),
        ));
    }
    for pane in document.overrides.panes.values() {
        if let Some(options) = options_after(&document, &pane.source)? {
            edits.push((
                options.source.bytes.clone(),
                object(&text[options.source.bytes]),
            ));
        }
    }
    for screen in &document.overrides.screens {
        if let Some(options) = options_after(&document, &screen.name.source)? {
            edits.push((
                options.source.bytes.clone(),
                object(&text[options.source.bytes]),
            ));
        }
        if let Some(layout) = &screen.layout {
            for grid in
                std::iter::once(&layout.default).chain(layout.variants.iter().map(|(_, g)| g))
            {
                edits.push((grid.source.bytes.clone(), format_grid(text, grid)));
            }
        }
    }
    edits.sort_by_key(|(range, _)| range.start);
    let mut output = text.to_owned();
    for (range, value) in edits.into_iter().rev() {
        output.replace_range(range, &value);
    }
    if !output.ends_with('\n') {
        output.push('\n');
    }
    // Refuse a replacement if a formatter regression changes tokens or grid row boundaries.
    let formatted = parse(name, &output)?;
    if significant(text) != significant(&output) || grids(&document) != grids(&formatted) {
        return Err(Error::new(
            &myr_layout::Source::rust(name),
            "Formatting would change document semantics",
        ));
    }
    Ok(output)
}
fn significant(text: &str) -> Vec<&str> {
    tokens(text)
        .into_iter()
        .filter(|t| t.kind != Kind::Whitespace)
        .map(|t| &text[t.bytes])
        .collect()
}
fn grids(document: &Document) -> Vec<Vec<Vec<&str>>> {
    document
        .overrides
        .screens
        .iter()
        .filter_map(|s| s.layout.as_ref())
        .flat_map(|l| std::iter::once(&l.default).chain(l.variants.iter().map(|(_, g)| g)))
        .map(|g| {
            g.value
                .cells
                .iter()
                .map(|r| r.iter().map(|c| c.value.as_str()).collect())
                .collect()
        })
        .collect()
}
fn object(text: &str) -> String {
    object_at(text, 0)
}
fn object_at(text: &str, base: usize) -> String {
    let mut output = String::new();
    let mut depth = base;
    for token in tokens(text)
        .into_iter()
        .filter(|t| t.kind != Kind::Whitespace)
    {
        let value = token.text(text);
        match value {
            "{" | "[" => {
                indent(&mut output, depth);
                output.push_str(value);
                output.push('\n');
                depth += 1;
            }
            "}" | "]" => {
                depth = depth.saturating_sub(1);
                newline(&mut output);
                indent(&mut output, depth);
                output.push_str(value);
            }
            ":" => output.push_str(": "),
            "," => {
                output.push(',');
                newline(&mut output);
            }
            _ => {
                indent(&mut output, depth);
                if !output.ends_with(['\n', ' ', ':']) && !output.is_empty() {
                    output.push(' ');
                }
                output.push_str(value);
                if matches!(token.kind, Kind::LineComment | Kind::BlockComment) {
                    newline(&mut output);
                }
            }
        }
    }
    output.trim_start_matches(' ').to_owned()
}
fn indent(text: &mut String, depth: usize) {
    if text.is_empty() || text.ends_with('\n') {
        text.push_str(&"  ".repeat(depth));
    }
}
fn newline(text: &mut String) {
    while text.ends_with(' ') {
        text.pop();
    }
    if !text.ends_with('\n') {
        text.push('\n');
    }
}
fn format_grid(text: &str, grid: &Located<GridSpec>) -> String {
    let rows = &grid.value.cells;
    let columns = rows.iter().map(Vec::len).max().unwrap_or(0);
    let widths: Vec<_> = (0..columns)
        .map(|column| {
            rows.iter()
                .filter_map(|r| r.get(column))
                .map(|c| text[c.source.bytes.clone()].width())
                .max()
                .unwrap_or(0)
        })
        .collect();
    let mut edits = vec![];
    let mut previous = grid.source.bytes.start + 1;
    if let Some(sizing) = &grid.value.sizing {
        let gap = previous..sizing.source.bytes.start;
        if text[gap.clone()].chars().all(char::is_whitespace) {
            edits.push((gap, "\n  ".into()));
        }
        edits.push((
            sizing.source.bytes.clone(),
            object_at(&text[sizing.source.bytes.clone()], 1),
        ));
        previous = sizing.source.bytes.end;
    }
    for row in rows {
        for (column, cell) in row.iter().enumerate() {
            let gap = previous..cell.source.bytes.start;
            if text[gap.clone()].chars().all(char::is_whitespace) {
                let spaces = if column == 0 {
                    "\n  ".into()
                } else {
                    let prior = &row[column - 1];
                    " ".repeat(widths[column - 1] - text[prior.source.bytes.clone()].width() + 1)
                };
                edits.push((gap, spaces));
            }
            previous = cell.source.bytes.end;
        }
    }
    let gap = previous..grid.source.bytes.end - 1;
    if text[gap.clone()].chars().all(char::is_whitespace) {
        edits.push((gap, "\n".into()));
    }
    let mut output = text[grid.source.bytes.clone()].to_owned();
    for (range, value) in edits.into_iter().rev() {
        output.replace_range(
            range.start - grid.source.bytes.start..range.end - grid.source.bytes.start,
            &value,
        );
    }
    output
}
