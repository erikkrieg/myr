use super::*;

pub(super) fn declaration<'a>(document: &'a Document, scope: &EditScope) -> Option<&'a Source> {
    let name = match scope {
        EditScope::Pane(name) => &document.overrides.panes.get(name)?.source,
        EditScope::Screen(name) | EditScope::ScreenPane { screen: name, .. } => {
            &document
                .overrides
                .screens
                .iter()
                .find(|s| &s.name.value == name)?
                .name
                .source
        }
        EditScope::File => return None,
    };
    document
        .declarations
        .iter()
        .find(|d| d.bytes.contains(&name.bytes.start))
}
pub(super) fn check_scope(document: &Document, scope: &EditScope) -> Result<(), Error> {
    let allowed = match scope {
        EditScope::File => true,
        EditScope::Pane(name) => {
            document.overrides.screens.is_empty()
                && document.overrides.panes.keys().all(|n| n == name)
        }
        EditScope::Screen(name) => {
            document.overrides.panes.is_empty()
                && document
                    .overrides
                    .screens
                    .iter()
                    .all(|s| &s.name.value == name)
        }
        EditScope::ScreenPane { screen, pane } => {
            document.overrides.panes.is_empty()
                && document.overrides.screens.iter().all(|s| {
                    &s.name.value == screen
                        && s.layout.is_none()
                        && s.settings.title.is_none()
                        && s.settings.panes.keys().all(|p| p == pane)
                })
        }
    };
    if allowed {
        Ok(())
    } else {
        Err(Error::new(
            &Source::rust(&document.source),
            "This buffer contains settings outside its edit scope; use the corresponding edit command",
        ))
    }
}
pub(super) fn quote(name: &str) -> String {
    serde_json::to_string(name).expect("String serialization cannot fail")
}
