use super::{OpenDocument, byte_offset, option_path, source_range};
use lsp_types::Position;
use myr_language::{
    self as layout, Document, Source,
    catalog::{Catalog, Explanation},
};
use serde_json::{Value, json};

impl OpenDocument {
    pub fn hover(&self, position: Position) -> Value {
        let Some(offset) = byte_offset(&self.text, position) else {
            return Value::Null;
        };
        for screen in &self.parsed.overrides.screens {
            if let Some(value) = &screen.settings.back_to_parent
                && value.source.bytes.contains(&offset)
            {
                return json!({"contents":{"kind":"plaintext","value":layout::catalog::BACK_TO_PARENT_HELP}});
            }
        }
        if let Some(app) = &self.parsed.overrides.app
            && app.value.source.bytes.contains(&offset)
        {
            let path = option_path(&app.value, offset, true);
            if let Some(catalog) = &self.catalog
                && self.parse_errors.is_empty()
                && !path.is_empty()
                && let Ok(config) = self.snapshot.resolve(catalog, &self.parsed)
                && let Ok(value) = catalog.explain_app_in(&config, &path)
            {
                let text = format!(
                    "{}\n{} ({:?}, {})",
                    value.description.unwrap_or_default(),
                    value.value,
                    value.layer,
                    provenance(&value.source)
                );
                return self.located_hover(&text, &value.source);
            }
            let description = match path.first().map(String::as_str) {
                Some("startScreen") => Some(layout::catalog::START_SCREEN_HELP),
                Some("graphics") => Some(layout::catalog::GRAPHICS_HELP),
                Some("style") => Some(layout::catalog::STYLE_HELP),
                Some("background") => Some(layout::catalog::BACKGROUND_HELP),
                Some("backgroundImage") => Some(layout::catalog::BACKGROUND_IMAGE_HELP),
                Some("navigationKeys") => Some(layout::catalog::NAVIGATION_KEYS_HELP),
                Some("floatingOverlay") => Some(layout::catalog::FLOATING_OVERLAY_HELP),
                Some("theme") => Some(layout::catalog::THEME_HELP),
                Some("themes") => Some(layout::catalog::THEMES_HELP),
                _ => None,
            };
            if let Some(description) = description {
                return json!({"contents":{"kind":"plaintext","value":description}});
            }
        }
        if self.parse_errors.is_empty()
            && let Some(setting) = pane_value(&self.parsed, offset)
        {
            if let Some(catalog) = &self.catalog {
                return self.setting_hover(catalog, setting);
            }
            if setting.path == ["floating", "overlay"] {
                return self.located_hover(layout::catalog::FLOATING_OVERLAY_HELP, setting.source);
            }
        }
        let Some((name, source, kind)) = self.reference(position) else {
            return Value::Null;
        };
        let text = if name == "empty" {
            "Empty layout cell. It reserves space without placing a pane.".into()
        } else if kind == "pane"
            && let Some(catalog) = &self.catalog
            && let Some(pane) = catalog.pane(name)
        {
            let mut lines = vec![format!("{kind} {name}\n\n{}", pane.description)];
            if !pane.settings.is_empty()
                && self.parse_errors.is_empty()
                && let Some(screen) = enclosing_screen(&self.parsed, offset)
                && let Ok(config) = self.snapshot.resolve(catalog, &self.parsed)
            {
                for setting in &pane.settings {
                    if let Ok(value) = catalog.explain_in(&config, screen, name, &setting.path) {
                        let help = value.description.as_deref().unwrap_or(&setting.description);
                        lines.push(format!("{help} — {}", explanation(&value)));
                    }
                }
            }
            lines.join("\n")
        } else {
            format!(
                "{kind} {name}\n\nLayout reference or declaration. Widget settings are defined by the application."
            )
        };
        self.located_hover(&text, source)
    }

    fn setting_hover(&self, catalog: &Catalog, setting: PaneValue<'_>) -> Value {
        let mut lines = vec![];
        if setting.path == ["focusable"] {
            lines.push(layout::catalog::FOCUSABLE_HELP.into());
        } else if setting.path == ["floating", "overlay"] {
            lines.push(layout::catalog::FLOATING_OVERLAY_HELP.into());
        } else if let Some(metadata) = catalog
            .pane(setting.pane)
            .and_then(|p| p.settings.iter().find(|s| s.path == setting.path))
        {
            lines.push(metadata.help());
        }
        if let Ok(config) = self.snapshot.resolve(catalog, &self.parsed) {
            let mut explain = |screen: &str| {
                if let Ok(value) = catalog.explain_in(&config, screen, setting.pane, &setting.path)
                {
                    lines.push(explanation(&value));
                }
            };
            if let Some(screen) = setting.screen {
                explain(screen);
            } else {
                for screen in config.screens() {
                    explain(screen.name());
                }
            }
        }
        if lines.is_empty() {
            return Value::Null;
        }
        self.located_hover(&lines.join("\n"), setting.source)
    }

    fn located_hover(&self, text: &str, source: &Source) -> Value {
        json!({
            "contents": {"kind": "plaintext", "value": text},
            "range": source_range(&self.text, source)
        })
    }
}

fn enclosing_screen(document: &Document, offset: usize) -> Option<&str> {
    let declaration = document
        .declarations
        .iter()
        .find(|d| d.bytes.contains(&offset))?;
    document
        .overrides
        .screens
        .iter()
        .find(|s| declaration.bytes.contains(&s.name.source.bytes.start))
        .map(|s| s.name.value.as_str())
}

fn explanation(value: &Explanation) -> String {
    format!(
        "{}: {} ({:?}, {})",
        value.screen,
        value.value,
        value.layer,
        provenance(&value.source)
    )
}

fn provenance(source: &Source) -> String {
    format!(
        "{source}, bytes {}..{}",
        source.bytes.start, source.bytes.end
    )
}

struct PaneValue<'a> {
    screen: Option<&'a str>,
    pane: &'a str,
    path: Vec<String>,
    source: &'a Source,
}

fn pane_value(document: &Document, offset: usize) -> Option<PaneValue<'_>> {
    let overrides = &document.overrides;
    let globals = overrides
        .panes
        .iter()
        .map(|(name, patch)| (None, name.as_str(), &patch.value));
    let locals = overrides.screens.iter().flat_map(|screen| {
        screen
            .settings
            .panes
            .iter()
            .map(move |(name, patch)| (Some(screen.name.value.as_str()), name.as_str(), patch))
    });
    let (screen, pane, patch) = globals
        .chain(locals)
        .find(|(_, _, patch)| patch.widget.source.bytes.contains(&offset))?;
    let path = option_path(&patch.widget, offset, true);
    let (path, source) = if path.is_empty() {
        framework_value(patch, offset)?
    } else {
        let keys: Vec<_> = path.iter().map(String::as_str).collect();
        let source = &patch.widget.path(&keys).ok()?.source;
        (path, source)
    };
    Some(PaneValue {
        screen,
        pane,
        path,
        source,
    })
}

fn framework_value(patch: &myr_layout::PanePatch, offset: usize) -> Option<(Vec<String>, &Source)> {
    let floating = &patch.floating;
    [
        ("title", patch.title.as_ref().map(|v| &v.source)),
        ("border", patch.border.as_ref().map(|v| &v.source)),
        ("focusable", patch.focusable.as_ref().map(|v| &v.source)),
        (
            "floating.overlay",
            floating.overlay.as_ref().map(|v| &v.source),
        ),
        ("floating.width", floating.width.as_ref().map(|v| &v.source)),
        (
            "floating.height",
            floating.height.as_ref().map(|v| &v.source),
        ),
        (
            "floating.position",
            floating.position.as_ref().map(|v| &v.source),
        ),
    ]
    .into_iter()
    .find_map(|(key, source)| {
        let source = source.filter(|s| s.bytes.contains(&offset))?;
        Some((key.split('.').map(str::to_owned).collect(), source))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use myr_language::catalog::{Kind, Setting};
    use myr_layout::{ApplicationDefinition, PaneCatalog, PaneSpec, Size};
    use std::sync::Arc;

    fn catalog() -> Catalog {
        let panes = PaneCatalog::new(vec![PaneSpec {
            name: "profile".to_owned().into(),
            minimum: Size::new(1, 1),
            widget: Default::default(),
            defaults: Default::default(),
        }])
        .unwrap();
        let embedded = layout::parse(
            "app.myr",
            "screen home {panes:{profile:{wrap:true}}} [profile]",
        )
        .unwrap();
        let app = ApplicationDefinition::from_declarations(&panes, &embedded.overrides).unwrap();
        let mut catalog = Catalog::new("Synthetic", &app);
        catalog.panes[0].settings.push(Setting {
            path: vec!["wrap".into()],
            description: "Wrap long lines".into(),
            kind: Some(Kind::Boolean),
            choices: vec![],
        });
        catalog
    }

    #[test]
    fn hover_tracks_embedded_overridden_and_new_screens() {
        let catalog = Arc::new(catalog());
        let inherited = OpenDocument::new("user.myr", 1, "screen home [profile]".into())
            .with_catalog(Some(catalog.clone()));
        let reference = inherited.hover(Position::new(0, 14));
        assert!(reference["contents"]["value"].as_str().unwrap().contains(
            "Wrap long lines — home: true (ApplicationScreen, app.myr:1:35, bytes 34..38)"
        ));
        assert_eq!(reference["range"]["start"]["character"], 13);

        let text = "pane profile {wrap:false}\n\
                    screen home {panes:{profile:{wrap:true}}}\n\
                    screen reader {panes:{profile:{caption:'🦀',wrap:true}}} [profile]";
        let doc = OpenDocument::new("user.myr", 2, text.into()).with_catalog(Some(catalog));
        assert!(doc.diagnostics().is_empty());
        let local = doc.hover(Position::new(2, 50));
        assert_eq!(
            local["contents"]["value"],
            "Wrap long lines\nreader: true (UserScreen, user.myr:3:49, bytes 119..123)"
        );
        assert_eq!(local["range"]["start"], json!({"line":2,"character":49}));
        assert_eq!(local["range"]["end"], json!({"line":2,"character":53}));
        assert_eq!(
            doc.hover(Position::new(1, 35))["contents"]["value"],
            "Wrap long lines\nhome: true (UserScreen, user.myr:2:35, bytes 60..64)"
        );
        let global = doc.hover(Position::new(0, 20));
        assert_eq!(
            global["contents"]["value"],
            "Wrap long lines\nhome: true (UserScreen, user.myr:2:35, bytes 60..64)\n\
             reader: true (UserScreen, user.myr:3:49, bytes 119..123)"
        );
        assert_eq!(global["range"]["start"]["character"], 19);
        assert_eq!(global["range"]["end"]["character"], 24);
    }

    #[test]
    fn large_catalog_resolves_once_across_hover_and_diagnostics() {
        let mut catalog = catalog();
        for index in 1..256 {
            let mut screen = catalog.screens[0].clone();
            screen.name.value = format!("screen{index}");
            catalog.screens.push(screen);
        }
        let text = "pane profile {wrap:false}\napp {banner:'Ready'}";
        let mut doc = OpenDocument::new("user.myr", 1, text.into())
            .with_catalog(Some(Arc::new(catalog.clone())));
        assert_eq!(doc.snapshot.resolutions.get(), 0);
        for _ in 0..3 {
            let hover = doc.hover(Position::new(0, 20));
            let message = hover["contents"]["value"].as_str().unwrap();
            assert_eq!(message.matches(": false (UserPane,").count(), 256);
            assert!(message.contains("screen255: false"));
            assert_eq!(doc.snapshot.resolutions.get(), 1);
            assert!(doc.diagnostics().is_empty());
            assert!(
                doc.hover(Position::new(1, 15))
                    .to_string()
                    .contains("Ready")
            );
            assert_eq!(doc.snapshot.resolutions.get(), 1);
        }
        catalog.panes[0].settings[0].kind = Some(Kind::String);
        doc.set_catalog(Some(Arc::new(catalog)));
        assert!(!doc.diagnostics().is_empty());
        assert_eq!(
            doc.hover(Position::new(0, 20))["contents"]["value"],
            "Wrap long lines"
        );
        assert_eq!(doc.snapshot.resolutions.get(), 1);
    }
}
