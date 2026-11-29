//! Advisory analysis shared by command-line and editor clients. Names remain case-sensitive.
use crate::{Document, Source, Warning, catalog::Catalog};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt,
};

/// Syntax, name-collision and theme-contrast warnings, optionally using an application catalog.
/// Catalog declarations are considered first, then user declarations in source order.
pub fn warnings(document: &Document, catalog: Option<&Catalog>) -> Vec<Warning> {
    let mut warnings = document.warnings.clone();
    let mut panes: Vec<_> = document
        .overrides
        .panes
        .iter()
        .map(|(name, pane)| Name::local(name, &pane.source))
        .collect();
    panes.sort_by_key(|n| n.source.bytes.start);
    let screens = document
        .overrides
        .screens
        .iter()
        .map(|s| Name::local(&s.name.value, &s.name.source));
    let app_panes = catalog.into_iter().flat_map(|c| {
        c.panes.iter().map(|p| Name {
            value: &p.definition.name.value,
            source: &p.definition.name.source,
            catalog: Some(&c.application),
        })
    });
    let app_screens = catalog.into_iter().flat_map(|c| {
        c.screens.iter().map(|s| Name {
            value: &s.name.value,
            source: &s.name.source,
            catalog: Some(&c.application),
        })
    });
    check_names("Pane", app_panes.chain(panes), &mut warnings);
    check_names("Screen", app_screens.chain(screens), &mut warnings);
    let mut settings = catalog.map(|c| c.app.clone()).unwrap_or_default();
    if let Some(app) = &document.overrides.app {
        settings.overlay(&app.value, myr_layout::Layer::User);
    }
    warnings.extend(crate::themes::warnings(&settings));
    warnings
}

struct Name<'a> {
    value: &'a str,
    source: &'a Source,
    catalog: Option<&'a str>,
}
impl<'a> Name<'a> {
    fn local(value: &'a str, source: &'a Source) -> Self {
        Self {
            value,
            source,
            catalog: None,
        }
    }
    fn label(&self) -> String {
        match self.catalog {
            Some(app) => format!("{:?} in application catalog {app:?}", self.value),
            None => format!("{:?}", self.value),
        }
    }
}
fn check_names<'a>(kind: &str, names: impl Iterator<Item = Name<'a>>, warnings: &mut Vec<Warning>) {
    let mut exact = BTreeSet::new();
    let mut spellings: BTreeMap<String, Name<'a>> = BTreeMap::new();
    for name in names {
        if !exact.insert(name.value) {
            continue;
        }
        let folded = name.value.to_lowercase();
        if let Some(previous) = spellings.get(&folded) {
            warnings.push(Warning {
                source: name.source.clone(),
                message: format!("{kind} {} differs only by case from {}. Names are case-sensitive; use {:?} if you meant the existing {}.", name.label(), previous.label(), previous.value, kind.to_lowercase()),
                related: vec![previous.source.clone()],
            });
        } else {
            spellings.insert(folded, name);
        }
    }
}
impl fmt::Display for Warning {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: warning: {}", self.source, self.message)?;
        for source in &self.related {
            write!(f, " (related declaration: {source})")?;
        }
        Ok(())
    }
}
