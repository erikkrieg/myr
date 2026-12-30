use super::*;
use std::collections::BTreeSet;

fn equal(a: Option<&Options>, b: Option<&Options>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(a), Some(b)) => match (&a.value, &b.value) {
            (Value::Object(a), Value::Object(b)) => {
                a.len() == b.len() && a.iter().all(|(key, value)| equal(Some(value), b.get(key)))
            }
            (Value::Array(a), Value::Array(b)) => {
                a.len() == b.len() && a.iter().zip(b).all(|(a, b)| equal(Some(a), Some(b)))
            }
            (Value::Number(a), Value::Number(b)) => {
                a == b || number(a).is_some_and(|a| Some(a) == number(b))
            }
            (a, b) => a == b,
        },
        _ => false,
    }
}

// Compare numeric spellings without rounding app-defined integers through floating point.
fn number(value: &str) -> Option<(bool, String, i128)> {
    let negative = value.starts_with('-');
    let value = value.trim_start_matches(['+', '-']);
    if value == "NaN" {
        return Some((false, value.into(), 0));
    }
    if value == "Infinity" {
        return Some((negative, value.into(), 0));
    }
    let decimal;
    let value = if let Some(hex) = value
        .strip_prefix("0x")
        .or_else(|| value.strip_prefix("0X"))
    {
        decimal = u128::from_str_radix(hex, 16).ok()?.to_string();
        decimal.as_str()
    } else {
        value
    };
    let (mantissa, exponent) = value.split_once(['e', 'E']).unwrap_or((value, "0"));
    let mut exponent: i128 = exponent.parse().ok()?;
    let fractional = mantissa
        .split_once('.')
        .map_or(0, |(_, fraction)| fraction.len());
    exponent = exponent.checked_sub(fractional as i128)?;
    let digits = mantissa.replace('.', "");
    let digits = digits.trim_start_matches('0');
    if digits.is_empty() {
        return Some((false, "0".into(), 0));
    }
    let significant = digits.trim_end_matches('0');
    exponent = exponent.checked_add((digits.len() - significant.len()) as i128)?;
    Some((negative, significant.into(), exponent))
}

fn changes(user: &Options, before: &Options, after: &Options, inherited: &Options) -> Options {
    let mut fields = user.fields().cloned().unwrap_or_default();
    let before = before.fields().cloned().unwrap_or_default();
    let after = after.fields().cloned().unwrap_or_default();
    for key in before.keys().chain(after.keys()).collect::<BTreeSet<_>>() {
        let old = before.get(key);
        let new = after.get(key);
        if equal(old, new) {
            continue;
        }
        let base = inherited.optional(key);
        match new {
            None => {
                fields.remove(key);
            }
            // A scoped object can omit siblings. Only its changed leaves can reset overrides.
            Some(value)
                if value.fields().is_ok()
                    && (old.is_some_and(|v| v.fields().is_ok())
                        || !value.fields().unwrap().is_empty()) =>
            {
                let empty = Options::default();
                let updated = changes(
                    fields.get(key).unwrap_or(&empty),
                    old.filter(|v| v.fields().is_ok()).unwrap_or(&empty),
                    value,
                    base.unwrap_or(&empty),
                );
                if updated.fields().unwrap().is_empty() {
                    fields.remove(key);
                } else {
                    fields.insert(key.clone(), updated);
                }
            }
            Some(value) if equal(Some(value), base) => {
                fields.remove(key);
            }
            Some(value) => {
                fields.insert(key.clone(), value.clone());
            }
        }
    }
    Options::object(fields)
}

fn screen<'a>(doc: &'a Document, name: &str) -> Option<&'a ScreenOverride> {
    doc.overrides.screens.iter().find(|s| s.name.value == name)
}
fn object(doc: &Document, scope: &EditScope) -> Result<Options, Error> {
    let name = match scope {
        EditScope::Application => doc.overrides.app.as_ref().map(|a| &a.source),
        EditScope::Pane(name) => doc.overrides.panes.get(name).map(|p| &p.source),
        EditScope::Screen(name) | EditScope::ScreenPane { screen: name, .. } => {
            screen(doc, name).map(|s| &s.name.source)
        }
        EditScope::File => unreachable!(),
    };
    name.map(|name| parser::options_after(doc, name))
        .transpose()
        .map(|value| value.flatten().unwrap_or_default())
}
fn editable_object(doc: &Document, scope: &EditScope) -> Result<Options, Error> {
    let options = object(doc, scope)?;
    if let EditScope::ScreenPane { pane, .. } = scope {
        let value = options
            .optional("panes")
            .and_then(|panes| panes.optional(pane))
            .cloned()
            .unwrap_or_default();
        Ok(Options::object([(
            "panes",
            Options::object([(pane.clone(), value)]),
        )]))
    } else {
        Ok(options)
    }
}
fn layout<'a>(doc: &'a Document, scope: &EditScope) -> Option<&'a LayoutSpec> {
    match scope {
        EditScope::Screen(name) => screen(doc, name).and_then(|s| s.layout.as_ref()),
        _ => None,
    }
}
fn layout_text(layout: Option<&LayoutSpec>) -> Option<String> {
    layout.map(reference::layout)
}
fn inherited(
    app: &ApplicationDefinition,
    preferences: &Preferences,
    user: &Document,
    scope: &EditScope,
) -> Result<Options, Error> {
    let mut overrides = user.overrides.clone();
    match scope {
        EditScope::Application => overrides.app = None,
        EditScope::Pane(name) => {
            overrides.panes.remove(name);
        }
        EditScope::Screen(name) => {
            if let Some(screen) = overrides.screens.iter_mut().find(|s| &s.name.value == name) {
                screen.settings = ScreenPatch::default();
            }
        }
        EditScope::ScreenPane { screen, pane } => {
            if let Some(screen) = overrides
                .screens
                .iter_mut()
                .find(|s| &s.name.value == screen)
            {
                screen.settings.panes.remove(pane);
            }
        }
        EditScope::File => unreachable!(),
    }
    reference::options(app, preferences, &overrides, scope)
}

fn patch_object(
    doc: &Document,
    old: &Options,
    new: &Options,
    indent: usize,
    edits: &mut Vec<(std::ops::Range<usize>, String)>,
) -> Result<(), Error> {
    let old_fields = old.fields()?;
    let new_fields = new.fields()?;
    for (key, value) in old_fields {
        match new_fields.get(key) {
            Some(new) if equal(Some(value), Some(new)) => {}
            Some(new) if value.fields().is_ok() && new.fields().is_ok() => {
                patch_object(doc, value, new, indent + 2, edits)?
            }
            Some(new) => edits.push((
                value.source.bytes.clone(),
                reference::pretty(new, indent + 2),
            )),
            None => edits.extend(
                parser::remove_option(doc, old, key)?
                    .into_iter()
                    .map(|range| (range, String::new())),
            ),
        }
    }
    let added = new_fields
        .iter()
        .filter(|(key, _)| !old_fields.contains_key(*key))
        .map(|(key, value)| {
            format!(
                "{}{}: {},",
                " ".repeat(indent + 2),
                splice::quote(key),
                reference::pretty(value, indent + 2)
            )
        })
        .collect::<Vec<_>>();
    if !added.is_empty() {
        if let Some(last) = old_fields.values().max_by_key(|v| v.source.bytes.end)
            && old_fields
                .iter()
                .any(|(key, value)| value.source == last.source && new_fields.contains_key(key))
            && let Some(at) = parser::missing_comma(doc, old)?
        {
            edits.push((at..at, ",".into()));
        }
        let at = old.source.bytes.end - 1;
        edits.push((
            at..at,
            format!("\n{}\n{}", added.join("\n"), " ".repeat(indent)),
        ));
    }
    Ok(())
}

fn update(
    doc: &Document,
    scope: &EditScope,
    options: &Options,
    next_layout: Option<&LayoutSpec>,
    layout_changed: bool,
) -> Result<String, Error> {
    let old = object(doc, scope)?;
    let mut edits = Vec::new();
    if let Some(declaration) = splice::declaration(doc, scope) {
        if old.source.name == doc.source {
            patch_object(doc, &old, options, 0, &mut edits)?;
        } else if !options.fields()?.is_empty() {
            let name = match scope {
                EditScope::Screen(name) | EditScope::ScreenPane { screen: name, .. } => name,
                _ => unreachable!(),
            };
            let at = screen(doc, name).unwrap().name.source.bytes.end;
            edits.push((at..at, format!(" {}", reference::pretty(options, 0))));
        }
        if layout_changed {
            let range = layout(doc, scope)
                .map(|layout| {
                    layout.default.source.bytes.start
                        ..layout
                            .variants
                            .last()
                            .map_or(layout.default.source.bytes.end, |(_, grid)| {
                                grid.source.bytes.end
                            })
                })
                .unwrap_or(declaration.bytes.end..declaration.bytes.end);
            edits.push((
                range,
                next_layout
                    .map(|layout| format!(" {}", reference::layout(layout)))
                    .unwrap_or_default(),
            ));
        }
    } else if !options.fields()?.is_empty() || next_layout.is_some() {
        edits.push((
            doc.text.len()..doc.text.len(),
            format!(
                "\n{} {}{}\n",
                splice::heading(scope),
                reference::pretty(options, 0),
                next_layout
                    .map(|l| format!(" {}", reference::layout(l)))
                    .unwrap_or_default()
            ),
        ));
    }
    let mut combined: Vec<(std::ops::Range<usize>, String)> = Vec::new();
    for (range, value) in edits {
        if range.is_empty()
            && let Some((_, insertion)) = combined.iter_mut().find(|(r, _)| *r == range)
        {
            insertion.push_str(&value);
        } else {
            combined.push((range, value));
        }
    }
    let mut edits = combined;
    // Apply edits from the end so every range still refers to the original source.
    edits.sort_by_key(|(range, _)| (std::cmp::Reverse(range.start), std::cmp::Reverse(range.end)));
    let mut text = doc.text.clone();
    for (range, value) in edits {
        text.replace_range(range, &value);
    }
    Ok(text)
}

pub(super) fn merge(
    app: &ApplicationDefinition,
    preferences: &Preferences,
    original: &str,
    before: &Document,
    after: &Document,
    scope: &EditScope,
) -> Result<String, Error> {
    splice::check_scope(after, scope)?;
    let scopes = if scope == &EditScope::File {
        let panes = before
            .overrides
            .panes
            .keys()
            .chain(after.overrides.panes.keys())
            .collect::<BTreeSet<_>>();
        let screens = before
            .overrides
            .screens
            .iter()
            .chain(&after.overrides.screens)
            .map(|s| &s.name.value)
            .collect::<BTreeSet<_>>();
        std::iter::once(EditScope::Application)
            .chain(
                panes
                    .into_iter()
                    .map(|name| EditScope::Pane(name.clone()))
                    .chain(
                        screens
                            .into_iter()
                            .map(|name| EditScope::Screen(name.clone())),
                    ),
            )
            .collect()
    } else {
        vec![scope.clone()]
    };
    let mut text = original.to_owned();
    for scope in scopes {
        let user = parse("user configuration", &text)?;
        if splice::declaration(after, &scope).is_none() {
            if splice::declaration(before, &scope).is_some() {
                if matches!(scope, EditScope::ScreenPane { .. }) {
                    let options = changes(
                        &object(&user, &scope)?,
                        &editable_object(before, &scope)?,
                        &editable_object(after, &scope)?,
                        &Options::default(),
                    );
                    text = update(&user, &scope, &options, None, false)?;
                } else if let Some(range) = splice::declaration(&user, &scope) {
                    text.replace_range(range.bytes.clone(), "");
                }
            }
            continue;
        }
        let options = changes(
            &object(&user, &scope)?,
            &editable_object(before, &scope)?,
            &editable_object(after, &scope)?,
            &inherited(app, preferences, &user, &scope)?,
        );
        let layout_changed =
            layout_text(layout(before, &scope)) != layout_text(layout(after, &scope));
        let mut next_layout = layout(&user, &scope);
        if layout_changed {
            next_layout = layout(after, &scope);
            if let EditScope::Screen(name) = &scope {
                let inherited = app
                    .screens
                    .iter()
                    .find(|s| &s.name.value == name)
                    .map(|s| &s.layout);
                if layout_text(next_layout) == layout_text(inherited) {
                    next_layout = None;
                }
            }
        }
        text = update(&user, &scope, &options, next_layout, layout_changed)?;
    }
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn numeric_formatting_does_not_create_overrides_or_round_large_values() {
        let value = |number: &str| Options::new(Value::Number(number.into()));
        for (a, b) in [
            ("0x10", "16.0"),
            ("+1e2", "100"),
            (".25", "0.250"),
            ("-0", "0"),
            ("+Infinity", "Infinity"),
            ("-NaN", "NaN"),
        ] {
            assert!(equal(Some(&value(a)), Some(&value(b))), "{a} != {b}");
        }
        assert!(!equal(
            Some(&value("9007199254740992")),
            Some(&value("9007199254740993"))
        ));
    }
}
